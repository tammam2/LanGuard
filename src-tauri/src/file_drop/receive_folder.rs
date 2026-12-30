use super::compress::{decompress_bytes_zlib, MAX_COMPRESSED_ENTRY_READ_BYTES};
use super::controls::{
    finalize_completed, finalize_stopped, register_transfer_controls, upsert_transfer,
    wait_if_paused, wait_until_cancelled,
};
use super::helpers::{compute_speed_eta, sanitize_rel_path};
use super::protocol::{
    read_bounded_line, DropHeader, FolderEntryHeader, CHUNK_SIZE, HEADER_READ_TIMEOUT,
    MAX_HEADER_LINE_BYTES,
};
use super::receive::{ReceiveOutcome, ReceiveTarget};
use super::throttle::BandwidthThrottle;
use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::{anyhow, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::fs::File;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};

pub(super) fn record_missing_ancestors(target_dir: &Path, stop_at: &Path, created: &mut Vec<PathBuf>) {
    let mut missing = Vec::new();
    let mut cur = target_dir;
    while cur != stop_at && !cur.exists() {
        missing.push(cur.to_path_buf());
        match cur.parent() {
            Some(p) => cur = p,
            None => break,
        }
    }
    for dir in missing.into_iter().rev() {
        if !created.iter().any(|p| p == &dir) {
            created.push(dir);
        }
    }
}

pub(super) fn cleanup_cancelled_folder(
    folder_dest: &Path,
    created_fresh_dir: bool,
    written_files: &[PathBuf],
    created_dirs: &[PathBuf],
) {
    if created_fresh_dir {
        let _ = std::fs::remove_dir_all(folder_dest);
        return;
    }
    for file_path in written_files {
        let _ = std::fs::remove_file(file_path);
    }
    for dir_path in created_dirs.iter().rev() {
        let _ = std::fs::remove_dir(dir_path);
    }
}

