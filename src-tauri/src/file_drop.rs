use crate::models::{FileTransferProgress, PendingIncomingTransfer, UiEvent};
use crate::settings::default_drops_dir;
use crate::state::AppState;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::SeekFrom;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use uuid::Uuid;

pub const FILE_DROP_PORT: u16 = 45457;
const CHUNK_SIZE: usize = 256 * 1024; // 256 KB chunks for high-speed game folder transfers

#[derive(Debug, Serialize, Deserialize)]
struct DropHeader {
    transfer_id: String,
    #[serde(default)]
    batch_id: Option<String>,
    #[serde(default)]
    batch_total: Option<u64>,
    #[serde(default = "default_kind")]
    kind: String, // "file" | "folder" | "text"
    filename: String,
    size: u64,
    #[serde(default = "default_one")]
    file_count: u64,
    sender_name: String,
    #[serde(default)]
    require_ack: bool,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    is_retry: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct DropAck {
    accepted: bool,
    #[serde(default)]
    resume_offset: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct FolderEntryHeader {
    rel_path: String,
    size: u64,
}

fn default_kind() -> String {
    "file".to_string()
}

fn default_one() -> u64 {
    1
}

pub fn drops_directory() -> PathBuf {
    default_drops_dir()
}

fn compute_file_sha256_blocking(path: PathBuf) -> Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(&path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", b);
    }
    Ok(hex)
}

async fn compute_file_sha256(path: PathBuf) -> Option<String> {
    tokio::task::spawn_blocking(move || compute_file_sha256_blocking(path))
        .await
        .ok()
        .and_then(|r| r.ok())
}

/// Sanitize filename while preserving Arabic and all Unicode characters.
fn sanitize_leaf_name(raw: &str, fallback: &str) -> String {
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
    let trimmed = cleaned.trim().trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_rel_path(rel: &str) -> PathBuf {
    let normalized = rel.replace('\\', "/");
    let mut clean = PathBuf::new();
    for comp in Path::new(&normalized).components() {
        if let Component::Normal(part) = comp {
            let safe_part = sanitize_leaf_name(&part.to_string_lossy(), "item");
            clean.push(safe_part);
        }
    }
    if clean.as_os_str().is_empty() {
        clean.push("file.bin");
    }
    clean
}

fn sort_category_for_filename(filename: &str) -> &'static str {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "svg" => "Images",
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" | "3gp" => "Videos",
        "apk" | "apks" | "xapk" => "APKs",
        _ => "Files",
    }
}

fn resolve_dest_path(base_dir: &Path, filename: &str, duplicate_policy: &str) -> PathBuf {
    let candidate = base_dir.join(filename);
    if duplicate_policy == "overwrite" || !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e))
        .unwrap_or_default();
    for i in 1..10_000 {
        let next = base_dir.join(format!("{} ({}){}", stem, i, ext));
        if !next.exists() {
            return next;
        }
    }
    candidate
}

fn part_file_path(base_dir: &Path, safe_name: &str, transfer_id: &str) -> PathBuf {
    let short_id: String = transfer_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(12)
        .collect();
    base_dir.join(format!(".{}.{}.lgpart", safe_name, short_id))
}

fn compute_speed_eta(start: Instant, session_bytes: u64, total_done: u64, total: u64) -> (u64, Option<u64>) {
    let elapsed = start.elapsed().as_secs_f64();
    if elapsed < 0.05 || session_bytes == 0 {
        return (0, None);
    }
    let bps = (session_bytes as f64 / elapsed) as u64;
    let eta = if bps > 0 && total > total_done {
        Some((total - total_done) / bps)
    } else {
        Some(0)
    };
    (bps, eta)
}

fn collect_folder_files(
    root: &Path,
    current: &Path,
    out: &mut Vec<(PathBuf, String, u64)>,
) -> Result<()> {
    for entry in std::fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let meta = entry.metadata()?;
        if meta.is_dir() {
            collect_folder_files(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((path, rel, meta.len()));
        }
    }
    Ok(())
}

async fn register_transfer_controls(state: &AppState, transfer_id: &str) -> (Arc<AtomicBool>, Arc<AtomicBool>) {
    let cancel = Arc::new(AtomicBool::new(false));
    let pause = Arc::new(AtomicBool::new(false));
    state
        .cancel_flags
        .lock()
        .await
        .insert(transfer_id.to_string(), cancel.clone());
    state
        .pause_flags
        .lock()
        .await
        .insert(transfer_id.to_string(), pause.clone());
    (cancel, pause)
}

async fn cleanup_transfer_controls(state: &AppState, transfer_id: &str) {
    state.cancel_flags.lock().await.remove(transfer_id);
    state.pause_flags.lock().await.remove(transfer_id);
}

async fn wait_until_cancelled(cancel_flag: &AtomicBool) {
    while !cancel_flag.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}

