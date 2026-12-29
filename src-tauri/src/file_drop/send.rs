use super::controls::{
    finalize_stopped, register_transfer_controls, upsert_transfer, wait_until_cancelled,
};
use super::helpers::{collect_folder_files, compute_file_sha256, text_preview};
use super::protocol::{DropAck, DropHeader, FILE_DROP_PORT};
use super::send_stream::{stream_folder, stream_single_file, StreamControls};
use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use uuid::Uuid;

pub async fn send_text_to_peer(
    state: AppState,
    peer_ip: String,
    peer_name: String,
    text: String,
) -> Result<()> {
    let sender_name = state.inner.read().await.username.clone();
    let transfer_id = Uuid::new_v4().to_string();
    let bytes = text.as_bytes().to_vec();

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        batch_id: None,
        batch_total: None,
        filename: text_preview(&text),
        is_folder: false,
        is_text: true,
        text_content: Some(text),
        files_transferred: 0,
        total_files: 1,
        peer_name,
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
        transfer_id,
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

#[allow(clippy::too_many_arguments)]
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

    let (cancel, pause) = register_transfer_controls(&state, &transfer_id).await;
    let controls = StreamControls { cancel, pause };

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
        peer_name,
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
        source_paths: vec![path_str],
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
            finalize_stopped(&state, &transfer_id, progress, format!("failed: {}", e), true).await;
            return Err(e.into());
        }
        Err(_) => {
            finalize_stopped(
                &state,
                &transfer_id,
                progress,
                "failed: connection timed out".to_string(),
                true,
            )
            .await;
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
        filename,
        size: total_bytes,
        file_count,
        sender_name,
        require_ack: true,
        sha256: file_sha256,
        is_retry,
    };
    let hline = format!("{}\n", serde_json::to_string(&header)?);
    if let Err(e) = write_half.write_all(hline.as_bytes()).await {
        finalize_stopped(&state, &transfer_id, progress, format!("failed: {}", e), true).await;
        return Err(e.into());
    }
    let _ = write_half.flush().await;

    let mut ack_line = String::new();
    let ack = tokio::select! {
        _ = wait_until_cancelled(&controls.cancel) => {
            finalize_stopped(&state, &transfer_id, progress, "cancelled".to_string(), true).await;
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
        finalize_stopped(&state, &transfer_id, progress, "rejected".to_string(), true).await;
        return Ok(());
    }

    progress.status = "sending".to_string();
    if !is_folder {
        let resume_offset = ack.resume_offset.min(total_bytes);
        stream_single_file(&state, &mut write_half, progress, path, resume_offset, &controls)
            .await
    } else {
        stream_folder(&state, &mut write_half, progress, folder_entries, &controls).await
    }
}
