use super::protocol::{DropHeader, APPROVAL_TIMEOUT};
use crate::models::{PendingIncomingTransfer, UiEvent};
use crate::state::AppState;
use chrono::Utc;
use tokio::sync::{oneshot, watch};

const BATCH_DECISION_TTL_SECS: i64 = 300;

/// Pure policy gate: `require_ack` from the sender can NEVER bypass `always_ask`.
pub(super) fn evaluate_auto_accept_policy(
    receive_policy: &str,
    is_text: bool,
    is_retry: bool,
    existing_part_len: u64,
    trusted_ip: bool,
    accepted_batch: bool,
) -> bool {
    is_text
        || receive_policy == "auto_all"
        || (is_retry && existing_part_len > 0)
        || trusted_ip
        || accepted_batch
}

pub(super) async fn should_auto_accept(
    state: &AppState,
    header: &DropHeader,
    peer_ip: &str,
    is_text: bool,
    receive_policy: &str,
    existing_part_len: u64,
) -> bool {
    if evaluate_auto_accept_policy(
        receive_policy,
        is_text,
        header.is_retry,
        existing_part_len,
        false,
        false,
    ) {
        return true;
    }
    let now = Utc::now().timestamp();
    let trusted_ip = {
        let map = state.auto_accept_ips.lock().await;
        map.get(peer_ip).map(|&exp| exp > now).unwrap_or(false)
    };
    let accepted_batch = if !trusted_ip {
        if let Some(ref bid) = header.batch_id {
            let map = state.accepted_batches.lock().await;
            map.get(bid).map(|&exp| exp > now).unwrap_or(false)
        } else {
            false
        }
    } else {
        false
    };
    evaluate_auto_accept_policy(
        receive_policy,
        is_text,
        header.is_retry,
        existing_part_len,
        trusted_ip,
        accepted_batch,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn resolve_incoming_approval(
    state: &AppState,
    header: &DropHeader,
    safe_name: &str,
    is_folder: bool,
    is_text: bool,
    peer_ip: &str,
    receive_policy: &str,
    existing_part_len: u64,
) -> bool {
    if should_auto_accept(state, header, peer_ip, is_text, receive_policy, existing_part_len)
        .await
    {
        return true;
    }

    let Some(ref bid) = header.batch_id else {
        return request_user_approval(state, header, safe_name, is_folder, peer_ip).await;
    };

    let now = Utc::now().timestamp();
    let rejected = {
        let map = state.rejected_batches.lock().await;
        map.get(bid).map(|&exp| exp > now).unwrap_or(false)
    };
    if rejected {
        return false;
    }

    // Single-flight gate: first arrival prompts once; concurrent batch files await the watch result.
    let (leader_tx, follower_rx) = {
        let mut map = state.pending_batch_approvals.lock().await;
        if let Some(tx) = map.get(bid) {
            (None, Some(tx.subscribe()))
        } else {
            let (tx, _rx) = watch::channel(None);
            map.insert(bid.clone(), tx.clone());
            (Some(tx), None)
        }
    };

    if let Some(rx) = follower_rx {
        return wait_for_batch_decision(rx).await;
    }

    // Re-check in case a previous leader finished right before we inserted.
    let now_recheck = Utc::now().timestamp();
    let pre_decided = {
        let acc = state.accepted_batches.lock().await;
        if acc.get(bid).map(|&exp| exp > now_recheck).unwrap_or(false) {
            Some(true)
        } else {
            None
        }
    };
    let pre_decided = match pre_decided {
        Some(d) => Some(d),
        None => {
            let rej = state.rejected_batches.lock().await;
            if rej.get(bid).map(|&exp| exp > now_recheck).unwrap_or(false) {
                Some(false)
            } else {
                None
            }
        }
    };

    let decision = match pre_decided {
        Some(d) => d,
        None => {
            let d = request_user_approval(state, header, safe_name, is_folder, peer_ip).await;
            let expires = Utc::now().timestamp() + BATCH_DECISION_TTL_SECS;
            if d {
                state
                    .accepted_batches
                    .lock()
                    .await
                    .insert(bid.clone(), expires);
            } else {
                state
                    .rejected_batches
                    .lock()
                    .await
                    .insert(bid.clone(), expires);
            }
            d
        }
    };

    state.pending_batch_approvals.lock().await.remove(bid);
    if let Some(tx) = leader_tx {
        let _ = tx.send(Some(decision));
    }
    decision
}

async fn wait_for_batch_decision(mut rx: watch::Receiver<Option<bool>>) -> bool {
    tokio::time::timeout(APPROVAL_TIMEOUT, async {
        loop {
            if let Some(dec) = *rx.borrow_and_update() {
                return dec;
            }
            if rx.changed().await.is_err() {
                return false;
            }
        }
    })
    .await
    .unwrap_or(false)
}

async fn request_user_approval(
    state: &AppState,
    header: &DropHeader,
    safe_name: &str,
    is_folder: bool,
    peer_ip: &str,
) -> bool {
    let pending = PendingIncomingTransfer {
        transfer_id: header.transfer_id.clone(),
        batch_id: header.batch_id.clone(),
        batch_total: header.batch_total,
        filename: safe_name.to_string(),
        is_folder,
        total_bytes: header.size,
        file_count: header.file_count,
        sender_name: header.sender_name.clone(),
        sender_ip: peer_ip.to_string(),
    };

    let (tx, rx) = oneshot::channel();
    state
        .pending_approvals
        .lock()
        .await
        .insert(header.transfer_id.clone(), tx);
    state
        .inner
        .write()
        .await
        .pending_incoming
        .push(pending.clone());
    state.emit_ui(UiEvent::IncomingTransfer(pending));

    let decision = tokio::time::timeout(APPROVAL_TIMEOUT, rx)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false);

    state
        .pending_approvals
        .lock()
        .await
        .remove(&header.transfer_id);
    let remaining_empty = {
        let mut s = state.inner.write().await;
        s.pending_incoming
            .retain(|p| p.transfer_id != header.transfer_id);
        s.pending_incoming.is_empty()
    };
    state.emit_ui(if remaining_empty {
        UiEvent::PendingCleared
    } else {
        UiEvent::StateChanged
    });
    decision
}
