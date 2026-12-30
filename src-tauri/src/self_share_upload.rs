use crate::models::{FileTransferProgress, UiEvent};
use crate::state::AppState;
use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use uuid::Uuid;

const MAX_UPLOAD_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const UPLOAD_CHUNK_BYTES: usize = 256 * 1024;
const READ_CHUNK_TIMEOUT_SECS: u64 = 30;

pub(crate) fn upload_card_html() -> &'static str {
    r#"<div class="section highlight">
  <div class="label">Send File to PC • PIN Required</div>
  <input id="lgPin" class="pin" type="password" inputmode="numeric" maxlength="4" placeholder="4-digit PIN" />
  <label id="lgDrop" class="drop">
    <input id="lgFile" type="file" style="display:none" />
    <span id="lgLabel">Tap to choose or drop a file</span>
  </label>
  <button id="lgSend" class="btn btn-primary" type="button" style="width:100%;border:none;cursor:pointer;margin-top:8px;">Upload to PC</button>
  <div id="lgStatus" class="label meta"></div>
</div>
<script>
(() => {
  const drop = document.getElementById('lgDrop');
  const inp = document.getElementById('lgFile');
  const lbl = document.getElementById('lgLabel');
  const btn = document.getElementById('lgSend');
  const pin = document.getElementById('lgPin');
  const st = document.getElementById('lgStatus');
  let picked = null;
  const pick = (f) => { picked = f || null; lbl.textContent = picked ? picked.name : 'Tap to choose or drop a file'; };
  inp.addEventListener('change', () => pick(inp.files && inp.files[0]));
  drop.addEventListener('dragover', (e) => { e.preventDefault(); drop.style.borderColor = '#10b981'; });
  drop.addEventListener('dragleave', () => { drop.style.borderColor = '#334155'; });
  drop.addEventListener('drop', (e) => { e.preventDefault(); drop.style.borderColor = '#334155'; pick(e.dataTransfer.files && e.dataTransfer.files[0]); });
  btn.addEventListener('click', async () => {
    if (!picked) { st.textContent = 'Choose a file first.'; return; }
    if (!pin.value.trim()) { st.textContent = 'Enter the 4-digit PIN shown on LanGuard Desktop.'; return; }
    btn.disabled = true; st.textContent = 'Uploading...';
    try {
      const r = await fetch('/upload', { method: 'POST', headers: { 'X-Filename': encodeURIComponent(picked.name), 'X-Pin': pin.value.trim() }, body: picked });
      const j = await r.json().catch(() => ({}));
      if (r.ok && j.ok) { st.textContent = 'Sent: ' + (j.filename || picked.name); pick(null); inp.value = ''; }
      else { st.textContent = 'Error: ' + (j.error || ('HTTP ' + r.status)); }
    } catch (e) { st.textContent = 'Upload failed: ' + e; }
    btn.disabled = false;
  });
})();
</script>"#
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_windows_reserved_stem(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    )
}

pub(crate) fn sanitize_upload_filename(raw: &str) -> String {
    let leaf = raw
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let cleaned: String = leaf
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches([' ', '.']);
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return "upload.bin".to_string();
    }
    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    if is_windows_reserved_stem(stem) {
        format!("_{}", trimmed)
    } else {
        trimmed.to_string()
    }
}

fn unique_dest_path(dir: &Path, filename: &str) -> (PathBuf, String) {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return (candidate, filename.to_string());
    }
    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("upload");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e))
        .unwrap_or_default();
    for idx in 1..=9999 {
        let next_name = format!("{} ({}){}", stem, idx, ext);
        let next_path = dir.join(&next_name);
        if !next_path.exists() {
            return (next_path, next_name);
        }
    }
    let fallback = format!("{}_{}{}", stem, Uuid::new_v4().simple(), ext);
    (dir.join(&fallback), fallback)
}