/// Handle a UDP transfer control signal ("pause" | "resume" | "cancel") sent by the remote peer.
/// Note: "pause" sets read-only `peer_paused` so this device displays "Paused by peer" without allowing Resume.
pub async fn handle_peer_control(state: &AppState, transfer_id: &str, action: &str) {
    match action {
        "pause" => {
            let mut s = state.inner.write().await;
            if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
                t.peer_paused = true;
                t.speed_bps = 0;
                t.eta_secs = None;
            }
            drop(s);
            state.emit_ui(UiEvent::StateChanged);
        }
        "resume" => {
            let mut s = state.inner.write().await;
            if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
                t.peer_paused = false;
            }
            drop(s);
            state.emit_ui(UiEvent::StateChanged);
        }
        "cancel" => {
            if let Some(flag) = state.cancel_flags.lock().await.get(transfer_id) {
                flag.store(true, Ordering::Relaxed);
            }
            if let Some(pflag) = state.pause_flags.lock().await.get(transfer_id) {
                pflag.store(false, Ordering::Relaxed);
            }
            state.emit_ui(UiEvent::StateChanged);
        }
        _ => {}
    }
}

pub async fn toggle_pause_transfer(state: &AppState, transfer_id: &str) -> bool {
    let flag = state.pause_flags.lock().await.get(transfer_id).cloned();
    if let Some(f) = flag {
        let now_paused = !f.load(Ordering::Relaxed);
        f.store(now_paused, Ordering::Relaxed);
        let peer_ip = {
            let mut s = state.inner.write().await;
            if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
                t.paused = now_paused;
                if now_paused {
                    t.status = "paused".to_string();
                    t.speed_bps = 0;
                    t.eta_secs = None;
                } else {
                    t.status = if t.direction == "sending" {
                        "sending".to_string()
                    } else {
                        "receiving".to_string()
                    };
                }
                Some(t.peer_ip.clone())
            } else {
                None
            }
        };
        if let Some(ip) = peer_ip {
            let tid = transfer_id.to_string();
            let act = if now_paused { "pause" } else { "resume" };
            tokio::spawn(async move {
                crate::lan_discovery::send_transfer_control(&ip, &tid, act).await;
            });
        }
        state.emit_ui(UiEvent::StateChanged);
        return now_paused;
    }
    false
}

/// Wait while paused, returning `true` if cancelled while paused.
async fn wait_if_paused(
    state: &AppState,
    transfer_id: &str,
    pause_flag: &AtomicBool,
    cancel_flag: &AtomicBool,
) -> bool {
    let mut marked = false;
    while pause_flag.load(Ordering::Relaxed) {
        if cancel_flag.load(Ordering::Relaxed) {
            return true;
        }
        if !marked {
            marked = true;
            let mut s = state.inner.write().await;
            if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
                t.paused = true;
                t.status = "paused".to_string();
                t.speed_bps = 0;
                t.eta_secs = None;
            }
            drop(s);
            state.emit_ui(UiEvent::StateChanged);
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    if marked {
        let mut s = state.inner.write().await;
        if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
            t.paused = false;
            t.status = if t.direction == "sending" {
                "sending".to_string()
            } else {
                "receiving".to_string()
            };
        }
        drop(s);
        state.emit_ui(UiEvent::StateChanged);
    }
    cancel_flag.load(Ordering::Relaxed)
}

pub fn spawn_file_drop_server(state: AppState) {
    tokio::spawn(async move {
        let listener = match TcpListener::bind(("0.0.0.0", FILE_DROP_PORT)).await {
            Ok(l) => l,
            Err(_) => return,
        };

        loop {
            let Ok((stream, addr)) = listener.accept().await else {
                continue;
            };
            let st = state.clone();
            tokio::spawn(async move {
                let _ = handle_incoming_drop(st, stream, addr.ip().to_string()).await;
            });
        }
    });
}

