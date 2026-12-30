use super::compress::{
    compress_bytes_zlib, new_zlib_encoder, should_compress_filename,
    MAX_FOLDER_ENTRY_COMPRESS_BYTES,
};
use super::controls::{
    finalize_completed, finalize_stopped, upsert_transfer, wait_if_paused, wait_until_cancelled,
};
use super::helpers::compute_speed_eta;
use super::protocol::{FolderEntryHeader, CHUNK_SIZE};
use super::throttle::BandwidthThrottle;
use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::Result;
use std::collections::HashSet;
use std::io::{SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWrite, AsyncWriteExt};

pub(super) struct StreamControls {
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) pause: Arc<AtomicBool>,
}

pub(super) struct StreamOptions {
    pub(super) use_deflate: bool,
    pub(super) skip_files: Vec<String>,
    pub(super) max_transfer_mbps: Option<u32>,
}

enum StreamOutcome {
    Completed(u64),
    Stopped(String),
}

async fn write_with_cancel<W: AsyncWrite + Unpin + Send>(
    write_half: &mut W,
    data: &[u8],
    cancel: &AtomicBool,
    failed_suffix: &str,
) -> Result<(), String> {
    let write_res = tokio::select! {
        _ = wait_until_cancelled(cancel) => return Err("cancelled".to_string()),
        r = write_half.write_all(data) => r,
    };
    match write_res {
        Ok(()) => Ok(()),
        Err(_) if cancel.load(Ordering::Relaxed) => Err("cancelled".to_string()),
        Err(e) => Err(format!("failed: {}{}", e, failed_suffix)),
    }
}

async fn finish_stream(
    state: &AppState,
    transfer_id: &str,
    filename: &str,
    is_folder: bool,
    total_bytes: u64,
    progress: FileTransferProgress,
    res: Result<StreamOutcome>,
) -> Result<()> {
    match res {
        Ok(StreamOutcome::Completed(files_done)) => {
            let msg = if is_folder {
                format!("Sent folder {}", filename)
            } else {
                format!("Sent {}", filename)
            };
            finalize_completed(state, transfer_id, progress, total_bytes, files_done, msg).await;
            Ok(())
        }
        Ok(StreamOutcome::Stopped(status)) => {
            finalize_stopped(state, transfer_id, progress, status, true).await;
            Ok(())
        }
        Err(e) => {
            finalize_stopped(state, transfer_id, progress, format!("failed: {}", e), true).await;
            Err(e)
        }
    }
}

async fn emit_if_due(
    state: &AppState,
    progress: &mut FileTransferProgress,
    last_emit: &mut Instant,
    started: Instant,
    paused_total: Duration,
    session_sent: u64,
    sent: u64,
    total_bytes: u64,
    files_done: Option<u64>,
    force: bool,
) {
    if !force && last_emit.elapsed() < Duration::from_millis(120) {
        return;
    }
    let (bps, eta) = compute_speed_eta(started, paused_total, session_sent, sent, total_bytes);
    progress.bytes_transferred = sent;
    if let Some(fd) = files_done {
        progress.files_transferred = fd;
    }
    progress.speed_bps = bps;
    progress.eta_secs = eta;
    upsert_transfer(state, progress.clone()).await;
    *last_emit = Instant::now();
}

pub(super) async fn stream_single_file<W: AsyncWrite + Unpin + Send>(
    state: &AppState,
    write_half: &mut W,
    mut progress: FileTransferProgress,
    path: PathBuf,
    resume_offset: u64,
    controls: &StreamControls,
    opts: &StreamOptions,
) -> Result<()> {
    let tid = progress.transfer_id.clone();
    let filename = progress.filename.clone();
    let total = progress.total_bytes;
    let res = stream_single_file_inner(
        state, write_half, &mut progress, &tid, total, path, resume_offset, controls, opts,
    )
    .await;
    finish_stream(state, &tid, &filename, false, total, progress, res).await
}

#[allow(clippy::too_many_arguments)]
async fn stream_single_file_inner<W: AsyncWrite + Unpin + Send>(
    state: &AppState,
    write_half: &mut W,
    progress: &mut FileTransferProgress,
    tid: &str,
    total: u64,
    path: PathBuf,
    resume_offset: u64,
    controls: &StreamControls,
    opts: &StreamOptions,
) -> Result<StreamOutcome> {
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut paused_total = Duration::ZERO;
    let mut throttle = BandwidthThrottle::from_mbps(opts.max_transfer_mbps);
    let mut buf = vec![0u8; CHUNK_SIZE];

    let mut f = File::open(&path).await?;
    if resume_offset > 0 {
        f.seek(SeekFrom::Start(resume_offset)).await?;
    }
    let mut sent = resume_offset;
    let mut session_sent: u64 = 0;
    let mut encoder = opts.use_deflate.then(new_zlib_encoder);

    progress.bytes_transferred = sent;
    upsert_transfer(state, progress.clone()).await;

    loop {
        if wait_if_paused(state, tid, &controls.pause, &controls.cancel, &mut paused_total).await {
            return Ok(StreamOutcome::Stopped("cancelled".to_string()));
        }
        let n = f.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        let suffix = " (click Retry to resume)";
        if let Some(ref mut enc) = encoder {
            enc.write_all(&buf[..n])?;
            let comp = std::mem::take(enc.get_mut());
            if !comp.is_empty() {
                if let Err(st) = write_with_cancel(write_half, &comp, &controls.cancel, suffix).await {
                    return Ok(StreamOutcome::Stopped(st));
                }
                throttle.consume(comp.len()).await;
            }
        } else {
            if let Err(st) = write_with_cancel(write_half, &buf[..n], &controls.cancel, suffix).await {
                return Ok(StreamOutcome::Stopped(st));
            }
            throttle.consume(n).await;
        }
        sent += n as u64;
        session_sent += n as u64;
        emit_if_due(
            state, progress, &mut last_emit, started, paused_total, session_sent, sent, total,
            None, sent >= total,
        )
        .await;
    }

    if let Some(enc) = encoder {
        let trailer = enc.finish()?;
        if !trailer.is_empty() {
            if let Err(st) = write_with_cancel(write_half, &trailer, &controls.cancel, "").await {
                return Ok(StreamOutcome::Stopped(st));
            }
            throttle.consume(trailer.len()).await;
        }
    }
    let _ = write_half.flush().await;
    if opts.use_deflate {
        let _ = write_half.shutdown().await;
    }
    Ok(StreamOutcome::Completed(1))
}

