use crate::lan_fixer;
use crate::models::{SelfShareStatus, UiEvent};
use crate::self_share_upload::{handle_upload, upload_card_html};
use crate::state::AppState;
use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

pub const SELF_SHARE_PORT: u16 = 45458;
const MAX_HEADER_LINE_BYTES: usize = 16 * 1024;
const MAX_HEADERS: usize = 64;
const HEADER_TIMEOUT_SECS: u64 = 10;

pub async fn start_self_share_server(state: &AppState) -> Result<SelfShareStatus> {
    let _ = stop_self_share_server(state).await;

    // Automatically open Windows Defender Firewall TCP 45458 (Public + Private + Domain)
    // so nearby devices can open the page even when this PC is a client on someone else's network.
    let _ = lan_fixer::set_self_share_firewall_rule(true).await;

    let exe_path = std::env::current_exe()?;
    let exe_name = exe_path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "LanGuard.exe".to_string());
    let exe_size = tokio::fs::metadata(&exe_path)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    let local_ip = {
        let s = state.inner.read().await;
        if s.local_ip.is_empty() || s.local_ip == "Detecting..." {
            "127.0.0.1".to_string()
        } else {
            s.local_ip.clone()
        }
    };

    let listener = TcpListener::bind(("0.0.0.0", SELF_SHARE_PORT)).await?;
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    *state.self_share_stop.lock().await = Some(stop_tx);

    let url = format!("http://{}:{}", local_ip, SELF_SHARE_PORT);
    let status = SelfShareStatus {
        active: true,
        url,
        port: SELF_SHARE_PORT,
        filename: exe_name.clone(),
    };
    state.inner.write().await.self_share = status.clone();
    state.emit_ui(UiEvent::StateChanged);

    let exe_clone = exe_path.clone();
    let name_clone = exe_name.clone();
    let st_clone = state.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut stop_rx => {
                    break;
                }
                accept_res = listener.accept() => {
                    let Ok((stream, addr)) = accept_res else { continue };
                    let p = exe_clone.clone();
                    let n = name_clone.clone();
                    let st = st_clone.clone();
                    let peer_ip = addr.ip().to_string();
                    tokio::spawn(async move {
                        let _ = handle_http_client(stream, st, peer_ip, p, n, exe_size).await;
                    });
                }
            }
        }
    });

    Ok(status)
}

pub async fn stop_self_share_server(state: &AppState) -> Result<SelfShareStatus> {
    if let Some(tx) = state.self_share_stop.lock().await.take() {
        let _ = tx.send(());
    }
    let _ = lan_fixer::set_self_share_firewall_rule(false).await;
    let status = SelfShareStatus::default();
    state.inner.write().await.self_share = status.clone();
    state.emit_ui(UiEvent::StateChanged);
    Ok(status)
}

fn is_tv_user_agent(ua: &str) -> bool {
    const TV_KEYWORDS: &[&str] = &[
        "aftb", "aftm", "afts", "aftt", "android tv",
        "smart-tv", "smarttv", "googletv", "leanback", "mxq",
        "amlogic", "rockchip", "kodi", "tizen", "webos",
    ];
    let lower = ua.to_ascii_lowercase();
    TV_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

async fn read_bounded_line<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Option<String>> {
    let mut out = Vec::new();
    let timeout = Duration::from_secs(HEADER_TIMEOUT_SECS);
    loop {
        let chunk = tokio::time::timeout(timeout, reader.fill_buf()).await??;
        if chunk.is_empty() {
            break;
        }
        let (take, found_nl) = match chunk.iter().position(|&b| b == b'\n') {
            Some(pos) => (pos + 1, true),
            None => (chunk.len(), false),
        };
        if out.len() + take > max_bytes {
            anyhow::bail!("HTTP header line exceeds {} bytes", max_bytes);
        }
        out.extend_from_slice(&chunk[..take]);
        reader.consume(take);
        if found_nl {
            break;
        }
    }
    if out.is_empty() {
        Ok(None)
    } else {
        Ok(Some(String::from_utf8_lossy(&out).into_owned()))
    }
}

async fn stream_file_response(
    stream: &mut TcpStream,
    file_path: &Path,
    download_name: &str,
    content_type: &str,
) -> Result<()> {
    let mut file = File::open(file_path).await?;
    let file_size = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Disposition: attachment; filename=\"{}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        content_type, download_name, file_size
    );
    stream.write_all(header.as_bytes()).await?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let rn = file.read(&mut buf).await?;
        if rn == 0 {
            break;
        }
        stream.write_all(&buf[..rn]).await?;
    }
    stream.flush().await?;
    Ok(())
}