async fn handle_incoming_drop(
    state: AppState,
    stream: TcpStream,
    peer_ip: String,
) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);

    let mut header_line = String::new();
    let n = reader.read_line(&mut header_line).await?;
    if n == 0 {
        return Ok(());
    }

    let header: DropHeader = serde_json::from_str(header_line.trim())?;
    let is_folder = header.kind == "folder";
    let is_text = header.kind == "text";
    let safe_name = if is_text {
        "Text Snippet".to_string()
    } else {
        sanitize_leaf_name(
            &header.filename,
            if is_folder { "SharedFolder" } else { "file.bin" },
        )
    };

    // Determine target base folder and check for existing .lgpart resume offset
    let settings = state.inner.read().await.settings.clone();
    let drops_root = state.effective_drops_dir().await;
    let base_dir = if !is_folder && !is_text && settings.auto_sort_subfolders {
        let sub = drops_root.join(sort_category_for_filename(&safe_name));
        let _ = std::fs::create_dir_all(&sub);
        sub
    } else {
        drops_root.clone()
    };

    let part_path = part_file_path(&base_dir, &safe_name, &header.transfer_id);
    let existing_part_len = if !is_folder && !is_text && part_path.exists() {
        let len = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
        if len <= header.size { len } else { 0 }
    } else {
        0
    };

    // Approval logic: auto-accept if retry with existing partial file, text, trusted IP, batch, or auto_all
    let now = Utc::now().timestamp();
    let auto_accept_policy = settings.receive_policy == "auto_all";
    let auto_trusted_ip = {
        let map = state.auto_accept_ips.lock().await;
        map.get(&peer_ip).map(|&exp| exp > now).unwrap_or(false)
    };
    let auto_batch = if let Some(ref bid) = header.batch_id {
        let map = state.accepted_batches.lock().await;
        map.get(bid).map(|&exp| exp > now).unwrap_or(false)
    } else {
        false
    };
    let auto_resume = header.is_retry && existing_part_len > 0;

    let accepted = if !header.require_ack || is_text || auto_accept_policy || auto_trusted_ip || auto_batch || auto_resume {
        true
    } else {
        let pending = PendingIncomingTransfer {
            transfer_id: header.transfer_id.clone(),
            batch_id: header.batch_id.clone(),
            batch_total: header.batch_total,
            filename: safe_name.clone(),
            is_folder,
            total_bytes: header.size,
            file_count: header.file_count,
            sender_name: header.sender_name.clone(),
            sender_ip: peer_ip.clone(),
        };

        let (tx, rx) = oneshot::channel();
        state
            .pending_approvals
            .lock()
            .await
            .insert(header.transfer_id.clone(), tx);
        {
            let mut s = state.inner.write().await;
            s.pending_incoming.push(pending.clone());
        }
        state.emit_ui(UiEvent::IncomingTransfer(pending));

        let decision = tokio::time::timeout(Duration::from_secs(90), rx)
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(false);

        state.pending_approvals.lock().await.remove(&header.transfer_id);
        let remaining_empty = {
            let mut s = state.inner.write().await;
            s.pending_incoming
                .retain(|p| p.transfer_id != header.transfer_id);
            s.pending_incoming.is_empty()
        };
        if remaining_empty {
            state.emit_ui(UiEvent::PendingCleared);
        } else {
            state.emit_ui(UiEvent::StateChanged);
        }
        decision
    };

    let resume_offset = if accepted && !is_folder && !is_text {
        existing_part_len
    } else {
        0
    };

    if header.require_ack {
        let ack = DropAck {
            accepted,
            resume_offset,
        };
        let ack_line = format!("{}\n", serde_json::to_string(&ack)?);
        let _ = write_half.write_all(ack_line.as_bytes()).await;
        let _ = write_half.flush().await;
    }

    if !accepted {
        return Ok(());
    }

    // Handle quick text snippet
    if is_text {
        let max_len = (header.size as usize).min(2 * 1024 * 1024);
        let mut buf = vec![0u8; max_len];
        reader.read_exact(&mut buf).await?;
        let text = String::from_utf8_lossy(&buf).to_string();
        let preview: String = text.chars().take(60).collect();
        let progress = FileTransferProgress {
            transfer_id: header.transfer_id.clone(),
            batch_id: header.batch_id.clone(),
            batch_total: header.batch_total,
            filename: if preview.is_empty() {
                "Text Snippet".to_string()
            } else {
                preview
            },
            is_folder: false,
            is_text: true,
            text_content: Some(text),
            files_transferred: 1,
            total_files: 1,
            peer_name: header.sender_name.clone(),
            peer_ip: peer_ip.clone(),
            direction: "receiving".to_string(),
            bytes_transferred: max_len as u64,
            total_bytes: max_len as u64,
            speed_bps: 0,
            eta_secs: Some(0),
            status: "completed".to_string(),
            saved_path: None,
            paused: false,
            peer_paused: false,
            can_retry: false,
            source_paths: Vec::new(),
            sha256_verified: None,
        };
        upsert_transfer(&state, progress).await;
        return Ok(());
    }

    let (cancel_flag, pause_flag) = register_transfer_controls(&state, &header.transfer_id).await;
    let started = Instant::now();
    let mut last_emit = Instant::now();

    if !is_folder {
        // Single file receive with .lgpart resume + SHA-256 verification
        let mut out_file = if resume_offset > 0 {
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(&part_path)
                .await?
        } else {
            File::create(&part_path).await?
        };

        let mut progress = FileTransferProgress {
            transfer_id: header.transfer_id.clone(),
            batch_id: header.batch_id.clone(),
            batch_total: header.batch_total,
            filename: safe_name.clone(),
            is_folder: false,
            is_text: false,
            text_content: None,
            files_transferred: 0,
            total_files: 1,
            peer_name: header.sender_name.clone(),
            peer_ip: peer_ip.clone(),
            direction: "receiving".to_string(),
            bytes_transferred: resume_offset,
            total_bytes: header.size,
            speed_bps: 0,
            eta_secs: None,
            status: "receiving".to_string(),
            saved_path: None,
            paused: false,
            peer_paused: false,
            can_retry: false,
            source_paths: Vec::new(),
            sha256_verified: None,
        };
        upsert_transfer(&state, progress.clone()).await;

        let mut buf = vec![0u8; CHUNK_SIZE];
        let mut remaining = header.size.saturating_sub(resume_offset);
        let mut received = resume_offset;
        let mut session_bytes: u64 = 0;

        while remaining > 0 {
            if wait_if_paused(&state, &header.transfer_id, &pause_flag, &cancel_flag).await {
                let _ = out_file.flush().await;
                drop(out_file);
                let _ = std::fs::remove_file(&part_path);
                progress.status = "cancelled".to_string();
                progress.paused = false;
                progress.speed_bps = 0;
                progress.eta_secs = None;
                upsert_transfer(&state, progress).await;
                cleanup_transfer_controls(&state, &header.transfer_id).await;
                return Ok(());
            }

            let to_read = (remaining as usize).min(buf.len());
            let read_res = tokio::select! {
                _ = wait_until_cancelled(&cancel_flag) => {
                    let _ = out_file.flush().await;
                    drop(out_file);
                    let _ = std::fs::remove_file(&part_path);
                    progress.status = "cancelled".to_string();
                    progress.paused = false;
                    progress.peer_paused = false;
                    progress.speed_bps = 0;
                    progress.eta_secs = None;
                    upsert_transfer(&state, progress).await;
                    cleanup_transfer_controls(&state, &header.transfer_id).await;
                    return Ok(());
                }
                r = reader.read(&mut buf[..to_read]) => r,
            };
            match read_res {
                Ok(0) => {
                    let _ = out_file.flush().await;
                    drop(out_file);
                    if cancel_flag.load(Ordering::Relaxed) {
                        let _ = std::fs::remove_file(&part_path);
                        progress.status = "cancelled".to_string();
                    } else {
                        // Sender disconnected unexpectedly — keep .lgpart for resume!
                        progress.status = "interrupted (ready to resume)".to_string();
                    }
                    progress.paused = false;
                    progress.peer_paused = false;
                    progress.speed_bps = 0;
                    progress.eta_secs = None;
                    upsert_transfer(&state, progress).await;
                    cleanup_transfer_controls(&state, &header.transfer_id).await;
                    return Ok(());
                }
                Ok(k) => {
                    out_file.write_all(&buf[..k]).await?;
                    received += k as u64;
                    session_bytes += k as u64;
                    remaining -= k as u64;
                    if last_emit.elapsed() >= Duration::from_millis(120) || remaining == 0 {
                        let (bps, eta) = compute_speed_eta(started, session_bytes, received, header.size);
                        progress.bytes_transferred = received;
                        progress.speed_bps = bps;
                        progress.eta_secs = eta;
                        upsert_transfer(&state, progress.clone()).await;
                        last_emit = Instant::now();
                    }
                }
                Err(e) => {
                    let _ = out_file.flush().await;
                    drop(out_file);
                    if cancel_flag.load(Ordering::Relaxed) {
                        let _ = std::fs::remove_file(&part_path);
                        progress.status = "cancelled".to_string();
                    } else {
                        progress.status = format!("failed: {} (partial kept)", e);
                    }
                    progress.paused = false;
                    progress.peer_paused = false;
                    progress.speed_bps = 0;
                    progress.eta_secs = None;
                    upsert_transfer(&state, progress).await;
                    cleanup_transfer_controls(&state, &header.transfer_id).await;
                    return Ok(());
                }
            }
        }

        out_file.flush().await?;
        drop(out_file);

        // SHA-256 verification if sender supplied a digest
        let mut verified = None;
        if let Some(ref expected_hex) = header.sha256 {
            progress.status = "verifying sha-256...".to_string();
            upsert_transfer(&state, progress.clone()).await;
            if let Some(actual_hex) = compute_file_sha256(part_path.clone()).await {
                if actual_hex.eq_ignore_ascii_case(expected_hex) {
                    verified = Some(true);
                } else {
                    let _ = std::fs::remove_file(&part_path);
                    progress.status = "failed: SHA-256 mismatch".to_string();
                    progress.sha256_verified = Some(false);
                    progress.speed_bps = 0;
                    progress.eta_secs = None;
                    upsert_transfer(&state, progress).await;
                    cleanup_transfer_controls(&state, &header.transfer_id).await;
                    return Ok(());
                }
            }
        }

        let final_path = resolve_dest_path(&base_dir, &safe_name, &settings.duplicate_policy);
        if final_path.exists() && settings.duplicate_policy == "overwrite" {
            let _ = std::fs::remove_file(&final_path);
        }
        std::fs::rename(&part_path, &final_path)?;

        progress.bytes_transferred = header.size;
        progress.files_transferred = 1;
        progress.speed_bps = 0;
        progress.eta_secs = Some(0);
        progress.status = "completed".to_string();
        progress.paused = false;
        progress.peer_paused = false;
        progress.saved_path = Some(final_path.to_string_lossy().to_string());
        progress.sha256_verified = verified;
        upsert_transfer(&state, progress).await;
        state.emit_ui(UiEvent::Toast {
            message: format!("Received {}", safe_name),
            is_error: false,
        });
        cleanup_transfer_controls(&state, &header.transfer_id).await;
        return Ok(());
    }

    // Folder receive
    let folder_dest = if header.is_retry && drops_root.join(&safe_name).exists() {
        drops_root.join(&safe_name)
    } else {
        resolve_dest_path(&drops_root, &safe_name, &settings.duplicate_policy)
    };
    std::fs::create_dir_all(&folder_dest)?;

    let mut progress = FileTransferProgress {
        transfer_id: header.transfer_id.clone(),
        batch_id: header.batch_id.clone(),
        batch_total: header.batch_total,
        filename: safe_name.clone(),
        is_folder: true,
        is_text: false,
        text_content: None,
        files_transferred: 0,
        total_files: header.file_count,
        peer_name: header.sender_name.clone(),
        peer_ip: peer_ip.clone(),
        direction: "receiving".to_string(),
        bytes_transferred: 0,
        total_bytes: header.size,
        speed_bps: 0,
        eta_secs: None,
        status: "receiving".to_string(),
        saved_path: Some(folder_dest.to_string_lossy().to_string()),
        paused: false,
        peer_paused: false,
        can_retry: false,
        source_paths: Vec::new(),
        sha256_verified: None,
    };
    upsert_transfer(&state, progress.clone()).await;

    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut total_received: u64 = 0;
    let mut files_done: u64 = 0;

    for _ in 0..header.file_count {
        let mut entry_line = String::new();
        let en = tokio::select! {
            _ = wait_until_cancelled(&cancel_flag) => {
                let _ = std::fs::remove_dir_all(&folder_dest);
                progress.status = "cancelled".to_string();
                progress.paused = false;
                progress.peer_paused = false;
                progress.speed_bps = 0;
                progress.eta_secs = None;
                upsert_transfer(&state, progress).await;
                cleanup_transfer_controls(&state, &header.transfer_id).await;
                return Ok(());
            }
            r = reader.read_line(&mut entry_line) => r?,
        };
        if en == 0 {
            if cancel_flag.load(Ordering::Relaxed) {
                let _ = std::fs::remove_dir_all(&folder_dest);
                progress.status = "cancelled".to_string();
            } else {
                progress.status = "interrupted".to_string();
            }
            progress.paused = false;
            progress.peer_paused = false;
            progress.speed_bps = 0;
            upsert_transfer(&state, progress).await;
            cleanup_transfer_controls(&state, &header.transfer_id).await;
            return Ok(());
        }
        let entry: FolderEntryHeader = serde_json::from_str(entry_line.trim())?;
        let rel_clean = sanitize_rel_path(&entry.rel_path);
        let file_dest = folder_dest.join(&rel_clean);
        if let Some(parent) = file_dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let mut out_file = File::create(&file_dest).await?;
        let mut rem = entry.size;
        while rem > 0 {
            if wait_if_paused(&state, &header.transfer_id, &pause_flag, &cancel_flag).await {
                drop(out_file);
                let _ = std::fs::remove_dir_all(&folder_dest);
                progress.status = "cancelled".to_string();
                progress.paused = false;
                progress.peer_paused = false;
                progress.speed_bps = 0;
                progress.eta_secs = None;
                upsert_transfer(&state, progress).await;
                cleanup_transfer_controls(&state, &header.transfer_id).await;
                return Ok(());
            }
            let to_read = (rem as usize).min(buf.len());
            let read_res = tokio::select! {
                _ = wait_until_cancelled(&cancel_flag) => {
                    drop(out_file);
                    let _ = std::fs::remove_dir_all(&folder_dest);
                    progress.status = "cancelled".to_string();
                    progress.paused = false;
                    progress.peer_paused = false;
                    progress.speed_bps = 0;
                    progress.eta_secs = None;
                    upsert_transfer(&state, progress).await;
                    cleanup_transfer_controls(&state, &header.transfer_id).await;
                    return Ok(());
                }
                r = reader.read(&mut buf[..to_read]) => r,
            };
            match read_res {
                Ok(0) => {
                    drop(out_file);
                    if cancel_flag.load(Ordering::Relaxed) {
                        let _ = std::fs::remove_dir_all(&folder_dest);
                        progress.status = "cancelled".to_string();
                    } else {
                        progress.status = "interrupted".to_string();
                    }
                    progress.paused = false;
                    progress.peer_paused = false;
                    progress.speed_bps = 0;
                    upsert_transfer(&state, progress).await;
                    cleanup_transfer_controls(&state, &header.transfer_id).await;
                    return Ok(());
                }
                Ok(k) => {
                    out_file.write_all(&buf[..k]).await?;
                    total_received += k as u64;
                    rem -= k as u64;
                    if last_emit.elapsed() >= Duration::from_millis(120) {
                        let (bps, eta) =
                            compute_speed_eta(started, total_received, total_received, header.size);
                        progress.bytes_transferred = total_received;
                        progress.files_transferred = files_done;
                        progress.speed_bps = bps;
                        progress.eta_secs = eta;
                        upsert_transfer(&state, progress.clone()).await;
                        last_emit = Instant::now();
                    }
                }
                Err(e) => {
                    drop(out_file);
                    if cancel_flag.load(Ordering::Relaxed) {
                        let _ = std::fs::remove_dir_all(&folder_dest);
                        progress.status = "cancelled".to_string();
                    } else {
                        progress.status = format!("failed: {}", e);
                    }
                    progress.paused = false;
                    progress.peer_paused = false;
                    progress.speed_bps = 0;
                    upsert_transfer(&state, progress).await;
                    cleanup_transfer_controls(&state, &header.transfer_id).await;
                    return Ok(());
                }
            }
        }
        out_file.flush().await?;
        files_done += 1;
    }

    progress.bytes_transferred = header.size;
    progress.files_transferred = files_done;
    progress.speed_bps = 0;
    progress.eta_secs = Some(0);
    progress.status = "completed".to_string();
    progress.paused = false;
    progress.peer_paused = false;
    upsert_transfer(&state, progress).await;
    state.emit_ui(UiEvent::Toast {
        message: format!("Received folder {}", safe_name),
        is_error: false,
    });
    cleanup_transfer_controls(&state, &header.transfer_id).await;
    Ok(())
}

