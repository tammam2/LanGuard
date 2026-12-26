use crate::models::{FileTransferProgress, PendingIncomingTransfer};
use crate::settings::default_drops_dir;
use crate::state::AppState;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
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
}

#[derive(Debug, Serialize, Deserialize)]
struct DropAck {
    accepted: bool,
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

/// Determine auto-sort category subfolder for a single received file.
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

/// Resolve duplicate file path based on user's duplicate_policy ("auto_rename" vs "overwrite").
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

fn compute_speed_eta(start: Instant, done: u64, total: u64) -> (u64, Option<u64>) {
    let elapsed = start.elapsed().as_secs_f64();
    if elapsed < 0.05 || done == 0 {
        return (0, None);
    }
    let bps = (done as f64 / elapsed) as u64;
    let eta = if bps > 0 && total > done {
        Some((total - done) / bps)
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


pub fn show_incoming_popup_if_unfocused(app: &AppHandle) {
    let main_focused = app
        .get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    if main_focused {
        return;
    }

    if let Some(win) = app.get_webview_window("incoming-notify") {
        let _ = win.show();
        return;
    }

    let popup_w = 390.0_f64;
    let popup_h = 190.0_f64;
    let (pos_x, pos_y) = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let scale = m.scale_factor();
            let sw = m.size().width as f64 / scale;
            let sh = m.size().height as f64 / scale;
            ((sw - popup_w - 20.0).max(20.0), (sh - popup_h - 64.0).max(20.0))
        })
        .unwrap_or((900.0, 520.0));

    let _ = tauri::WebviewWindowBuilder::new(
        app,
        "incoming-notify",
        tauri::WebviewUrl::App("index.html?mode=notify".into()),
    )
    .title("LanGuard Incoming Transfer")
    .inner_size(popup_w, popup_h)
    .position(pos_x, pos_y)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focused(false)
    .build();
}

pub async fn close_incoming_popup_if_empty(state: &AppState, app: &AppHandle) {
    let empty = state.inner.read().await.pending_incoming.is_empty();
    if empty {
        if let Some(win) = app.get_webview_window("incoming-notify") {
            let _ = win.close();
        }
    }
}

pub fn spawn_file_drop_server(state: AppState, app: AppHandle) {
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
            let app_h = app.clone();
            tokio::spawn(async move {
                let _ = handle_incoming_drop(st, app_h, stream, addr.ip().to_string()).await;
            });
        }
    });
}