pub(super) async fn stream_folder<W: AsyncWrite + Unpin + Send>(
    state: &AppState,
    write_half: &mut W,
    mut progress: FileTransferProgress,
    folder_entries: Vec<(PathBuf, String, u64)>,
    controls: &StreamControls,
    opts: &StreamOptions,
) -> Result<()> {
    let tid = progress.transfer_id.clone();
    let filename = progress.filename.clone();
    let total = progress.total_bytes;
    let res = stream_folder_inner(
        state, write_half, &mut progress, &tid, total, folder_entries, controls, opts,
    )
    .await;
    finish_stream(state, &tid, &filename, true, total, progress, res).await
}

#[allow(clippy::too_many_arguments)]
async fn stream_folder_inner<W: AsyncWrite + Unpin + Send>(
    state: &AppState,
    write_half: &mut W,
    progress: &mut FileTransferProgress,
    tid: &str,
    total: u64,
    folder_entries: Vec<(PathBuf, String, u64)>,
    controls: &StreamControls,
    opts: &StreamOptions,
) -> Result<StreamOutcome> {
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut paused_total = Duration::ZERO;
    let mut throttle = BandwidthThrottle::from_mbps(opts.max_transfer_mbps);
    let mut buf = vec![0u8; CHUNK_SIZE];
    let skip_set: HashSet<&str> = opts.skip_files.iter().map(|s| s.as_str()).collect();
    let mut sent_total: u64 = 0;
    let mut session_sent: u64 = 0;
    let mut files_done: u64 = 0;

    for (fpath, rel, sz) in folder_entries {
        if skip_set.contains(rel.as_str()) {
            sent_total += sz;
            files_done += 1;
            continue;
        }
        if wait_if_paused(state, tid, &controls.pause, &controls.cancel, &mut paused_total).await {
            return Ok(StreamOutcome::Stopped("cancelled".to_string()));
        }

        let compressed_opt = if opts.use_deflate
            && sz > 0
            && sz <= MAX_FOLDER_ENTRY_COMPRESS_BYTES
            && should_compress_filename(&rel)
        {
            let raw = tokio::fs::read(&fpath).await?;
            tokio::task::spawn_blocking(move || compress_bytes_zlib(&raw))
                .await
                .ok()
                .and_then(|r| r.ok())
                .filter(|c| (c.len() as u64) < sz)
        } else {
            None
        };

        let eh = FolderEntryHeader {
            rel_path: rel,
            size: sz,
            compressed_size: compressed_opt.as_ref().map(|c| c.len() as u64),
        };
        let eline = format!("{}\n", serde_json::to_string(&eh)?);
        write_half.write_all(eline.as_bytes()).await?;

        if let Some(comp) = compressed_opt {
            if let Err(st) = write_with_cancel(write_half, &comp, &controls.cancel, "").await {
                return Ok(StreamOutcome::Stopped(st));
            }
            throttle.consume(comp.len()).await;
            sent_total += sz;
            session_sent += sz;
        } else {
            let mut f = File::open(&fpath).await?;
            loop {
                if wait_if_paused(state, tid, &controls.pause, &controls.cancel, &mut paused_total)
                    .await
                {
                    return Ok(StreamOutcome::Stopped("cancelled".to_string()));
                }
                let n = f.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                if let Err(st) = write_with_cancel(write_half, &buf[..n], &controls.cancel, "").await {
                    return Ok(StreamOutcome::Stopped(st));
                }
                throttle.consume(n).await;
                sent_total += n as u64;
                session_sent += n as u64;
                emit_if_due(
                    state, progress, &mut last_emit, started, paused_total, session_sent,
                    sent_total, total, Some(files_done), false,
                )
                .await;
            }
        }
        files_done += 1;
        emit_if_due(
            state, progress, &mut last_emit, started, paused_total, session_sent, sent_total,
            total, Some(files_done), false,
        )
        .await;
    }

    let _ = write_half.flush().await;
    Ok(StreamOutcome::Completed(files_done))
}
