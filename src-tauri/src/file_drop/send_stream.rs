use super::controls::{
    finalize_completed, finalize_stopped, upsert_transfer, wait_if_paused, wait_until_cancelled,
};
use super::helpers::compute_speed_eta;
use super::protocol::{FolderEntryHeader, CHUNK_SIZE};
use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::Result;
use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::tcp::OwnedWriteHalf;

pub(super) struct StreamControls {
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) pause: Arc<AtomicBool>,
}

pub(super) async fn stream_single_file(
    state: &AppState,
    write_half: &mut OwnedWriteHalf,
    mut progress: FileTransferProgress,
    path: PathBuf,
    resume_offset: u64,
    controls: &StreamControls,
) -> Result<()> {
    let transfer_id = progress.transfer_id.clone();
    let filename = progress.filename.clone();
    let total_bytes = progress.total_bytes;
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut buf = vec![0u8; CHUNK_SIZE];

    let mut f = File::open(&path).await?;
    if resume_offset > 0 {
        f.seek(SeekFrom::Start(resume_offset)).await?;
    }
    let mut sent = resume_offset;
    let mut session_sent: u64 = 0;
    progress.bytes_transferred = sent;
    upsert_transfer(state, progress.clone()).await;

    loop {
        if wait_if_paused(state, &transfer_id, &controls.pause, &controls.cancel).await {
            finalize_stopped(state, &transfer_id, progress, "cancelled".to_string(), true).await;
            return Ok(());
        }

        let n = f.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        let write_res = tokio::select! {
            _ = wait_until_cancelled(&controls.cancel) => {
                finalize_stopped(state, &transfer_id, progress, "cancelled".to_string(), true).await;
                return Ok(());
            }
            r = write_half.write_all(&buf[..n]) => r,
        };
        if let Err(e) = write_res {
            let status = if controls.cancel.load(Ordering::Relaxed) {
                "cancelled".to_string()
            } else {
                format!("failed: {} (click Retry to resume)", e)
            };
            finalize_stopped(state, &transfer_id, progress, status, true).await;
            return Ok(());
        }
        sent += n as u64;
        session_sent += n as u64;

        if last_emit.elapsed() >= Duration::from_millis(120) || sent >= total_bytes {
            let (bps, eta) = compute_speed_eta(started, session_sent, sent, total_bytes);
            progress.bytes_transferred = sent;
            progress.speed_bps = bps;
            progress.eta_secs = eta;
            upsert_transfer(state, progress.clone()).await;
            last_emit = Instant::now();
        }
    }

    let _ = write_half.flush().await;
    progress.sha256_verified = Some(true);
    finalize_completed(
        state,
        &transfer_id,
        progress,
        total_bytes,
        1,
        format!("Sent {}", filename),
    )
    .await;
    Ok(())
}

pub(super) async fn stream_folder(
    state: &AppState,
    write_half: &mut OwnedWriteHalf,
    mut progress: FileTransferProgress,
    folder_entries: Vec<(PathBuf, String, u64)>,
    controls: &StreamControls,
) -> Result<()> {
    let transfer_id = progress.transfer_id.clone();
    let filename = progress.filename.clone();
    let total_bytes = progress.total_bytes;
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut sent_total: u64 = 0;
    let mut files_done: u64 = 0;

    for (fpath, rel, sz) in folder_entries {
        let eh = FolderEntryHeader {
            rel_path: rel,
            size: sz,
        };
        let eline = format!("{}\n", serde_json::to_string(&eh)?);
        if let Err(e) = write_half.write_all(eline.as_bytes()).await {
            finalize_stopped(state, &transfer_id, progress, format!("failed: {}", e), true).await;
            return Err(e.into());
        }

        let mut f = File::open(&fpath).await?;
        loop {
            if wait_if_paused(state, &transfer_id, &controls.pause, &controls.cancel).await {
                finalize_stopped(state, &transfer_id, progress, "cancelled".to_string(), true)
                    .await;
                return Ok(());
            }
            let n = f.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            let write_res = tokio::select! {
                _ = wait_until_cancelled(&controls.cancel) => {
                    finalize_stopped(state, &transfer_id, progress, "cancelled".to_string(), true).await;
                    return Ok(());
                }
                r = write_half.write_all(&buf[..n]) => r,
            };
            if let Err(e) = write_res {
                let status = if controls.cancel.load(Ordering::Relaxed) {
                    "cancelled".to_string()
                } else {
                    format!("failed: {}", e)
                };
                finalize_stopped(state, &transfer_id, progress, status, true).await;
                return Ok(());
            }
            sent_total += n as u64;
            if last_emit.elapsed() >= Duration::from_millis(120) {
                let (bps, eta) = compute_speed_eta(started, sent_total, sent_total, total_bytes);
                progress.bytes_transferred = sent_total;
                progress.files_transferred = files_done;
                progress.speed_bps = bps;
                progress.eta_secs = eta;
                upsert_transfer(state, progress.clone()).await;
                last_emit = Instant::now();
            }
        }
        files_done += 1;
    }

    let _ = write_half.flush().await;
    finalize_completed(
        state,
        &transfer_id,
        progress,
        total_bytes,
        files_done,
        format!("Sent folder {}", filename),
    )
    .await;
    Ok(())
}