async fn handle_incoming_drop(
    state: AppState,
    app: AppHandle,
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

    // Handle Text / Link Clipboard Drop (small, instant, no disk write needed)
    if header.kind == "text" {
        if header.require_ack {
            let ack_json = serde_json::to_string(&DropAck { accepted: true })?;
            let _ = write_half
                .write_all(format!("{}\n", ack_json).as_bytes())
                .await;
            let _ = write_half.flush().await;
        }
        let max_len = header.size.min(256 * 1024) as usize;
        let mut text_buf = vec![0u8; max_len];
        let mut read_total = 0usize;
        while read_total < max_len {
            let rn = reader.read(&mut text_buf[read_total..]).await?;
            if rn == 0 {
                break;
            }
            read_total += rn;
        }
        let text = String::from_utf8_lossy(&text_buf[..read_total]).to_string();
        let preview: String = text.chars().take(60).collect();
        let item = FileTransferProgress {
            transfer_id: header.transfer_id,
            batch_id: None,
            batch_total: None,
            filename: if preview.is_empty() {
                "Text Clip".to_string()
            } else {
                preview
            },
            is_folder: false,
            is_text: true,
            text_content: Some(text),
            files_transferred: 1,
            total_files: 1,
            peer_name: header.sender_name,
            peer_ip,
            direction: "receive".to_string(),
            bytes_transferred: read_total as u64,
            total_bytes: read_total as u64,
            speed_bps: 0,
            eta_secs: Some(0),
            status: "completed".to_string(),
            saved_path: None,
        };
        upsert_transfer(&state, &app, item).await;
        return Ok(());
    }

    let safe_root = sanitize_leaf_name(&header.filename, "received_drop");
    let is_folder = header.kind == "folder";
    let settings = state.inner.read().await.settings.clone();
    let base_drops_dir = state.effective_drops_dir().await;

    // Receive Policy + Batch auto-accept evaluation
    let now = Utc::now().timestamp();
    let batch_already_accepted = if let Some(ref bid) = header.batch_id {
        let mut bmap = state.accepted_batches.lock().await;
        bmap.retain(|_, exp| *exp > now);
        bmap.contains_key(bid)
    } else {
        false
    };

    let auto_accepted = batch_already_accepted
        || match settings.receive_policy.as_str() {
            "auto_all" => true,
            _ => {
                let mut map = state.auto_accept_ips.lock().await;
                map.retain(|_, exp| *exp > now);
                map.contains_key(&peer_ip)
            }
        };

    let accepted = if auto_accepted {
        true
    } else {
        let (tx, rx) = oneshot::channel::<bool>();
        let pending = PendingIncomingTransfer {
            transfer_id: header.transfer_id.clone(),
            batch_id: header.batch_id.clone(),
            batch_total: header.batch_total,
            filename: safe_root.clone(),
            is_folder,
            total_bytes: header.size,
            file_count: header.file_count.max(1),
            sender_name: header.sender_name.clone(),
            sender_ip: peer_ip.clone(),
        };
        {
            state
                .pending_approvals
                .lock()
                .await
                .insert(header.transfer_id.clone(), tx);
            state.inner.write().await.pending_incoming.push(pending.clone());
        }
        let _ = app.emit("incoming-transfer-request", pending);
        show_incoming_popup_if_unfocused(&app);

        let decision = tokio::time::timeout(Duration::from_secs(60), rx)
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(false);

        {
            state
                .pending_approvals
                .lock()
                .await
                .remove(&header.transfer_id);
            state
                .inner
                .write()
                .await
                .pending_incoming
                .retain(|p| p.transfer_id != header.transfer_id);
        }
        close_incoming_popup_if_empty(&state, &app).await;
        let _ = app.emit("incoming-transfer-updated", ());
        if decision {
            if let Some(ref bid) = header.batch_id {
                state
                    .accepted_batches
                    .lock()
                    .await
                    .insert(bid.clone(), Utc::now().timestamp() + 900);
            }
        }
        decision
    };

    if header.require_ack {
        let ack_json = serde_json::to_string(&DropAck { accepted })?;
        let _ = write_half
            .write_all(format!("{}\n", ack_json).as_bytes())
            .await;
        let _ = write_half.flush().await;
    }

    if !accepted {
        let rejected = FileTransferProgress {
            transfer_id: header.transfer_id.clone(),
            batch_id: header.batch_id.clone(),
            batch_total: header.batch_total,
            filename: safe_root,
            is_folder,
            is_text: false,
            text_content: None,
            files_transferred: 0,
            total_files: header.file_count.max(1),
            peer_name: header.sender_name,
            peer_ip,
            direction: "receive".to_string(),
            bytes_transferred: 0,
            total_bytes: header.size,
            speed_bps: 0,
            eta_secs: None,
            status: "rejected".to_string(),
            saved_path: None,
        };
        upsert_transfer(&state, &app, rejected).await;
        return Ok(());
    }

    let cancel_flag = Arc::new(AtomicBool::new(false));
    state
        .cancel_flags
        .lock()
        .await
        .insert(header.transfer_id.clone(), cancel_flag.clone());

    let dest_root = if !is_folder {
        let target_dir = if settings.auto_sort_subfolders {
            let sub = base_drops_dir.join(sort_category_for_filename(&safe_root));
            let _ = std::fs::create_dir_all(&sub);
            sub
        } else {
            base_drops_dir.clone()
        };
        resolve_dest_path(&target_dir, &safe_root, &settings.duplicate_policy)
    } else {
        base_drops_dir.join(&safe_root)
    };

    let mut progress = FileTransferProgress {
        transfer_id: header.transfer_id.clone(),
        batch_id: header.batch_id.clone(),
        batch_total: header.batch_total,
        filename: safe_root.clone(),
        is_folder,
        is_text: false,
        text_content: None,
        files_transferred: 0,
        total_files: header.file_count.max(1),
        peer_name: header.sender_name.clone(),
        peer_ip: peer_ip.clone(),
        direction: "receive".to_string(),
        bytes_transferred: 0,
        total_bytes: header.size,
        speed_bps: 0,
        eta_secs: None,
        status: "transferring".to_string(),
        saved_path: Some(dest_root.to_string_lossy().to_string()),
    };
    upsert_transfer(&state, &app, progress.clone()).await;

    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut received_total: u64 = 0;
    let started_at = Instant::now();
    let mut last_ui = Instant::now();
    let mut was_cancelled = false;

    if !is_folder {
        let mut file = File::create(&dest_root).await?;
        while received_total < header.size {
            if cancel_flag.load(Ordering::Relaxed) {
                was_cancelled = true;
                break;
            }
            let to_read = ((header.size - received_total) as usize).min(buf.len());
            let read_n = reader.read(&mut buf[..to_read]).await?;
            if read_n == 0 {
                break;
            }
            file.write_all(&buf[..read_n]).await?;
            received_total += read_n as u64;
            progress.bytes_transferred = received_total;
            if last_ui.elapsed() >= Duration::from_millis(200) || received_total >= header.size {
                let (bps, eta) = compute_speed_eta(started_at, received_total, header.size);
                progress.speed_bps = bps;
                progress.eta_secs = eta;
                upsert_transfer(&state, &app, progress.clone()).await;
                last_ui = Instant::now();
            }
        }
        file.flush().await?;
        if !was_cancelled {
            progress.files_transferred = 1;
        }
    } else {
        tokio::fs::create_dir_all(&dest_root).await?;
        'outer: for idx in 0..header.file_count {
            if cancel_flag.load(Ordering::Relaxed) {
                was_cancelled = true;
                break;
            }
            let mut entry_line = String::new();
            let en = reader.read_line(&mut entry_line).await?;
            if en == 0 {
                break;
            }
            let entry: FolderEntryHeader = serde_json::from_str(entry_line.trim())?;
            let safe_rel = sanitize_rel_path(&entry.rel_path);
            let target = dest_root.join(safe_rel);
            if let Some(parent) = target.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let mut file = File::create(&target).await?;
            let mut file_rem = entry.size;
            while file_rem > 0 {
                if cancel_flag.load(Ordering::Relaxed) {
                    was_cancelled = true;
                    break 'outer;
                }
                let to_read = (file_rem as usize).min(buf.len());
                let read_n = reader.read(&mut buf[..to_read]).await?;
                if read_n == 0 {
                    break 'outer;
                }
                file.write_all(&buf[..read_n]).await?;
                file_rem -= read_n as u64;
                received_total += read_n as u64;
                progress.bytes_transferred = received_total;
                if last_ui.elapsed() >= Duration::from_millis(200) {
                    let (bps, eta) = compute_speed_eta(started_at, received_total, header.size);
                    progress.speed_bps = bps;
                    progress.eta_secs = eta;
                    upsert_transfer(&state, &app, progress.clone()).await;
                    last_ui = Instant::now();
                }
            }
            file.flush().await?;
            progress.files_transferred = idx + 1;
            if (idx + 1) % 5 == 0 || idx + 1 == header.file_count {
                let (bps, eta) = compute_speed_eta(started_at, received_total, header.size);
                progress.speed_bps = bps;
                progress.eta_secs = eta;
                upsert_transfer(&state, &app, progress.clone()).await;
            }
        }
    }

    state.cancel_flags.lock().await.remove(&header.transfer_id);

    progress.speed_bps = 0;
    progress.eta_secs = Some(0);
    progress.status = if was_cancelled {
        "cancelled".to_string()
    } else if received_total >= header.size {
        "completed".to_string()
    } else {
        "incomplete".to_string()
    };
    upsert_transfer(&state, &app, progress).await;
    Ok(())
}