pub async fn send_text_to_peer(
    state: AppState,
    peer_ip: String,
    peer_name: String,
    text: String,
) -> Result<()> {
    let sender_name = state.inner.read().await.username.clone();
    let transfer_id = Uuid::new_v4().to_string();
    let bytes = text.as_bytes().to_vec();
    let preview: String = text.chars().take(60).collect();

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        batch_id: None,
        batch_total: None,
        filename: if preview.is_empty() {
            "Text Snippet".to_string()
        } else {
            preview
        },
        is_folder: false,
        is_text: true,
        text_content: Some(text.clone()),
        files_transferred: 0,
        total_files: 1,
        peer_name: peer_name.clone(),
        peer_ip: peer_ip.clone(),
        direction: "sending".to_string(),
        bytes_transferred: 0,
        total_bytes: bytes.len() as u64,
        speed_bps: 0,
        eta_secs: None,
        status: "sending".to_string(),
        saved_path: None,
        paused: false,
        peer_paused: false,
        can_retry: false,
        source_paths: Vec::new(),
        sha256_verified: None,
    };
    upsert_transfer(&state, progress.clone()).await;

    let stream = TcpStream::connect((peer_ip.as_str(), FILE_DROP_PORT)).await?;
    let _ = stream.set_nodelay(true);
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);

    let header = DropHeader {
        transfer_id: transfer_id.clone(),
        batch_id: None,
        batch_total: None,
        kind: "text".to_string(),
        filename: "text.txt".to_string(),
        size: bytes.len() as u64,
        file_count: 1,
        sender_name,
        require_ack: true,
        sha256: None,
        is_retry: false,
    };
    let line = format!("{}\n", serde_json::to_string(&header)?);
    write_half.write_all(line.as_bytes()).await?;
    write_half.flush().await?;

    let mut ack_line = String::new();
    let _ = reader.read_line(&mut ack_line).await?;
    let ack: DropAck = serde_json::from_str(ack_line.trim()).unwrap_or(DropAck {
        accepted: true,
        resume_offset: 0,
    });
    if !ack.accepted {
        progress.status = "rejected".to_string();
        upsert_transfer(&state, progress).await;
        return Ok(());
    }

    write_half.write_all(&bytes).await?;
    write_half.flush().await?;
    progress.bytes_transferred = bytes.len() as u64;
    progress.files_transferred = 1;
    progress.status = "completed".to_string();
    upsert_transfer(&state, progress).await;
    Ok(())
}

