use super::compress::new_zlib_decoder;
use super::controls::{
    finalize_completed, finalize_stopped, register_transfer_controls, upsert_transfer,
    wait_if_paused, wait_until_cancelled,
};
use super::helpers::{compute_file_sha256, compute_speed_eta, resolve_dest_path};
use super::protocol::{DropHeader, CHUNK_SIZE};
use super::throttle::BandwidthThrottle;
use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::Result;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};

pub(super) struct ReceiveTarget {
    pub(super) base_dir: PathBuf,
    pub(super) folder_dest: PathBuf,
    pub(super) part_path: PathBuf,
    pub(super) safe_name: String,
    pub(super) duplicate_policy: String,
    pub(super) resume_offset: u64,
    pub(super) skip_files: Vec<String>,
    pub(super) use_deflate: bool,
    pub(super) max_transfer_mbps: Option<u32>,
}

pub(super) enum ReceiveOutcome {
    Completed,
    Stopped(String),
}

/// Receive a single file with `.lgpart` resume, optional zlib inflate, throttling, and SHA-256 verification.
pub(super) async fn receive_single_file<R: AsyncRead + Unpin + Send>(
    state: AppState,
    mut reader: BufReader<R>,
    header: DropHeader,
    peer_ip: String,
    target: ReceiveTarget,
) -> Result<()> {
    let transfer_id = header.transfer_id.clone();
    let safe_name = target.safe_name.clone();
    let total_bytes = header.size;
    let (cancel_flag, pause_flag) = register_transfer_controls(&state, &transfer_id).await;

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        batch_id: header.batch_id.clone(),
        batch_total: header.batch_total,
        filename: safe_name.clone(),
        is_folder: false,
        is_text: false,
        text_content: None,
        files_transferred: 0,
        total_files: 1,
        peer_name: header.sender_name.clone(),
        peer_ip,
        direction: "receiving".to_string(),
        bytes_transferred: target.resume_offset,
        total_bytes,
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

    let res = receive_single_file_inner(
        &state,
        &mut reader,
        &header,
        &target,
        &transfer_id,
        &cancel_flag,
        &pause_flag,
        &mut progress,
    )
    .await;

    match res {
        Ok(ReceiveOutcome::Completed) => {
            finalize_completed(
                &state,
                &transfer_id,
                progress,
                total_bytes,
                1,
                format!("Received {}", safe_name),
            )
            .await;
            Ok(())
        }
        Ok(ReceiveOutcome::Stopped(status)) => {
            finalize_stopped(&state, &transfer_id, progress, status, false).await;
            Ok(())
        }
        Err(e) => {
            finalize_stopped(
                &state,
                &transfer_id,
                progress,
                format!("failed: {} (partial kept)", e),
                false,
            )
            .await;
            Err(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn receive_single_file_inner<R: AsyncRead + Unpin + Send>(
    state: &AppState,
    reader: &mut BufReader<R>,
    header: &DropHeader,
    target: &ReceiveTarget,
    transfer_id: &str,
    cancel_flag: &AtomicBool,
    pause_flag: &AtomicBool,
    progress: &mut FileTransferProgress,
) -> Result<ReceiveOutcome> {
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut paused_total = Duration::ZERO;
    let mut throttle = BandwidthThrottle::from_mbps(target.max_transfer_mbps);

    let mut out_file = if target.resume_offset > 0 {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&target.part_path)
            .await?
    } else {
        File::create(&target.part_path).await?
    };

    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut remaining = header.size.saturating_sub(target.resume_offset);
    let mut received = target.resume_offset;
    let mut session_bytes: u64 = 0;
    let mut decoder = if target.use_deflate {
        Some(new_zlib_decoder())
    } else {
        None
    };

    while decoder.is_some() || remaining > 0 {
        if wait_if_paused(state, transfer_id, pause_flag, cancel_flag, &mut paused_total).await {
            let _ = out_file.flush().await;
            drop(out_file);
            let _ = std::fs::remove_file(&target.part_path);
            return Ok(ReceiveOutcome::Stopped("cancelled".to_string()));
        }

        let to_read = if decoder.is_some() {
            buf.len()
        } else {
            (remaining as usize).min(buf.len())
        };
        let read_res = tokio::select! {
            _ = wait_until_cancelled(cancel_flag) => {
                let _ = out_file.flush().await;
                drop(out_file);
                let _ = std::fs::remove_file(&target.part_path);
                return Ok(ReceiveOutcome::Stopped("cancelled".to_string()));
            }
            r = reader.read(&mut buf[..to_read]) => r,
        };
        match read_res {
            Ok(0) => {
                if decoder.is_some() {
                    break;
                }
                let _ = out_file.flush().await;
                drop(out_file);
                let status = if cancel_flag.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&target.part_path);
                    "cancelled".to_string()
                } else {
                    "interrupted (ready to resume)".to_string()
                };
                return Ok(ReceiveOutcome::Stopped(status));
            }
            Ok(k) => {
                if let Some(ref mut dec) = decoder {
                    if let Err(e) = dec.write_all(&buf[..k]) {
                        let _ = out_file.flush().await;
                        drop(out_file);
                        let _ = std::fs::remove_file(&target.part_path);
                        return Ok(ReceiveOutcome::Stopped(format!(
                            "failed: decompression error: {}",
                            e
                        )));
                    }
                    let decoded = std::mem::take(dec.get_mut());
                    if !decoded.is_empty() {
                        if received.saturating_add(decoded.len() as u64) > header.size {
                            let _ = out_file.flush().await;
                            drop(out_file);
                            let _ = std::fs::remove_file(&target.part_path);
                            return Ok(ReceiveOutcome::Stopped(
                                "failed: decompressed size exceeded header".to_string(),
                            ));
                        }
                        out_file.write_all(&decoded).await?;
                        received += decoded.len() as u64;
                        session_bytes += decoded.len() as u64;
                    }
                    throttle.consume(k).await;
                } else {
                    out_file.write_all(&buf[..k]).await?;
                    received += k as u64;
                    session_bytes += k as u64;
                    remaining -= k as u64;
                    throttle.consume(k).await;
                }
                if last_emit.elapsed() >= Duration::from_millis(120) || remaining == 0 {
                    let (bps, eta) = compute_speed_eta(
                        started,
                        paused_total,
                        session_bytes,
                        received,
                        header.size,
                    );
                    progress.bytes_transferred = received;
                    progress.speed_bps = bps;
                    progress.eta_secs = eta;
                    upsert_transfer(state, progress.clone()).await;
                    last_emit = Instant::now();
                }
            }
            Err(e) => {
                let _ = out_file.flush().await;
                drop(out_file);
                let status = if cancel_flag.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&target.part_path);
                    "cancelled".to_string()
                } else {
                    format!("failed: {} (partial kept)", e)
                };
                return Ok(ReceiveOutcome::Stopped(status));
            }
        }
    }

    if let Some(dec) = decoder {
        let tail = match dec.finish() {
            Ok(t) => t,
            Err(e) => {
                let _ = out_file.flush().await;
                drop(out_file);
                let _ = std::fs::remove_file(&target.part_path);
                return Ok(ReceiveOutcome::Stopped(format!(
                    "failed: incomplete compressed stream: {}",
                    e
                )));
            }
        };
        if !tail.is_empty() {
            if received.saturating_add(tail.len() as u64) > header.size {
                let _ = out_file.flush().await;
                drop(out_file);
                let _ = std::fs::remove_file(&target.part_path);
                return Ok(ReceiveOutcome::Stopped(
                    "failed: decompressed size exceeded header".to_string(),
                ));
            }
            out_file.write_all(&tail).await?;
            received += tail.len() as u64;
        }
        if received != header.size {
            let _ = out_file.flush().await;
            drop(out_file);
            let _ = std::fs::remove_file(&target.part_path);
            return Ok(ReceiveOutcome::Stopped(
                "interrupted (incomplete compressed stream)".to_string(),
            ));
        }
    }

    out_file.flush().await?;
    drop(out_file);

    let mut verified = None;
    if let Some(ref expected_hex) = header.sha256 {
        progress.status = "verifying sha-256...".to_string();
        upsert_transfer(state, progress.clone()).await;
        if let Some(actual_hex) = compute_file_sha256(target.part_path.clone()).await {
            if actual_hex.eq_ignore_ascii_case(expected_hex) {
                verified = Some(true);
            } else {
                let _ = std::fs::remove_file(&target.part_path);
                progress.sha256_verified = Some(false);
                return Ok(ReceiveOutcome::Stopped(
                    "failed: SHA-256 mismatch".to_string(),
                ));
            }
        }
    }

    let final_path = resolve_dest_path(&target.base_dir, &target.safe_name, &target.duplicate_policy);
    if final_path.exists() && target.duplicate_policy == "overwrite" {
        let _ = std::fs::remove_file(&final_path);
    }
    std::fs::rename(&target.part_path, &final_path)?;

    progress.saved_path = Some(final_path.to_string_lossy().to_string());
    progress.sha256_verified = verified;
    Ok(ReceiveOutcome::Completed)
}