async fn write_html_response(stream: &mut TcpStream, status: &str, html: &str) -> Result<()> {
    let resp = format!(
        "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        html.as_bytes().len(),
        html
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

fn wrap_html_page(title: &str, body_html: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8" /><meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{title}</title>
<style>
  body {{ margin:0; font-family:system-ui,-apple-system,sans-serif; background:#090d16; color:#f1f5f9; display:flex; align-items:center; justify-content:center; min-height:100vh; padding:20px; }}
  .card {{ max-width:440px; width:100%; background:#111827; border:1px solid #1f2937; border-radius:18px; padding:26px; text-align:center; box-shadow:0 20px 50px rgba(0,0,0,.45); }}
  .badge {{ display:inline-block; padding:4px 12px; border-radius:999px; background:rgba(16,185,129,.15); color:#34d399; border:1px solid rgba(16,185,129,.35); font-size:12px; font-weight:600; margin-bottom:14px; }}
  h1 {{ margin:0 0 8px; font-size:24px; color:#fff; }} p {{ margin:0 0 16px; color:#94a3b8; font-size:14px; line-height:1.5; }}
  .section {{ margin-top:14px; padding:14px; border-radius:14px; background:#0f172a; border:1px solid #1e293b; }}
  .section.highlight {{ border-color:rgba(16,185,129,.55); background:rgba(16,185,129,.06); }}
  .label {{ margin-bottom:10px; font-size:12px; color:#94a3b8; }} .label.meta {{ margin:10px 0 0; }}
  .btn {{ display:block; padding:13px 18px; border-radius:12px; text-decoration:none; font-weight:700; font-size:15px; }}
  .btn-primary {{ background:#10b981; color:#090d16; }} .btn-primary:hover {{ background:#34d399; }}
  .btn-secondary {{ background:#1e293b; color:#e2e8f0; border:1px solid #334155; }} .btn-secondary:hover {{ background:#334155; }}
  a.tv-link {{ display:inline-block; margin-top:10px; font-size:12px; color:#34d399; text-decoration:none; }} a.tv-link:hover {{ text-decoration:underline; }}
  .btn-disabled {{ padding:12px 16px; border-radius:12px; background:#1e293b; color:#64748b; font-size:13px; border:1px dashed #334155; }}
  .pin {{ width:100%; box-sizing:border-box; padding:10px 12px; border-radius:10px; border:1px solid #334155; background:#090d16; color:#f1f5f9; text-align:center; font-size:16px; letter-spacing:4px; margin-bottom:8px; }}
  .drop {{ display:block; padding:14px; border-radius:10px; border:1px dashed #334155; background:#090d16; color:#94a3b8; font-size:13px; cursor:pointer; }}
  .credit {{ margin-top:18px; font-size:11px; color:#475569; }}
</style></head>
<body><div class="card">{body_html}<div class="credit">by Tammam Jahjah</div></div></body></html>"#
    )
}

fn render_tv_landing_html(tv_info: Option<(&str, u64)>) -> String {
    let content = match tv_info {
        Some((tv_name, tv_size)) => {
            let tv_mb = (tv_size as f64) / (1024.0 * 1024.0);
            format!(r#"<div class="section highlight"><a class="btn btn-primary" href="/download/tv">Download LanGuard TV APK</a><div class="label meta">{tv_name} • {tv_mb:.1} MB</div></div>"#)
        }
        None => r#"<div class="section highlight"><div class="btn-disabled">TV APK not cached yet</div><div class="label meta">Click <strong>"Download TV APK"</strong> inside <strong>Settings -&gt; TV Box App</strong> on LanGuard Desktop first, then refresh this page.</div></div>"#.to_string(),
    };
    let body = format!(
        r#"<div class="badge">LanGuard TV • Android 5.0+ TV Box</div><h1>LanGuard TV</h1><p>Install LanGuard directly on your Android TV / TV Box over local Wi-Fi / LAN (0 B internet).</p>{content}<a class="tv-link" href="/">Back to all downloads</a>"#
    );
    wrap_html_page("LanGuard TV — Local LAN Download", &body)
}

fn render_landing_html(
    exe_name: &str,
    exe_size: u64,
    tv_info: Option<(&str, u64)>,
    is_tv: bool,
    allow_uploads: bool,
) -> String {
    let size_mb = (exe_size as f64) / (1024.0 * 1024.0);
    let win_cls = if is_tv { "btn btn-secondary" } else { "btn btn-primary" };
    let tv_cls = if is_tv { "btn btn-primary" } else { "btn btn-secondary" };
    let hl = if is_tv { " highlight" } else { "" };
    let win_block = format!(
        r#"<div class="section"><div class="label">Windows PC App • Ready to run</div><a class="{win_cls}" href="/download/LanGuard.exe">Download {exe_name} ({size_mb:.1} MB)</a></div>"#
    );
    let tv_label = if is_tv {
        "Android TV / TV Box APK • Detected TV Browser"
    } else {
        "Android TV / TV Box APK (Android 5.0+)"
    };
    let tv_action = match tv_info {
        Some((tv_name, tv_size)) => {
            let tv_mb = (tv_size as f64) / (1024.0 * 1024.0);
            format!(r#"<a class="{tv_cls}" href="/download/tv">Download {tv_name} ({tv_mb:.1} MB)</a>"#)
        }
        None => r#"<div class="btn-disabled">Cache TV APK in Settings -&gt; TV Box App first</div>"#.to_string(),
    };
    let tv_block = format!(
        r#"<div class="section{hl}"><div class="label">{tv_label}</div>{tv_action}<a class="tv-link" href="/tv">Open TV Box download page (/tv)</a></div>"#
    );
    let (first, second) = if is_tv { (tv_block, win_block) } else { (win_block, tv_block) };
    let upload_block = if allow_uploads { upload_card_html() } else { "" };
    let version = env!("CARGO_PKG_VERSION");
    let body = format!(
        r#"<div class="badge">0 B Internet • Direct LAN Transfer</div><h1>LanGuard v{version}</h1><p>Download LanGuard directly from this PC over your local Wi-Fi / LAN.</p>{first}{second}{upload_block}"#
    );
    wrap_html_page("LanGuard — Local LAN Download", &body)
}

async fn tv_apk_meta(tv_apk: &Option<PathBuf>) -> Option<(String, u64)> {
    let p = tv_apk.as_ref()?;
    let name = p
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "LanGuard-TV.apk".to_string());
    let size = tokio::fs::metadata(p).await.map(|m| m.len()).unwrap_or(0);
    Some((name, size))
}

async fn handle_http_client(
    stream: TcpStream,
    state: AppState,
    peer_ip: String,
    exe_path: PathBuf,
    exe_name: String,
    exe_size: u64,
) -> Result<()> {
    let mut reader = BufReader::new(stream);
    let Some(request_line) = read_bounded_line(&mut reader, MAX_HEADER_LINE_BYTES).await? else {
        return Ok(());
    };
    let mut headers: HashMap<String, String> = HashMap::new();
    let mut count = 0usize;
    loop {
        let Some(line) = read_bounded_line(&mut reader, MAX_HEADER_LINE_BYTES).await? else {
            break;
        };
        if line == "\r\n" || line == "\n" {
            break;
        }
        count += 1;
        if count > MAX_HEADERS {
            anyhow::bail!("Too many HTTP headers");
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let raw_path = parts.next().unwrap_or("/");
    let clean_path = raw_path.split('?').next().unwrap_or(raw_path);

    if method.eq_ignore_ascii_case("POST") && clean_path == "/upload" {
        return handle_upload(&mut reader, &state, &headers, &peer_ip).await;
    }

    let mut stream = reader.into_inner();
    let user_agent = headers.get("user-agent").map(|s| s.as_str()).unwrap_or("");
    let tv_apk = crate::updater::cached_tv_apk_path();

    if clean_path == "/tv" || clean_path == "/tv/" {
        let tv_meta = tv_apk_meta(&tv_apk).await;
        let tv_info = tv_meta.as_ref().map(|(n, s)| (n.as_str(), *s));
        let html = render_tv_landing_html(tv_info);
        write_html_response(&mut stream, "200 OK", &html).await?;
    } else if clean_path == "/download/tv" || clean_path.starts_with("/download/tv/") {
        if let Some(tv_path) = tv_apk {
            let file_name = tv_path
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| "LanGuard-TV.apk".to_string());
            stream_file_response(
                &mut stream,
                &tv_path,
                &file_name,
                "application/vnd.android.package-archive",
            )
            .await?;
        } else {
            let body = r#"<h1>TV APK Not Cached Yet</h1><p>Click <strong>"Download TV APK"</strong> inside <strong>Settings -&gt; TV Box App</strong> on LanGuard Desktop first, then refresh this page to download it over LAN.</p><a class="btn btn-primary" href="/tv">Back to TV Page</a>"#;
            let html = wrap_html_page("TV APK Not Cached", body);
            write_html_response(&mut stream, "404 Not Found", &html).await?;
        }
    } else if clean_path.starts_with("/download") {
        stream_file_response(&mut stream, &exe_path, &exe_name, "application/octet-stream")
            .await?;
    } else {
        let allow_uploads = state.inner.read().await.settings.allow_browser_uploads;
        let tv_meta = tv_apk_meta(&tv_apk).await;
        let tv_info = tv_meta.as_ref().map(|(n, s)| (n.as_str(), *s));
        let html = render_landing_html(
            &exe_name,
            exe_size,
            tv_info,
            is_tv_user_agent(user_agent),
            allow_uploads,
        );
        write_html_response(&mut stream, "200 OK", &html).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_tv_user_agent;

    #[test]
    fn tv_ua_detection_avoids_false_positives() {
        assert!(!is_tv_user_agent(
            "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 software raft Chrome/126.0"
        ));
        assert!(!is_tv_user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"));
        assert!(is_tv_user_agent("Mozilla/5.0 (Linux; Android 9; AFTT Build/NS6281)"));
        assert!(is_tv_user_agent("Mozilla/5.0 (Linux; Android 7.1.2; MXQ Pro 4K)"));
        assert!(is_tv_user_agent("Mozilla/5.0 (Linux; Android 11; Android TV)"));
        assert!(is_tv_user_agent("Mozilla/5.0 (SMART-TV; Tizen 6.0)"));
    }
}
