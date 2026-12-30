use crate::models::{FileTransferProgress, UiEvent};
use crate::state::AppState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(super) async fn register_transfer_controls(
    state: &AppState,
    transfer_id: &str,
) -> (Arc<AtomicBool>, Arc<AtomicBool>) {
    let cancel = Arc::new(AtomicBool::new(false));
    let pause = Arc::new(AtomicBool::new(false));
    state
        .cancel_flags
        .lock()
        .await
        .insert(transfer_id.to_string(), cancel.clone());
    state
        .pause_flags
        .lock()
        .await
        .insert(transfer_id.to_string(), pause.clone());
    (cancel, pause)
}

pub(super) async fn cleanup_transfer_controls(state: &AppState, transfer_id: &str) {
    state.cancel_flags.lock().await.remove(transfer_id);
    state.pause_flags.lock().await.remove(transfer_id);
}

pub(super) async fn wait_until_cancelled(cancel_flag: &AtomicBool) {
    while !cancel_flag.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}

fn apply_pause_state(t: &mut FileTransferProgress, paused: bool) {
    t.paused = paused;
    if paused {
        t.status = "paused".to_string();
        t.speed_bps = 0;
        t.eta_secs = None;
    } else {
        t.status = if t.direction == "sending" {
            "sending".to_string()
        } else {
            "receiving".to_string()
        };
    }
}

/// Handle a UDP transfer control signal ("pause" | "resume" | "cancel") sent by the remote peer.
/// Rejects spoofed signals whose `src_ip` does not match the transfer's recorded `peer_ip`.
pub async fn handle_peer_control(state: &AppState, src_ip: &str, transfer_id: &str, action: &str) {
    let ip_mismatch = {
        let s = state.inner.read().await;
        s.transfers
            .iter()
            .find(|t| t.transfer_id == transfer_id)
            .map(|t| t.peer_ip != src_ip)
            .unwrap_or(false)
    };
    if ip_mismatch {
        return;
    }

    match action {
        "pause" => {
            let mut s = state.inner.write().await;
            if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
                t.peer_paused = true;
                t.speed_bps = 0;
                t.eta_secs = None;
            }
            drop(s);
            state.emit_ui(UiEvent::StateChanged);
        }
        "resume" => {
            let mut s = state.inner.write().await;
            if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
                t.peer_paused = false;
            }
            drop(s);
            state.emit_ui(UiEvent::StateChanged);
        }
        "cancel" => {
            if let Some(flag) = state.cancel_flags.lock().await.get(transfer_id) {
                flag.store(true, Ordering::Relaxed);
            }
            if let Some(pflag) = state.pause_flags.lock().await.get(transfer_id) {
                pflag.store(false, Ordering::Relaxed);
            }
            state.emit_ui(UiEvent::StateChanged);
        }
        _ => {}
    }
}

pub async fn toggle_pause_transfer(state: &AppState, transfer_id: &str) -> bool {
    let flag = state.pause_flags.lock().await.get(transfer_id).cloned();
    if let Some(f) = flag {
        let now_paused = !f.load(Ordering::Relaxed);
        f.store(now_paused, Ordering::Relaxed);
        let peer_ip = {
            let mut s = state.inner.write().await;
            if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
                apply_pause_state(t, now_paused);
                Some(t.peer_ip.clone())
            } else {
                None
            }
        };
        if let Some(ip) = peer_ip {
            let tid = transfer_id.to_string();
            let act = if now_paused { "pause" } else { "resume" };
            tokio::spawn(async move {
                crate::lan_discovery::send_transfer_control(&ip, &tid, act).await;
            });
        }
        state.emit_ui(UiEvent::StateChanged);
        return now_paused;
    }
    false
}

/// Wait while paused, accumulating paused duration into `paused_total`.
/// Returns `true` if cancelled while paused.
pub(super) async fn wait_if_paused(
    state: &AppState,
    transfer_id: &str,
    pause_flag: &AtomicBool,
    cancel_flag: &AtomicBool,
    paused_total: &mut Duration,
) -> bool {
    let mut pause_started: Option<Instant> = None;
    while pause_flag.load(Ordering::Relaxed) {
        if cancel_flag.load(Ordering::Relaxed) {
            if let Some(ps) = pause_started {
                *paused_total += ps.elapsed();
            }
            return true;
        }
        if pause_started.is_none() {
            pause_started = Some(Instant::now());
            let mut s = state.inner.write().await;
            if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
                apply_pause_state(t, true);
            }
            drop(s);
            state.emit_ui(UiEvent::StateChanged);
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    if let Some(ps) = pause_started {
        *paused_total += ps.elapsed();
        let mut s = state.inner.write().await;
        if let Some(t) = s.transfers.iter_mut().find(|t| t.transfer_id == transfer_id) {
            apply_pause_state(t, false);
        }
        drop(s);
        state.emit_ui(UiEvent::StateChanged);
    }
    cancel_flag.load(Ordering::Relaxed)
}

pub(super) async fn upsert_transfer(state: &AppState, mut item: FileTransferProgress) {
    {
        let mut s = state.inner.write().await;
        if let Some(existing) = s
            .transfers
            .iter_mut()
            .find(|t| t.transfer_id == item.transfer_id)
        {
            let is_active = matches!(
                item.status.as_str(),
                "sending" | "receiving" | "paused" | "transferring"
            );
            if is_active {
                item.peer_paused = existing.peer_paused;
            } else {
                item.peer_paused = false;
            }
            *existing = item;
        } else {
            s.transfers.insert(0, item);
            if s.transfers.len() > 200 {
                s.transfers.truncate(200);
            }
        }
    }
    state.emit_ui(UiEvent::StateChanged);
}

pub(super) async fn finalize_stopped(
    state: &AppState,
    transfer_id: &str,
    mut progress: FileTransferProgress,
    status: String,
    can_retry: bool,
) {
    progress.status = status;
    progress.paused = false;
    progress.peer_paused = false;
    progress.speed_bps = 0;
    progress.eta_secs = None;
    progress.can_retry = can_retry;
    upsert_transfer(state, progress).await;
    cleanup_transfer_controls(state, transfer_id).await;
}

pub(super) async fn finalize_completed(
    state: &AppState,
    transfer_id: &str,
    mut progress: FileTransferProgress,
    total_bytes: u64,
    files_done: u64,
    toast_message: String,
) {
    progress.bytes_transferred = total_bytes;
    progress.files_transferred = files_done;
    progress.speed_bps = 0;
    progress.eta_secs = Some(0);
    progress.status = "completed".to_string();
    progress.paused = false;
    progress.peer_paused = false;
    progress.can_retry = false;
    upsert_transfer(state, progress).await;
    state.emit_ui(UiEvent::Toast {
        message: toast_message,
        is_error: false,
    });
    cleanup_transfer_controls(state, transfer_id).await;
}