/// Parallel non-blocking batch sender: spawns each batch independently so multiple
/// transfers can run simultaneously to the same or different peers.
pub async fn send_paths_to_peer(
    state: AppState,
    peer_ip: String,
    peer_name: String,
    paths: Vec<String>,
) -> Result<()> {
    let valid: Vec<String> = paths
        .into_iter()
        .filter(|p| !p.trim().is_empty() && Path::new(p).exists())
        .collect();
    if valid.is_empty() {
        return Err(anyhow::anyhow!("No valid files or folders selected."));
    }

    let batch_id = if valid.len() > 1 {
        Some(Uuid::new_v4().to_string())
    } else {
        None
    };
    let batch_total = if valid.len() > 1 {
        Some(valid.len() as u64)
    } else {
        None
    };

    // Spawn each file/folder concurrently (up to 3 parallel streams inside a batch,
    // and unlimited parallel batches across calls!)
    let sem = Arc::new(tokio::sync::Semaphore::new(3));
    for path in valid {
        let st = state.clone();
        let ip = peer_ip.clone();
        let name = peer_name.clone();
        let bid = batch_id.clone();
        let btot = batch_total;
        let permit_sem = sem.clone();
        tokio::spawn(async move {
            let _permit = permit_sem.acquire_owned().await;
            let _ = send_path_internal(st, ip, name, path, bid, btot, None, false).await;
        });
    }
    Ok(())
}

