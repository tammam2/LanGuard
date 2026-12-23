use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use tauri::{AppHandle, Emitter};
use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use uuid::Uuid;

pub const FILE_DROP_PORT: u16 = 45457;
const CHUNK_SIZE: usize = 256 * 1024; // 256 KB chunks for high-speed game folder transfers

#[derive(Debug, Serialize, Deserialize)]
struct DropHeader {
    transfer_id: String,
    #[serde(default = "default_kind")]
    kind: String, // "file" | "folder"
    filename: String,
    size: u64,
    #[serde(default = "default_one")]
    file_count: u64,
    sender_name: String,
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
    let base = dirs::download_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("LanGuard Drops");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Sanitize relative path from remote peer to prevent directory traversal.
fn sanitize_rel_path(rel: &str) -> PathBuf {
    let normalized = rel.replace('\\', "/");
    let mut clean = PathBuf::new();
    for comp in Path::new(&normalized).components() {
        if let Component::Normal(part) = comp {
            clean.push(part);
        }
    }
    if clean.as_os_str().is_empty() {
        clean.push("file.bin");
    }
    clean
}

/// Recursively collect all files inside a directory with relative paths and sizes.
fn collect_folder_files(root: &Path, current: &Path, out: &mut Vec<(PathBuf, String, u64)>) -> Result<()> {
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
    let mut reader = BufReader::new(stream);
    let mut header_line = String::new();
    let n = reader.read_line(&mut header_line).await?;
    if n == 0 {
        return Ok(());
    }
    let header: DropHeader = serde_json::from_str(header_line.trim())?;

    let safe_root = Path::new(&header.filename)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "received_drop".to_string());

    let is_folder = header.kind == "folder";
    let dest_root = drops_directory().join(&safe_root);

    let mut progress = FileTransferProgress {
        transfer_id: header.transfer_id.clone(),
        filename: safe_root.clone(),
        is_folder,
        files_transferred: 0,
        total_files: header.file_count.max(1),
        peer_name: header.sender_name.clone(),
        peer_ip: peer_ip.clone(),
        direction: "receive".to_string(),
        bytes_transferred: 0,
        total_bytes: header.size,
        status: "transferring".to_string(),
        saved_path: Some(dest_root.to_string_lossy().to_string()),
    };
    upsert_transfer(&state, &app, progress.clone()).await;

    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut received_total: u64 = 0;

    if !is_folder {
        let mut file = File::create(&dest_root).await?;
        while received_total < header.size {
            let to_read = ((header.size - received_total) as usize).min(buf.len());
            let read_n = reader.read(&mut buf[..to_read]).await?;
            if read_n == 0 {
                break;
            }
            file.write_all(&buf[..read_n]).await?;
            received_total += read_n as u64;
            progress.bytes_transferred = received_total;
            if received_total % (2 * 1024 * 1024) < (CHUNK_SIZE as u64) || received_total >= header.size {
                upsert_transfer(&state, &app, progress.clone()).await;
            }
        }
        file.flush().await?;
        progress.files_transferred = 1;
    } else {
        tokio::fs::create_dir_all(&dest_root).await?;
        for idx in 0..header.file_count {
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
                let to_read = (file_rem as usize).min(buf.len());
                let read_n = reader.read(&mut buf[..to_read]).await?;
                if read_n == 0 {
                    break;
                }
                file.write_all(&buf[..read_n]).await?;
                file_rem -= read_n as u64;
                received_total += read_n as u64;
                progress.bytes_transferred = received_total;
                if received_total % (2 * 1024 * 1024) < (CHUNK_SIZE as u64) {
                    upsert_transfer(&state, &app, progress.clone()).await;
                }
            }
            file.flush().await?;
            progress.files_transferred = idx + 1;
            if (idx + 1) % 5 == 0 || idx + 1 == header.file_count {
                upsert_transfer(&state, &app, progress.clone()).await;
            }
        }
    }

    progress.status = if received_total >= header.size {
        "completed".to_string()
    } else {
        "incomplete".to_string()
    };
    upsert_transfer(&state, &app, progress).await;
    Ok(())
}

/// Send either a single file OR an entire folder (recursively, without zipping!)
/// directly over LAN TCP to a peer.
pub async fn send_path_to_peer(
    state: AppState,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    target_path: String,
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

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        filename: root_name.clone(),
        is_folder,
        files_transferred: 0,
        total_files,
        peer_name,
        peer_ip: peer_ip.clone(),
        direction: "send".to_string(),
        bytes_transferred: 0,
        total_bytes,
        status: "connecting".to_string(),
        saved_path: None,
    };
    upsert_transfer(&state, &app, progress.clone()).await;

    let mut stream = TcpStream::connect(format!("{}:{}", peer_ip, FILE_DROP_PORT)).await?;
    let _ = stream.set_nodelay(true);

    let header = DropHeader {
        transfer_id,
        kind: if is_folder {
            "folder".to_string()
        } else {
            "file".to_string()
        },
        filename: root_name,
        size: total_bytes,
        file_count: total_files,
        sender_name,
    };
    let header_json = serde_json::to_string(&header)?;
    stream
        .write_all(format!("{}\n", header_json).as_bytes())
        .await?;

    progress.status = "transferring".to_string();
    upsert_transfer(&state, &app, progress.clone()).await;

    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut sent_total: u64 = 0;

    if !is_folder {
        let mut file = File::open(&path).await?;
        loop {
            let n = file.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            stream.write_all(&buf[..n]).await?;
            sent_total += n as u64;
            progress.bytes_transferred = sent_total;
            if sent_total % (2 * 1024 * 1024) < (CHUNK_SIZE as u64) || sent_total >= total_bytes {
                upsert_transfer(&state, &app, progress.clone()).await;
            }
        }
        progress.files_transferred = 1;
    } else {
        for (idx, (abs_path, rel_path, fsize)) in files_list.iter().enumerate() {
            let entry_hdr = FolderEntryHeader {
                rel_path: rel_path.clone(),
                size: *fsize,
            };
            let entry_json = serde_json::to_string(&entry_hdr)?;
            stream
                .write_all(format!("{}\n", entry_json).as_bytes())
                .await?;

            let mut file = File::open(abs_path).await?;
            loop {
                let n = file.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                stream.write_all(&buf[..n]).await?;
                sent_total += n as u64;
                progress.bytes_transferred = sent_total;
                if sent_total % (2 * 1024 * 1024) < (CHUNK_SIZE as u64) {
                    upsert_transfer(&state, &app, progress.clone()).await;
                }
            }
            progress.files_transferred = (idx + 1) as u64;
            if (idx + 1) % 5 == 0 || (idx + 1) as u64 == total_files {
                upsert_transfer(&state, &app, progress.clone()).await;
            }
        }
    }

    stream.flush().await?;
    progress.status = "completed".to_string();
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
            if s.transfers.len() > 25 {
                s.transfers.truncate(25);
            }
        }
    }
    let _ = app.emit("file-transfer-progress", item);
}