/// Send a short text / URL clipboard snippet directly over LAN TCP to a peer.
pub async fn send_text_to_peer(
    state: AppState,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    text: String,
) -> Result<FileTransferProgress> {
    let clean = text.trim().to_string();
    if clean.is_empty() {
        anyhow::bail!("Text message cannot be empty.");
    }
    let bytes = clean.as_bytes();
    let total_bytes = bytes.len() as u64;
    let sender_name = state.inner.read().await.username.clone();
    let transfer_id = Uuid::new_v4().to_string();
    let preview: String = clean.chars().take(60).collect();

    let mut stream = TcpStream::connect(format!("{}:{}", peer_ip.trim(), FILE_DROP_PORT)).await?;
    let _ = stream.set_nodelay(true);

    let header = DropHeader {
        transfer_id: transfer_id.clone(),
        batch_id: None,
        batch_total: None,
        kind: "text".to_string(),
        filename: preview.clone(),
        size: total_bytes,
        file_count: 1,
        sender_name,
        require_ack: false,
    };
    let header_json = serde_json::to_string(&header)?;
    stream
        .write_all(format!("{}\n", header_json).as_bytes())
        .await?;
    stream.write_all(bytes).await?;
    stream.flush().await?;

    let item = FileTransferProgress {
        transfer_id,
        batch_id: None,
        batch_total: None,
        filename: preview,
        is_folder: false,
        is_text: true,
        text_content: Some(clean),
        files_transferred: 1,
        total_files: 1,
        peer_name,
        peer_ip,
        direction: "send".to_string(),
        bytes_transferred: total_bytes,
        total_bytes,
        speed_bps: 0,
        eta_secs: Some(0),
        status: "completed".to_string(),
        saved_path: None,
    };
    upsert_transfer(&state, &app, item.clone()).await;
    Ok(item)
}