async fn write_json_response(stream: &mut TcpStream, status: &str, body: &str) -> Result<()> {
    let resp = format!(
        "HTTP/1.1 {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        body.as_bytes().len(),
        body
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

async fn update_transfer_failed(state: &AppState, transfer_id: &str, msg: String) {
    let mut s = state.inner.write().await;
    if let Some(t) = s.transfers.iter_mut().find(|x| x.transfer_id == transfer_id) {
        t.status = msg;
        t.speed_bps = 0;
        t.eta_secs = None;
    }
    drop(s);
    state.emit_ui(UiEvent::StateChanged);
}

pub(crate) async fn handle_upload(
    reader: &mut BufReader<TcpStream>,
    state: &AppState,
    headers: &HashMap<String, String>,
    peer_ip: &str,
) -> Result<()> {
    let allowed = state.inner.read().await.settings.allow_browser_uploads;
    if !allowed {
        let body = serde_json::json!({ "ok": false, "error": "Browser uploads disabled" });
        return write_json_response(reader.get_mut(), "403 Forbidden", &body.to_string()).await;
    }

    let expected_pin = state.browser_upload_pin.read().await.clone();
    let got_pin = headers.get("x-pin").map(|s| s.trim()).unwrap_or("");
    if expected_pin.is_empty() || got_pin != expected_pin {
        let body = serde_json::json!({ "ok": false, "error": "Invalid PIN" });
        return write_json_response(reader.get_mut(), "401 Unauthorized", &body.to_string()).await;
    }

    let Some(content_length) = headers
        .get("content-length")
        .and_then(|v| v.trim().parse::<u64>().ok())
    else {
        let body = serde_json::json!({ "ok": false, "error": "Missing Content-Length" });
        return write_json_response(reader.get_mut(), "400 Bad Request", &body.to_string()).await;
    };
    if content_length > MAX_UPLOAD_BYTES {
        let body = serde_json::json!({ "ok": false, "error": "File exceeds 20 GB limit" });
        return write_json_response(reader.get_mut(), "413 Payload Too Large", &body.to_string())
            .await;
    }

    let raw_name = headers
        .get("x-filename")
        .map(|s| percent_decode(s.trim()))
        .unwrap_or_else(|| "upload.bin".to_string());
    let safe_name = sanitize_upload_filename(&raw_name);
    let drops_dir = state.effective_drops_dir().await;
    let (dest_path, final_name) = unique_dest_path(&drops_dir, &safe_name);

    let transfer_id = Uuid::new_v4().to_string();
    {
        let mut s = state.inner.write().await;
        s.transfers.insert(
            0,
            FileTransferProgress {
                transfer_id: transfer_id.clone(),
                batch_id: None,
                batch_total: None,
                filename: final_name.clone(),
                is_folder: false,
                is_text: false,
                text_content: None,
                files_transferred: 0,
                total_files: 1,
                peer_name: "Web Browser".to_string(),
                peer_ip: peer_ip.to_string(),
                direction: "receive".to_string(),
                bytes_transferred: 0,
                total_bytes: content_length,
                speed_bps: 0,
                eta_secs: None,
                status: "transferring".to_string(),
                saved_path: None,
                paused: false,
                peer_paused: false,
                can_retry: false,
                source_paths: Vec::new(),
                sha256_verified: None,
            },
        );
    }
    state.emit_ui(UiEvent::StateChanged);

    let mut file = match File::create(&dest_path).await {
        Ok(f) => f,
        Err(e) => {
            update_transfer_failed(state, &transfer_id, format!("failed: {}", e)).await;
            let body = serde_json::json!({ "ok": false, "error": format!("Create failed: {}", e) });
            return write_json_response(
                reader.get_mut(),
                "500 Internal Server Error",
                &body.to_string(),
            )
            .await;
        }
    };

    let mut buf = vec![0u8; UPLOAD_CHUNK_BYTES];
    let mut remaining = content_length;
    let mut received: u64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let timeout = Duration::from_secs(READ_CHUNK_TIMEOUT_SECS);

    while remaining > 0 {
        let to_read = remaining.min(UPLOAD_CHUNK_BYTES as u64) as usize;
        let read_res = tokio::time::timeout(timeout, reader.read(&mut buf[..to_read])).await;
        let rn = match read_res {
            Ok(Ok(n)) if n > 0 => n,
            Ok(Ok(_)) => {
                drop(file);
                let _ = tokio::fs::remove_file(&dest_path).await;
                update_transfer_failed(state, &transfer_id, "failed: incomplete upload".to_string())
                    .await;
                let body = serde_json::json!({ "ok": false, "error": "Unexpected EOF" });
                return write_json_response(reader.get_mut(), "400 Bad Request", &body.to_string())
                    .await;
            }
            Ok(Err(e)) => {
                drop(file);
                let _ = tokio::fs::remove_file(&dest_path).await;
                update_transfer_failed(state, &transfer_id, format!("failed: {}", e)).await;
                return Err(e.into());
            }
            Err(_) => {
                drop(file);
                let _ = tokio::fs::remove_file(&dest_path).await;
                update_transfer_failed(state, &transfer_id, "failed: upload timed out".to_string())
                    .await;
                let body = serde_json::json!({ "ok": false, "error": "Read timed out" });
                return write_json_response(
                    reader.get_mut(),
                    "408 Request Timeout",
                    &body.to_string(),
                )
                .await;
            }
        };

        if let Err(e) = file.write_all(&buf[..rn]).await {
            drop(file);
            let _ = tokio::fs::remove_file(&dest_path).await;
            update_transfer_failed(state, &transfer_id, format!("failed: {}", e)).await;
            return Err(e.into());
        }
        remaining -= rn as u64;
        received += rn as u64;

        if last_emit.elapsed() >= Duration::from_millis(200) {
            let elapsed = started.elapsed().as_secs_f64().max(0.05);
            let speed = (received as f64 / elapsed) as u64;
            let eta = (speed > 0).then(|| remaining / speed);
            let mut s = state.inner.write().await;
            if let Some(t) = s.transfers.iter_mut().find(|x| x.transfer_id == transfer_id) {
                t.bytes_transferred = received;
                t.speed_bps = speed;
                t.eta_secs = eta;
            }
            drop(s);
            state.emit_ui(UiEvent::StateChanged);
            last_emit = Instant::now();
        }
    }

    if let Err(e) = file.flush().await {
        drop(file);
        let _ = tokio::fs::remove_file(&dest_path).await;
        update_transfer_failed(state, &transfer_id, format!("failed: {}", e)).await;
        return Err(e.into());
    }
    drop(file);

    {
        let mut s = state.inner.write().await;
        if let Some(t) = s.transfers.iter_mut().find(|x| x.transfer_id == transfer_id) {
            t.bytes_transferred = received;
            t.files_transferred = 1;
            t.speed_bps = 0;
            t.eta_secs = Some(0);
            t.status = "completed".to_string();
            t.saved_path = Some(dest_path.to_string_lossy().to_string());
        }
    }
    state.emit_ui(UiEvent::StateChanged);

    let body = serde_json::json!({ "ok": true, "filename": final_name });
    write_json_response(reader.get_mut(), "200 OK", &body.to_string()).await
}
