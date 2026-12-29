use super::controls::{
    finalize_completed, finalize_stopped, register_transfer_controls, upsert_transfer,
    wait_if_paused, wait_until_cancelled,
};
use super::helpers::{
    compute_file_sha256, compute_speed_eta, resolve_dest_path, sanitize_rel_path,
};
use super::protocol::{DropHeader, FolderEntryHeader, CHUNK_SIZE};
use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::Result;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::OwnedReadHalf;

pub(super) struct ReceiveTarget {
    pub(super) base_dir: PathBuf,
    pub(super) drops_root: PathBuf,
    pub(super) part_path: PathBuf,
    pub(super) safe_name: String,
    pub(super) duplicate_policy: String,
    pub(super) resume_offset: u64,
}

/// Receive a single file with `.lgpart` resume support and optional SHA-256 verification.
pub(super) async fn receive_single_file(
    state: AppState,
    mut reader: BufReader<OwnedReadHalf>,
    header: DropHeader,
    peer_ip: String,
    target: ReceiveTarget,
) -> Result<()> {
    let ReceiveTarget {
        base_dir,
        part_path,
        safe_name,
        duplicate_policy,
        resume_offset,
        ..
    } = target;
    let transfer_id = header.transfer_id.clone();
    let (cancel_flag, pause_flag) = register_transfer_controls(&state, &transfer_id).await;
    let started = Instant::now();
    let mut last_emit = Instant::now();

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
        transfer_id: transfer_id.clone(),
        batch_id: header.batch_id,
        batch_total: header.batch_total,
        filename: safe_name.clone(),
        is_folder: false,
        is_text: false,
        text_content: None,
        files_transferred: 0,
        total_files: 1,
        peer_name: header.sender_name,
        peer_ip,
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
        if wait_if_paused(&state, &transfer_id, &pause_flag, &cancel_flag).await {
            let _ = out_file.flush().await;
            drop(out_file);
            let _ = std::fs::remove_file(&part_path);
            finalize_stopped(&state, &transfer_id, progress, "cancelled".to_string(), false).await;
            return Ok(());
        }

        let to_read = (remaining as usize).min(buf.len());
        let read_res = tokio::select! {
            _ = wait_until_cancelled(&cancel_flag) => {
                let _ = out_file.flush().await;
                drop(out_file);
                let _ = std::fs::remove_file(&part_path);
                finalize_stopped(&state, &transfer_id, progress, "cancelled".to_string(), false).await;
                return Ok(());
            }
            r = reader.read(&mut buf[..to_read]) => r,
        };
        match read_res {
            Ok(0) => {
                let _ = out_file.flush().await;
                drop(out_file);
                let status = if cancel_flag.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&part_path);
                    "cancelled".to_string()
                } else {
                    // Sender disconnected unexpectedly — keep .lgpart for resume!
                    "interrupted (ready to resume)".to_string()
                };
                finalize_stopped(&state, &transfer_id, progress, status, false).await;
                return Ok(());
            }
            Ok(k) => {
                out_file.write_all(&buf[..k]).await?;
                received += k as u64;
                session_bytes += k as u64;
                remaining -= k as u64;
                if last_emit.elapsed() >= Duration::from_millis(120) || remaining == 0 {
                    let (bps, eta) =
                        compute_speed_eta(started, session_bytes, received, header.size);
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
                let status = if cancel_flag.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&part_path);
                    "cancelled".to_string()
                } else {
                    format!("failed: {} (partial kept)", e)
                };
                finalize_stopped(&state, &transfer_id, progress, status, false).await;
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
                progress.sha256_verified = Some(false);
                finalize_stopped(
                    &state,
                    &transfer_id,
                    progress,
                    "failed: SHA-256 mismatch".to_string(),
                    false,
                )
                .await;
                return Ok(());
            }
        }
    }

    let final_path = resolve_dest_path(&base_dir, &safe_name, &duplicate_policy);
    if final_path.exists() && duplicate_policy == "overwrite" {
        let _ = std::fs::remove_file(&final_path);
    }
    std::fs::rename(&part_path, &final_path)?;

    progress.saved_path = Some(final_path.to_string_lossy().to_string());
    progress.sha256_verified = verified;
    finalize_completed(
        &state,
        &transfer_id,
        progress,
        header.size,
        1,
        format!("Received {}", safe_name),
    )
    .await;
    Ok(())
}