/// Send multiple files or folders as a single grouped batch over LAN TCP.
pub async fn send_paths_to_peer(
    state: AppState,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    paths: Vec<String>,
) -> Result<Vec<FileTransferProgress>> {
    let clean_paths: Vec<String> = paths
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if clean_paths.is_empty() {
        anyhow::bail!("No files or folders selected.");
    }
    let is_batch = clean_paths.len() > 1;
    let batch_id = if is_batch {
        Some(Uuid::new_v4().to_string())
    } else {
        None
    };
    let batch_total = if is_batch {
        Some(clean_paths.len() as u64)
    } else {
        None
    };

    let mut results = Vec::new();
    for p in clean_paths {
        let res = send_path_with_batch(
            state.clone(),
            app.clone(),
            peer_ip.clone(),
            peer_name.clone(),
            p,
            batch_id.clone(),
            batch_total,
        )
        .await?;
        let rejected = res.status == "rejected" || res.status == "cancelled";
        results.push(res);
        if rejected {
            break;
        }
    }
    Ok(results)
}

/// Send either a single file OR an entire folder (recursively, without zipping!).
pub async fn send_path_to_peer(
    state: AppState,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    target_path: String,
) -> Result<FileTransferProgress> {
    send_path_with_batch(state, app, peer_ip, peer_name, target_path, None, None).await
}

