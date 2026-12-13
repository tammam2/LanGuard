use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};
use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use uuid::Uuid;

pub const FILE_DROP_PORT: u16 = 45457;

#[derive(Debug, Serialize, Deserialize)]
struct DropHeader {
    transfer_id: String,
    filename: String,
    size: u64,
    sender_name: String,
}

pub fn drops_directory() -> PathBuf {
    let base = dirs::download_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("LanGuard Drops");
    let _ = std::fs::create_dir_all(&dir);
    dir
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
                let _ = handle_incoming_file(st, app_h, stream, addr.ip().to_string()).await;
            });
        }
    });
}

async fn handle_incoming_file(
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

    // Sanitize filename to prevent path traversal
    let safe_name = Path::new(&header.filename)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "received_file.bin".to_string());

    let dest_path = drops_directory().join(&safe_name);
    let mut file = File::create(&dest_path).await?;

    let mut progress = FileTransferProgress {
        transfer_id: header.transfer_id.clone(),
        filename: safe_name.clone(),
        peer_name: header.sender_name.clone(),
        peer_ip: peer_ip.clone(),
        direction: "receive".to_string(),
        bytes_transferred: 0,
        total_bytes: header.size,
        status: "transferring".to_string(),
        saved_path: Some(dest_path.to_string_lossy().to_string()),
    };

    upsert_transfer(&state, &app, progress.clone()).await;

    let mut buf = vec![0u8; 64 * 1024];
    let mut received: u64 = 0;
    while received < header.size {
        let to_read = ((header.size - received) as usize).min(buf.len());
        let read_n = reader.read(&mut buf[..to_read]).await?;
        if read_n == 0 {
            break;
        }
        file.write_all(&buf[..read_n]).await?;
        received += read_n as u64;
        progress.bytes_transferred = received;
        if received % (512 * 1024) < (64 * 1024) || received >= header.size {
            upsert_transfer(&state, &app, progress.clone()).await;
        }
    }
    file.flush().await?;

    progress.status = if received >= header.size {
        "completed".to_string()
    } else {
        "incomplete".to_string()
    };
    upsert_transfer(&state, &app, progress).await;
    Ok(())
}

pub async fn send_file_to_peer(
    state: AppState,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    file_path: String,
) -> Result<FileTransferProgress> {
    let path = PathBuf::from(&file_path);
    let meta = tokio::fs::metadata(&path).await?;
    let total_bytes = meta.len();
    let filename = path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "file.bin".to_string());

    let sender_name = state.inner.read().await.username.clone();
    let transfer_id = Uuid::new_v4().to_string();

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        filename: filename.clone(),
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
    let header = DropHeader {
        transfer_id,
        filename,
        size: total_bytes,
        sender_name,
    };
    let header_json = serde_json::to_string(&header)?;
    stream
        .write_all(format!("{}\n", header_json).as_bytes())
        .await?;

    progress.status = "transferring".to_string();
    upsert_transfer(&state, &app, progress.clone()).await;

    let mut file = File::open(&path).await?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut sent: u64 = 0;

    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n]).await?;
        sent += n as u64;
        progress.bytes_transferred = sent;
        if sent % (512 * 1024) < (64 * 1024) || sent >= total_bytes {
            upsert_transfer(&state, &app, progress.clone()).await;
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