/// Receive a multi-file folder stream into the drops directory.
pub(super) async fn receive_folder(
    state: AppState,
    mut reader: BufReader<OwnedReadHalf>,
    header: DropHeader,
    peer_ip: String,
    target: ReceiveTarget,
) -> Result<()> {
    let ReceiveTarget {
        drops_root,
        safe_name,
        duplicate_policy,
        ..
    } = target;
    let transfer_id = header.transfer_id.clone();
    let (cancel_flag, pause_flag) = register_transfer_controls(&state, &transfer_id).await;
    let started = Instant::now();
    let mut last_emit = Instant::now();

    let folder_dest = if header.is_retry && drops_root.join(&safe_name).exists() {
        drops_root.join(&safe_name)
    } else {
        resolve_dest_path(&drops_root, &safe_name, &duplicate_policy)
    };
    std::fs::create_dir_all(&folder_dest)?;

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        batch_id: header.batch_id,
        batch_total: header.batch_total,
        filename: safe_name.clone(),
        is_folder: true,
        is_text: false,
        text_content: None,
        files_transferred: 0,
        total_files: header.file_count,
        peer_name: header.sender_name,
        peer_ip,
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
                finalize_stopped(&state, &transfer_id, progress, "cancelled".to_string(), false).await;
                return Ok(());
            }
            r = reader.read_line(&mut entry_line) => r?,
        };
        if en == 0 {
            let status = if cancel_flag.load(Ordering::Relaxed) {
                let _ = std::fs::remove_dir_all(&folder_dest);
                "cancelled".to_string()
            } else {
                "interrupted".to_string()
            };
            finalize_stopped(&state, &transfer_id, progress, status, false).await;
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
            if wait_if_paused(&state, &transfer_id, &pause_flag, &cancel_flag).await {
                drop(out_file);
                let _ = std::fs::remove_dir_all(&folder_dest);
                finalize_stopped(&state, &transfer_id, progress, "cancelled".to_string(), false)
                    .await;
                return Ok(());
            }
            let to_read = (rem as usize).min(buf.len());
            let read_res = tokio::select! {
                _ = wait_until_cancelled(&cancel_flag) => {
                    drop(out_file);
                    let _ = std::fs::remove_dir_all(&folder_dest);
                    finalize_stopped(&state, &transfer_id, progress, "cancelled".to_string(), false).await;
                    return Ok(());
                }
                r = reader.read(&mut buf[..to_read]) => r,
            };
            match read_res {
                Ok(0) => {
                    drop(out_file);
                    let status = if cancel_flag.load(Ordering::Relaxed) {
                        let _ = std::fs::remove_dir_all(&folder_dest);
                        "cancelled".to_string()
                    } else {
                        "interrupted".to_string()
                    };
                    finalize_stopped(&state, &transfer_id, progress, status, false).await;
                    return Ok(());
                }
                Ok(k) => {
                    out_file.write_all(&buf[..k]).await?;
                    total_received += k as u64;
                    rem -= k as u64;
                    if last_emit.elapsed() >= Duration::from_millis(120) {
                        let (bps, eta) = compute_speed_eta(
                            started,
                            total_received,
                            total_received,
                            header.size,
                        );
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
                    let status = if cancel_flag.load(Ordering::Relaxed) {
                        let _ = std::fs::remove_dir_all(&folder_dest);
                        "cancelled".to_string()
                    } else {
                        format!("failed: {}", e)
                    };
                    finalize_stopped(&state, &transfer_id, progress, status, false).await;
                    return Ok(());
                }
            }
        }
        out_file.flush().await?;
        files_done += 1;
    }

    finalize_completed(
        &state,
        &transfer_id,
        progress,
        header.size,
        files_done,
        format!("Received folder {}", safe_name),
    )
    .await;
    Ok(())
}