async fn send_path_with_batch(
    state: AppState,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    target_path: String,
    batch_id: Option<String>,
    batch_total: Option<u64>,
) -> Result<FileTransferProgress> {
    let path = PathBuf::from(target_path.trim());
    let meta = tokio::fs::metadata(&path).await?;
    let is_folder = meta.is_dir();

    let root_name = path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "drop".to_string());

    let sender_name = state.inner.read().await.username.clone();
    let transfer_id = Uuid::new_v4().to_string();

    let (files_list, total_bytes): (Vec<(PathBuf, String, u64)>, u64) = if is_folder {
        let p_clone = path.clone();
        let collected = tokio::task::spawn_blocking(move || {
            let mut list = Vec::new();
            collect_folder_files(&p_clone, &p_clone, &mut list)?;
            Ok::<_, anyhow::Error>(list)
        })
        .await??;
        let sum: u64 = collected.iter().map(|(_, _, sz)| *sz).sum();
        (collected, sum)
    } else {
        (vec![(path.clone(), root_name.clone(), meta.len())], meta.len())
    };

    let total_files = files_list.len() as u64;
    if is_folder && total_files == 0 {
        anyhow::bail!("Selected folder is empty.");
    }

    let cancel_flag = Arc::new(AtomicBool::new(false));
    state
        .cancel_flags
        .lock()
        .await
        .insert(transfer_id.clone(), cancel_flag.clone());

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        batch_id: batch_id.clone(),
        batch_total,
        filename: root_name.clone(),
        is_folder,
        is_text: false,
        text_content: None,
        files_transferred: 0,
        total_files,
        peer_name: peer_name.clone(),
        peer_ip: peer_ip.clone(),
        direction: "send".to_string(),
        bytes_transferred: 0,
        total_bytes,
        speed_bps: 0,
        eta_secs: None,
        status: "connecting".to_string(),
        saved_path: None,
    };
    upsert_transfer(&state, &app, progress.clone()).await;

    let stream = TcpStream::connect(format!("{}:{}", peer_ip.trim(), FILE_DROP_PORT)).await?;
    let _ = stream.set_nodelay(true);
    let (read_half, mut write_half) = stream.into_split();

    let header = DropHeader {
        transfer_id: transfer_id.clone(),
        batch_id,
        batch_total,
        kind: if is_folder {
            "folder".to_string()
        } else {
            "file".to_string()
        },
        filename: root_name,
        size: total_bytes,
        file_count: total_files,
        sender_name,
        require_ack: true,
    };
    let header_json = serde_json::to_string(&header)?;
    write_half
        .write_all(format!("{}\n", header_json).as_bytes())
        .await?;
    write_half.flush().await?;

    progress.status = "waiting_approval".to_string();
    upsert_transfer(&state, &app, progress.clone()).await;

    let mut ack_reader = BufReader::new(read_half);
    let mut ack_line = String::new();
    let ack_ok = match tokio::time::timeout(
        Duration::from_secs(65),
        ack_reader.read_line(&mut ack_line),
    )
    .await
    {
        Ok(Ok(n)) if n > 0 => serde_json::from_str::<DropAck>(ack_line.trim())
            .map(|a| a.accepted)
            .unwrap_or(false),
        _ => false,
    };

    if !ack_ok {
        state.cancel_flags.lock().await.remove(&transfer_id);
        progress.status = "rejected".to_string();
        upsert_transfer(&state, &app, progress.clone()).await;
        anyhow::bail!("Transfer rejected or timed out on {}", peer_name);
    }

    progress.status = "transferring".to_string();
    upsert_transfer(&state, &app, progress.clone()).await;

    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut sent_total: u64 = 0;
    let started_at = Instant::now();
    let mut last_ui = Instant::now();
    let mut was_cancelled = false;

    if !is_folder {
        let mut file = File::open(&path).await?;
        loop {
            if cancel_flag.load(Ordering::Relaxed) {
                was_cancelled = true;
                break;
            }
            let n = file.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            write_half.write_all(&buf[..n]).await?;
            sent_total += n as u64;
            progress.bytes_transferred = sent_total;
            if last_ui.elapsed() >= Duration::from_millis(200) || sent_total >= total_bytes {
                let (bps, eta) = compute_speed_eta(started_at, sent_total, total_bytes);
                progress.speed_bps = bps;
                progress.eta_secs = eta;
                upsert_transfer(&state, &app, progress.clone()).await;
                last_ui = Instant::now();
            }
        }
        if !was_cancelled {
            progress.files_transferred = 1;
        }
    } else {
        'outer: for (idx, (abs_path, rel_path, fsize)) in files_list.iter().enumerate() {
            if cancel_flag.load(Ordering::Relaxed) {
                was_cancelled = true;
                break;
            }
            let entry_hdr = FolderEntryHeader {
                rel_path: rel_path.clone(),
                size: *fsize,
            };
            let entry_json = serde_json::to_string(&entry_hdr)?;
            write_half
                .write_all(format!("{}\n", entry_json).as_bytes())
                .await?;

            let mut file = File::open(abs_path).await?;
            loop {
                if cancel_flag.load(Ordering::Relaxed) {
                    was_cancelled = true;
                    break 'outer;
                }
                let n = file.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                write_half.write_all(&buf[..n]).await?;
                sent_total += n as u64;
                progress.bytes_transferred = sent_total;
                if last_ui.elapsed() >= Duration::from_millis(200) {
                    let (bps, eta) = compute_speed_eta(started_at, sent_total, total_bytes);
                    progress.speed_bps = bps;
                    progress.eta_secs = eta;
                    upsert_transfer(&state, &app, progress.clone()).await;
                    last_ui = Instant::now();
                }
            }
            progress.files_transferred = (idx + 1) as u64;
            if (idx + 1) % 5 == 0 || (idx + 1) as u64 == total_files {
                let (bps, eta) = compute_speed_eta(started_at, sent_total, total_bytes);
                progress.speed_bps = bps;
                progress.eta_secs = eta;
                upsert_transfer(&state, &app, progress.clone()).await;
            }
        }
    }

    state.cancel_flags.lock().await.remove(&transfer_id);

    let _ = write_half.flush().await;
    progress.speed_bps = 0;
    progress.eta_secs = Some(0);
    progress.status = if was_cancelled {
        "cancelled".to_string()
    } else {
        "completed".to_string()
    };
    upsert_transfer(&state, &app, progress.clone()).await;
    Ok(progress)
}

async fn upsert_transfer(state: &AppState, app: &AppHandle, item: FileTransferProgress) {
    {
        let mut s = state.inner.write().await;
        if let Some(existing) = s
            .transfers
            .iter_mut()
            .find(|t| t.transfer_id == item.transfer_id)
        {
            *existing = item.clone();
        } else {
            s.transfers.insert(0, item.clone());
            if s.transfers.len() > 200 {
                s.transfers.truncate(200);
            }
        }
    }
    let _ = app.emit("file-transfer-progress", item);
}