/// Receive a multi-file folder stream into `target.folder_dest`.
/// Guarantees control cleanup on error and never deletes a pre-existing directory on cancel.
pub(super) async fn receive_folder<R: AsyncRead + Unpin + Send>(
    state: AppState,
    mut reader: BufReader<R>,
    header: DropHeader,
    peer_ip: String,
    target: ReceiveTarget,
) -> Result<()> {
    let transfer_id = header.transfer_id.clone();
    let safe_name = target.safe_name.clone();
    let total_bytes = header.size;
    let folder_dest = target.folder_dest.clone();
    let created_fresh_dir = !folder_dest.exists();
    let (cancel_flag, pause_flag) = register_transfer_controls(&state, &transfer_id).await;

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        batch_id: header.batch_id.clone(),
        batch_total: header.batch_total,
        filename: safe_name.clone(),
        is_folder: true,
        is_text: false,
        text_content: None,
        files_transferred: 0,
        total_files: header.file_count,
        peer_name: header.sender_name.clone(),
        peer_ip,
        direction: "receiving".to_string(),
        bytes_transferred: 0,
        total_bytes,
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

    if let Err(e) = std::fs::create_dir_all(&folder_dest) {
        finalize_stopped(&state, &transfer_id, progress, format!("failed: {}", e), false).await;
        return Err(e.into());
    }
    upsert_transfer(&state, progress.clone()).await;

    let res = receive_folder_inner(
        &state,
        &mut reader,
        &header,
        &target,
        created_fresh_dir,
        &transfer_id,
        &cancel_flag,
        &pause_flag,
        &mut progress,
    )
    .await;

    match res {
        Ok(ReceiveOutcome::Completed) => {
            let files_done = progress.files_transferred;
            finalize_completed(
                &state,
                &transfer_id,
                progress,
                total_bytes,
                files_done,
                format!("Received folder {}", safe_name),
            )
            .await;
            Ok(())
        }
        Ok(ReceiveOutcome::Stopped(status)) => {
            finalize_stopped(&state, &transfer_id, progress, status, false).await;
            Ok(())
        }
        Err(e) => {
            finalize_stopped(&state, &transfer_id, progress, format!("failed: {}", e), false).await;
            Err(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn receive_folder_inner<R: AsyncRead + Unpin + Send>(
    state: &AppState,
    reader: &mut BufReader<R>,
    header: &DropHeader,
    target: &ReceiveTarget,
    created_fresh_dir: bool,
    transfer_id: &str,
    cancel_flag: &AtomicBool,
    pause_flag: &AtomicBool,
    progress: &mut FileTransferProgress,
) -> Result<ReceiveOutcome> {
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut paused_total = Duration::ZERO;
    let mut throttle = BandwidthThrottle::from_mbps(target.max_transfer_mbps);
    let mut buf = vec![0u8; CHUNK_SIZE];

    let skip_set: HashSet<&str> = target.skip_files.iter().map(|s| s.as_str()).collect();
    let skipped_bytes: u64 = header
        .folder_manifest
        .iter()
        .filter(|e| skip_set.contains(e.rel_path.as_str()))
        .map(|e| e.size)
        .sum();
    let skip_count = target.skip_files.len() as u64;

    let mut total_received: u64 = skipped_bytes;
    let mut session_bytes: u64 = 0;
    let mut files_done: u64 = skip_count;
    let mut written_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();

    if skip_count > 0 {
        progress.bytes_transferred = total_received;
        progress.files_transferred = files_done;
        upsert_transfer(state, progress.clone()).await;
    }

    for _ in skip_count..header.file_count {
        let entry_line_opt = tokio::select! {
            _ = wait_until_cancelled(cancel_flag) => {
                cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                return Ok(ReceiveOutcome::Stopped("cancelled".to_string()));
            }
            r = read_bounded_line(reader, MAX_HEADER_LINE_BYTES, HEADER_READ_TIMEOUT) => r?,
        };
        let Some(entry_line) = entry_line_opt else {
            let status = if cancel_flag.load(Ordering::Relaxed) {
                cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                "cancelled".to_string()
            } else {
                "interrupted".to_string()
            };
            return Ok(ReceiveOutcome::Stopped(status));
        };

        let entry: FolderEntryHeader = serde_json::from_str(entry_line.trim())?;
        let rel_clean = sanitize_rel_path(&entry.rel_path);
        let file_dest = target.folder_dest.join(&rel_clean);
        if let Some(parent) = file_dest.parent() {
            if !created_fresh_dir {
                record_missing_ancestors(parent, &target.folder_dest, &mut created_dirs);
            }
            let _ = std::fs::create_dir_all(parent);
        }

        let mut out_file = File::create(&file_dest).await?;
        written_files.push(file_dest.clone());
        if let Some(csz) = entry.compressed_size {
            if csz > MAX_COMPRESSED_ENTRY_READ_BYTES {
                return Err(anyhow!("Compressed folder entry exceeds size limit"));
            }
            let mut comp_buf = Vec::with_capacity(csz as usize);
            let mut rem = csz;
            while rem > 0 {
                if wait_if_paused(state, transfer_id, pause_flag, cancel_flag, &mut paused_total)
                    .await
                {
                    drop(out_file);
                    cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                    return Ok(ReceiveOutcome::Stopped("cancelled".to_string()));
                }
                let to_read = (rem as usize).min(buf.len());
                let read_res = tokio::select! {
                    _ = wait_until_cancelled(cancel_flag) => {
                        drop(out_file);
                        cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                        return Ok(ReceiveOutcome::Stopped("cancelled".to_string()));
                    }
                    r = reader.read(&mut buf[..to_read]) => r,
                };
                match read_res {
                    Ok(0) => {
                        drop(out_file);
                        let status = if cancel_flag.load(Ordering::Relaxed) {
                            cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                            "cancelled".to_string()
                        } else {
                            "interrupted".to_string()
                        };
                        return Ok(ReceiveOutcome::Stopped(status));
                    }
                    Ok(k) => {
                        comp_buf.extend_from_slice(&buf[..k]);
                        rem -= k as u64;
                        throttle.consume(k).await;
                    }
                    Err(e) => {
                        drop(out_file);
                        let status = if cancel_flag.load(Ordering::Relaxed) {
                            cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                            "cancelled".to_string()
                        } else {
                            format!("failed: {}", e)
                        };
                        return Ok(ReceiveOutcome::Stopped(status));
                    }
                }
            }
            let decompressed = decompress_bytes_zlib(&comp_buf)?;
            out_file.write_all(&decompressed).await?;
            total_received += decompressed.len() as u64;
            session_bytes += decompressed.len() as u64;
        } else {
            let mut rem = entry.size;
            while rem > 0 {
                if wait_if_paused(state, transfer_id, pause_flag, cancel_flag, &mut paused_total)
                    .await
                {
                    drop(out_file);
                    cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                    return Ok(ReceiveOutcome::Stopped("cancelled".to_string()));
                }
                let to_read = (rem as usize).min(buf.len());
                let read_res = tokio::select! {
                    _ = wait_until_cancelled(cancel_flag) => {
                        drop(out_file);
                        cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                        return Ok(ReceiveOutcome::Stopped("cancelled".to_string()));
                    }
                    r = reader.read(&mut buf[..to_read]) => r,
                };
                match read_res {
                    Ok(0) => {
                        drop(out_file);
                        let status = if cancel_flag.load(Ordering::Relaxed) {
                            cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                            "cancelled".to_string()
                        } else {
                            "interrupted".to_string()
                        };
                        return Ok(ReceiveOutcome::Stopped(status));
                    }
                    Ok(k) => {
                        out_file.write_all(&buf[..k]).await?;
                        total_received += k as u64;
                        session_bytes += k as u64;
                        rem -= k as u64;
                        throttle.consume(k).await;
                        if last_emit.elapsed() >= Duration::from_millis(120) {
                            let (bps, eta) = compute_speed_eta(
                                started,
                                paused_total,
                                session_bytes,
                                total_received,
                                header.size,
                            );
                            progress.bytes_transferred = total_received;
                            progress.files_transferred = files_done;
                            progress.speed_bps = bps;
                            progress.eta_secs = eta;
                            upsert_transfer(state, progress.clone()).await;
                            last_emit = Instant::now();
                        }
                    }
                    Err(e) => {
                        drop(out_file);
                        let status = if cancel_flag.load(Ordering::Relaxed) {
                            cleanup_cancelled_folder(&target.folder_dest, created_fresh_dir, &written_files, &created_dirs);
                            "cancelled".to_string()
                        } else {
                            format!("failed: {}", e)
                        };
                        return Ok(ReceiveOutcome::Stopped(status));
                    }
                }
            }
        }
        out_file.flush().await?;
        files_done += 1;
        progress.bytes_transferred = total_received;
        progress.files_transferred = files_done;
        if last_emit.elapsed() >= Duration::from_millis(120) {
            let (bps, eta) = compute_speed_eta(
                started,
                paused_total,
                session_bytes,
                total_received,
                header.size,
            );
            progress.speed_bps = bps;
            progress.eta_secs = eta;
            upsert_transfer(state, progress.clone()).await;
            last_emit = Instant::now();
        }
    }

    progress.files_transferred = files_done;
    Ok(ReceiveOutcome::Completed)
}
