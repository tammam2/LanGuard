use super::compress::should_compress_filename;
use super::controls::{
    finalize_stopped, register_transfer_controls, upsert_transfer, wait_until_cancelled,
};
use super::helpers::{collect_folder_files, compute_file_sha256};
use super::protocol::{
    read_bounded_line, DropAck, DropHeader, FolderManifestEntry, ACK_TIMEOUT,
    MAX_HEADER_LINE_BYTES,
};
use super::send_stream::{stream_folder, stream_single_file, StreamControls, StreamOptions};
use super::send_text::{connect_drop_peer, DropConnection};
use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use uuid::Uuid;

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
        return Err(anyhow!("No valid files or folders selected."));
    }

    let (batch_id, batch_total) = if valid.len() > 1 {
        (Some(Uuid::new_v4().to_string()), Some(valid.len() as u64))
    } else {
        (None, None)
    };

    let sem = Arc::new(tokio::sync::Semaphore::new(3));
    for path in valid {
        let st = state.clone();
        let ip = peer_ip.clone();
        let name = peer_name.clone();
        let bid = batch_id.clone();
        let permit_sem = sem.clone();
        tokio::spawn(async move {
            let _permit = permit_sem.acquire_owned().await;
            let _ = send_path_internal(st, ip, name, path, bid, batch_total, None, false).await;
        });
    }
    Ok(())
}

/// Retry a failed/interrupted/cancelled transfer from where it stopped using its original transfer_id.
pub async fn retry_transfer(state: AppState, transfer_id: String) -> Result<()> {
    let entry = state
        .inner
        .read()
        .await
        .transfers
        .iter()
        .find(|t| t.transfer_id == transfer_id)
        .cloned()
        .ok_or_else(|| anyhow!("Transfer not found"))?;
    let path = entry
        .source_paths
        .first()
        .cloned()
        .ok_or_else(|| anyhow!("No source file path saved for retry"))?;
    if !Path::new(&path).exists() {
        return Err(anyhow!("Original file no longer exists: {}", path));
    }

    let st = state.clone();
    tokio::spawn(async move {
        let _ = send_path_internal(
            st,
            entry.peer_ip,
            entry.peer_name,
            path,
            entry.batch_id,
            entry.batch_total,
            Some(transfer_id),
            true,
        )
        .await;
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
    let (sender_name, settings) = {
        let s = state.inner.read().await;
        (s.username.clone(), s.settings.clone())
    };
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
    let progress = FileTransferProgress {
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
            "connecting"
        } else {
            "waiting_approval"
        }
        .to_string(),
        saved_path: Some(path_str.clone()),
        paused: false,
        peer_paused: false,
        can_retry: false,
        source_paths: vec![path_str],
        sha256_verified: None,
    };
    upsert_transfer(&state, progress.clone()).await;

    let file_sha256 = if !is_folder {
        compute_file_sha256(path.clone()).await
    } else {
        None
    };

    let conn = match connect_drop_peer(&state, &peer_ip, &settings).await {
        Ok(c) => c,
        Err(e) => {
            finalize_stopped(&state, &transfer_id, progress, format!("failed: {}", e), true).await;
            return Err(e);
        }
    };

    let wants_deflate = (settings.compression_mode == "auto"
        && (is_folder || (!is_retry && should_compress_filename(&filename))))
    .then(|| "deflate".to_string());
    let mut header = DropHeader {
        transfer_id,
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
        folder_manifest: if is_folder {
            folder_entries
                .iter()
                .map(|(_, rel, sz)| FolderManifestEntry {
                    rel_path: rel.clone(),
                    size: *sz,
                })
                .collect()
        } else {
            Vec::new()
        },
        compression: wants_deflate,
    };

    match conn {
        DropConnection::Plain(stream) => {
            let (r, w) = stream.into_split();
            send_over_stream(
                &state,
                r,
                w,
                &mut header,
                is_folder,
                path,
                folder_entries,
                progress,
                &controls,
                settings.max_transfer_mbps,
            )
            .await
        }
        DropConnection::Tls(stream) => {
            let (r, w) = tokio::io::split(stream);
            send_over_stream(
                &state,
                r,
                w,
                &mut header,
                is_folder,
                path,
                folder_entries,
                progress,
                &controls,
                settings.max_transfer_mbps,
            )
            .await
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn send_over_stream<R, W>(
    state: &AppState,
    read_half: R,
    mut write_half: W,
    header: &mut DropHeader,
    is_folder: bool,
    path: PathBuf,
    folder_entries: Vec<(PathBuf, String, u64)>,
    mut progress: FileTransferProgress,
    controls: &StreamControls,
    max_transfer_mbps: Option<u32>,
) -> Result<()>
where
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    let transfer_id = progress.transfer_id.clone();
    let total_bytes = progress.total_bytes;
    let mut reader = BufReader::new(read_half);

    let mut hline = format!("{}\n", serde_json::to_string(header)?);
    if is_folder && hline.len() > MAX_HEADER_LINE_BYTES {
        header.folder_manifest.clear();
        hline = format!("{}\n", serde_json::to_string(header)?);
    }
    if let Err(e) = write_half.write_all(hline.as_bytes()).await {
        finalize_stopped(state, &transfer_id, progress, format!("failed: {}", e), true).await;
        return Err(e.into());
    }
    let _ = write_half.flush().await;

    let ack = tokio::select! {
        _ = wait_until_cancelled(&controls.cancel) => {
            finalize_stopped(state, &transfer_id, progress, "cancelled".to_string(), true).await;
            return Ok(());
        }
        res = read_bounded_line(&mut reader, MAX_HEADER_LINE_BYTES, ACK_TIMEOUT) => {
            match res {
                Ok(Some(line)) => serde_json::from_str::<DropAck>(line.trim()).unwrap_or(DropAck {
                    accepted: false,
                    resume_offset: 0,
                    skip_files: Vec::new(),
                    compression: None,
                }),
                _ => DropAck {
                    accepted: false,
                    resume_offset: 0,
                    skip_files: Vec::new(),
                    compression: None,
                },
            }
        }
    };

    if !ack.accepted {
        finalize_stopped(state, &transfer_id, progress, "rejected".to_string(), true).await;
        return Ok(());
    }

    let opts = StreamOptions {
        use_deflate: ack.compression.as_deref() == Some("deflate"),
        skip_files: ack.skip_files,
        max_transfer_mbps,
    };
    progress.status = "sending".to_string();
    if !is_folder {
        let resume_offset = ack.resume_offset.min(total_bytes);
        stream_single_file(state, &mut write_half, progress, path, resume_offset, controls, &opts)
            .await
    } else {
        stream_folder(state, &mut write_half, progress, folder_entries, controls, &opts).await
    }
}