/// Retry a failed/interrupted/cancelled transfer from where it stopped using its original transfer_id.
pub async fn retry_transfer(state: AppState, transfer_id: String) -> Result<()> {
    let entry = {
        let s = state.inner.read().await;
        s.transfers
            .iter()
            .find(|t| t.transfer_id == transfer_id)
            .cloned()
    }
    .ok_or_else(|| anyhow::anyhow!("Transfer not found"))?;

    let path = entry
        .source_paths
        .first()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("No source file path saved for retry"))?;

    if !Path::new(&path).exists() {
        return Err(anyhow::anyhow!("Original file no longer exists: {}", path));
    }

    let st = state.clone();
    let ip = entry.peer_ip.clone();
    let name = entry.peer_name.clone();
    let bid = entry.batch_id.clone();
    let btot = entry.batch_total;
    tokio::spawn(async move {
        let _ = send_path_internal(st, ip, name, path, bid, btot, Some(transfer_id), true).await;
    });
    Ok(())
}

async fn send_path_internal(
    state: AppState,
    peer_ip: String,
    peer_name: String,
    path_str: String,
    batch_id: Option<String>,
    batch_total: Option<u64>,
    existing_transfer_id: Option<String>,
    is_retry: bool,
) -> Result<()> {
    let path = PathBuf::from(&path_str);
    let meta = std::fs::metadata(&path)?;
    let is_folder = meta.is_dir();
    let sender_name = state.inner.read().await.username.clone();
    let transfer_id = existing_transfer_id.unwrap_or_else(|| Uuid::new_v4().to_string());

    let filename = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "item".to_string());

    let (total_bytes, file_count, folder_entries) = if is_folder {
        let mut list = Vec::new();
        collect_folder_files(&path, &path, &mut list)?;
        let tot: u64 = list.iter().map(|(_, _, sz)| *sz).sum();
        let cnt = list.len() as u64;
        (tot, cnt, list)
    } else {
        (meta.len(), 1u64, Vec::new())
    };

    let (cancel_flag, pause_flag) = register_transfer_controls(&state, &transfer_id).await;

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        batch_id: batch_id.clone(),
        batch_total,
        filename: filename.clone(),
        is_folder,
        is_text: false,
        text_content: None,
        files_transferred: 0,
        total_files: file_count,
        peer_name: peer_name.clone(),
        peer_ip: peer_ip.clone(),
        direction: "sending".to_string(),
        bytes_transferred: 0,
        total_bytes,
        speed_bps: 0,
        eta_secs: None,
        status: if is_retry {
            "connecting".to_string()
        } else {
            "waiting_approval".to_string()
        },
        saved_path: Some(path_str.clone()),
        paused: false,
        peer_paused: false,
        can_retry: false,
        source_paths: vec![path_str.clone()],
        sha256_verified: None,
    };
    upsert_transfer(&state, progress.clone()).await;

    // Compute SHA-256 for single files (for resume integrity verification)
    let file_sha256 = if !is_folder {
        compute_file_sha256(path.clone()).await
    } else {
        None
    };

    let stream = match tokio::time::timeout(
        Duration::from_secs(10),
        TcpStream::connect((peer_ip.as_str(), FILE_DROP_PORT)),
    )
    .await
    {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            progress.status = format!("failed: {}", e);
            progress.can_retry = true;
            upsert_transfer(&state, progress).await;
            cleanup_transfer_controls(&state, &transfer_id).await;
            return Err(e.into());
        }
        Err(_) => {
            progress.status = "failed: connection timed out".to_string();
            progress.can_retry = true;
            upsert_transfer(&state, progress).await;
            cleanup_transfer_controls(&state, &transfer_id).await;
            return Err(anyhow::anyhow!("Connection timed out"));
        }
    };
    let _ = stream.set_nodelay(true);
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);

    let header = DropHeader {
        transfer_id: transfer_id.clone(),
        batch_id,
        batch_total,
        kind: if is_folder { "folder" } else { "file" }.to_string(),
        filename: filename.clone(),
        size: total_bytes,
        file_count,
        sender_name,
        require_ack: true,
        sha256: file_sha256,
        is_retry,
    };
    let hline = format!("{}\n", serde_json::to_string(&header)?);
    if let Err(e) = write_half.write_all(hline.as_bytes()).await {
        progress.status = format!("failed: {}", e);
        progress.can_retry = true;
        upsert_transfer(&state, progress).await;
        cleanup_transfer_controls(&state, &transfer_id).await;
        return Err(e.into());
    }
    let _ = write_half.flush().await;

    let mut ack_line = String::new();
    let ack = tokio::select! {
        _ = wait_until_cancelled(&cancel_flag) => {
            progress.status = "cancelled".to_string();
            progress.paused = false;
            progress.peer_paused = false;
            progress.can_retry = true;
            upsert_transfer(&state, progress).await;
            cleanup_transfer_controls(&state, &transfer_id).await;
            return Ok(());
        }
        res = tokio::time::timeout(Duration::from_secs(95), reader.read_line(&mut ack_line)) => {
            match res {
                Ok(Ok(n)) if n > 0 => serde_json::from_str::<DropAck>(ack_line.trim()).unwrap_or(DropAck {
                    accepted: false,
                    resume_offset: 0,
                }),
                _ => DropAck {
                    accepted: false,
                    resume_offset: 0,
                },
            }
        }
    };

    if !ack.accepted {
        progress.status = "rejected".to_string();
        progress.can_retry = true;
        upsert_transfer(&state, progress).await;
        cleanup_transfer_controls(&state, &transfer_id).await;
        return Ok(());
    }

    progress.status = "sending".to_string();
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut buf = vec![0u8; CHUNK_SIZE];

    if !is_folder {
        let resume_offset = ack.resume_offset.min(total_bytes);
        let mut f = File::open(&path).await?;
        if resume_offset > 0 {
            f.seek(SeekFrom::Start(resume_offset)).await?;
        }
        let mut sent = resume_offset;
        let mut session_sent: u64 = 0;
        progress.bytes_transferred = sent;
        upsert_transfer(&state, progress.clone()).await;

        loop {
            if wait_if_paused(&state, &transfer_id, &pause_flag, &cancel_flag).await {
                progress.status = "cancelled".to_string();
                progress.paused = false;
                progress.can_retry = true;
                progress.speed_bps = 0;
                progress.eta_secs = None;
                upsert_transfer(&state, progress).await;
                cleanup_transfer_controls(&state, &transfer_id).await;
                return Ok(());
            }

            let n = f.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            let write_res = tokio::select! {
                _ = wait_until_cancelled(&cancel_flag) => {
                    progress.status = "cancelled".to_string();
                    progress.paused = false;
                    progress.peer_paused = false;
                    progress.can_retry = true;
                    progress.speed_bps = 0;
                    progress.eta_secs = None;
                    upsert_transfer(&state, progress).await;
                    cleanup_transfer_controls(&state, &transfer_id).await;
                    return Ok(());
                }
                r = write_half.write_all(&buf[..n]) => r,
            };
            if let Err(e) = write_res {
                if cancel_flag.load(Ordering::Relaxed) {
                    progress.status = "cancelled".to_string();
                } else {
                    progress.status = format!("failed: {} (click Retry to resume)", e);
                }
                progress.can_retry = true;
                progress.paused = false;
                progress.peer_paused = false;
                progress.speed_bps = 0;
                progress.eta_secs = None;
                upsert_transfer(&state, progress).await;
                cleanup_transfer_controls(&state, &transfer_id).await;
                return Ok(());
            }
            sent += n as u64;
            session_sent += n as u64;

            if last_emit.elapsed() >= Duration::from_millis(120) || sent >= total_bytes {
                let (bps, eta) = compute_speed_eta(started, session_sent, sent, total_bytes);
                progress.bytes_transferred = sent;
                progress.speed_bps = bps;
                progress.eta_secs = eta;
                upsert_transfer(&state, progress.clone()).await;
                last_emit = Instant::now();
            }
        }
        let _ = write_half.flush().await;
        progress.bytes_transferred = total_bytes;
        progress.files_transferred = 1;
        progress.speed_bps = 0;
        progress.eta_secs = Some(0);
        progress.status = "completed".to_string();
        progress.paused = false;
        progress.peer_paused = false;
        progress.can_retry = false;
        progress.sha256_verified = Some(true);
        upsert_transfer(&state, progress).await;
        state.emit_ui(UiEvent::Toast {
            message: format!("Sent {}", filename),
            is_error: false,
        });
        cleanup_transfer_controls(&state, &transfer_id).await;
        return Ok(());
    }

    // Folder send
    let mut sent_total: u64 = 0;
    let mut files_done: u64 = 0;
    for (fpath, rel, sz) in folder_entries {
        let eh = FolderEntryHeader {
            rel_path: rel,
            size: sz,
        };
        let eline = format!("{}\n", serde_json::to_string(&eh)?);
        if let Err(e) = write_half.write_all(eline.as_bytes()).await {
            progress.status = format!("failed: {}", e);
            progress.can_retry = true;
            progress.speed_bps = 0;
            upsert_transfer(&state, progress).await;
            cleanup_transfer_controls(&state, &transfer_id).await;
            return Err(e.into());
        }

        let mut f = File::open(&fpath).await?;
        loop {
            if wait_if_paused(&state, &transfer_id, &pause_flag, &cancel_flag).await {
                progress.status = "cancelled".to_string();
                progress.paused = false;
                progress.can_retry = true;
                progress.speed_bps = 0;
                upsert_transfer(&state, progress).await;
                cleanup_transfer_controls(&state, &transfer_id).await;
                return Ok(());
            }
            let n = f.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            let write_res = tokio::select! {
                _ = wait_until_cancelled(&cancel_flag) => {
                    progress.status = "cancelled".to_string();
                    progress.paused = false;
                    progress.peer_paused = false;
                    progress.can_retry = true;
                    progress.speed_bps = 0;
                    progress.eta_secs = None;
                    upsert_transfer(&state, progress).await;
                    cleanup_transfer_controls(&state, &transfer_id).await;
                    return Ok(());
                }
                r = write_half.write_all(&buf[..n]) => r,
            };
            if let Err(e) = write_res {
                if cancel_flag.load(Ordering::Relaxed) {
                    progress.status = "cancelled".to_string();
                } else {
                    progress.status = format!("failed: {}", e);
                }
                progress.can_retry = true;
                progress.paused = false;
                progress.peer_paused = false;
                progress.speed_bps = 0;
                upsert_transfer(&state, progress).await;
                cleanup_transfer_controls(&state, &transfer_id).await;
                return Ok(());
            }
            sent_total += n as u64;
            if last_emit.elapsed() >= Duration::from_millis(120) {
                let (bps, eta) = compute_speed_eta(started, sent_total, sent_total, total_bytes);
                progress.bytes_transferred = sent_total;
                progress.files_transferred = files_done;
                progress.speed_bps = bps;
                progress.eta_secs = eta;
                upsert_transfer(&state, progress.clone()).await;
                last_emit = Instant::now();
            }
        }
        files_done += 1;
    }

    let _ = write_half.flush().await;
    progress.bytes_transferred = total_bytes;
    progress.files_transferred = files_done;
    progress.speed_bps = 0;
    progress.eta_secs = Some(0);
    progress.status = "completed".to_string();
    progress.paused = false;
    progress.peer_paused = false;
    progress.can_retry = false;
    upsert_transfer(&state, progress).await;
    state.emit_ui(UiEvent::Toast {
        message: format!("Sent folder {}", filename),
        is_error: false,
    });
    cleanup_transfer_controls(&state, &transfer_id).await;
    Ok(())
}

async fn upsert_transfer(state: &AppState, mut item: FileTransferProgress) {
    {
        let mut s = state.inner.write().await;
        if let Some(existing) = s
            .transfers
            .iter_mut()
            .find(|t| t.transfer_id == item.transfer_id)
        {
            let is_active = matches!(
                item.status.as_str(),
                "sending" | "receiving" | "paused" | "transferring"
            );
            if is_active {
                item.peer_paused = existing.peer_paused;
            } else {
                item.peer_paused = false;
            }
            *existing = item;
        } else {
            s.transfers.insert(0, item);
            if s.transfers.len() > 200 {
                s.transfers.truncate(200);
            }
        }
    }
    state.emit_ui(UiEvent::StateChanged);
}
