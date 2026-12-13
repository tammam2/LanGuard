use crate::models::{AccessRequest, InternetPolicy, RoomRole};
use crate::state::AppState;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use uuid::Uuid;

pub const CONTROL_PORT: u16 = 45456;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlMsg {
    Auth {
        peer_id: String,
        username: String,
        hostname: String,
        pin_hash: String,
    },
    AuthOk {
        room_name: String,
        policy: InternetPolicy,
    },
    AuthFail {
        reason: String,
    },
    SetPolicy {
        policy: InternetPolicy,
    },
    RequestAccess {
        request_id: String,
        app_name: Option<String>,
        app_path: Option<String>,
        duration_secs: u64,
        max_mb: Option<u64>,
        reason: String,
    },
    AccessDecision {
        request_id: String,
        approved: bool,
        policy: Option<InternetPolicy>,
        note: String,
    },
    Kick {
        reason: String,
    },
}

pub fn hash_pin(pin: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"LanGuard-PIN-v1:");
    hasher.update(pin.trim().as_bytes());
    hex::encode(hasher.finalize())
}

/// Non-recursive helper that applies an InternetPolicy immediately to WFP + AppState.
async fn apply_local_policy_now(state: &AppState, policy: InternetPolicy) -> Result<()> {
    {
        let mut wfp = state.wfp.lock().await;
        match &policy {
            InternetPolicy::BlockAll => {
                wfp.disable_lan_only_block()?;
                wfp.enable_lan_only_block()?;
            }
            InternetPolicy::FullInternet => {
                wfp.disable_lan_only_block()?;
            }
            InternetPolicy::TimedPeek { .. } => {
                wfp.disable_lan_only_block()?;
            }
            InternetPolicy::AppWhitelist { apps, .. } => {
                wfp.enable_lan_only_block()?;
                for exe in apps {
                    let _ = wfp.allow_app_internet(exe);
                }
            }
        }
    }

    {
        let mut s = state.inner.write().await;
        s.policy = policy.clone();
        s.data_blocker_active = !matches!(
            policy,
            InternetPolicy::FullInternet | InternetPolicy::TimedPeek { .. }
        );
        s.traffic.data_blocker_active = s.data_blocker_active;
    }

    Ok(())
}

/// Apply an InternetPolicy locally to the WFP engine and schedule automatic re-block
/// if the policy has a timer (`until_unix`).
pub async fn apply_local_policy(state: &AppState, policy: InternetPolicy) -> Result<()> {
    let now = Utc::now().timestamp();
    let expiry = match &policy {
        InternetPolicy::TimedPeek { until_unix, .. } => Some(*until_unix),
        InternetPolicy::AppWhitelist { until_unix, .. } => *until_unix,
        _ => None,
    };

    apply_local_policy_now(state, policy).await?;

    if let Some(until) = expiry {
        let wait_secs = (until - now).max(1) as u64;
        let st = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(wait_secs)).await;
            let should_revert = {
                let s = st.inner.read().await;
                match &s.policy {
                    InternetPolicy::TimedPeek { until_unix, .. } => *until_unix == until,
                    InternetPolicy::AppWhitelist {
                        until_unix: Some(u),
                        ..
                    } => *u == until,
                    _ => false,
                }
            };
            if should_revert {
                let _ = apply_local_policy_now(&st, InternetPolicy::BlockAll).await;
            }
        });
    }

    Ok(())
}

/// Start Host TCP Control Server on port 45456.
pub fn spawn_host_server(state: AppState, app: AppHandle) {
    tokio::spawn(async move {
        let listener = match TcpListener::bind(("0.0.0.0", CONTROL_PORT)).await {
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
                let _ = handle_host_client(st, app_h, stream, addr.ip().to_string()).await;
            });
        }
    });
}

async fn handle_host_client(
    state: AppState,
    app: AppHandle,
    stream: TcpStream,
    peer_ip: String,
) -> Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();

    // First line must be Auth
    let n = reader.read_line(&mut line).await?;
    if n == 0 {
        return Ok(());
    }
    let msg: ControlMsg = serde_json::from_str(line.trim())?;
    let (peer_id, username, hostname) = match msg {
        ControlMsg::Auth {
            peer_id,
            username,
            hostname,
            pin_hash,
        } => {
            let (is_host, expected_pin, room_name) = {
                let s = state.inner.read().await;
                (
                    s.role == RoomRole::Host,
                    s.room_pin.clone(),
                    s.room_name
                        .clone()
                        .unwrap_or_else(|| "LanGuard Room".to_string()),
                )
            };
            if !is_host {
                let resp = serde_json::to_string(&ControlMsg::AuthFail {
                    reason: "Target PC is not currently hosting a room.".to_string(),
                })?;
                let _ = write_half.write_all(format!("{}\n", resp).as_bytes()).await;
                return Ok(());
            }
            let expected_hash = expected_pin.as_deref().map(hash_pin).unwrap_or_default();
            if pin_hash != expected_hash {
                let resp = serde_json::to_string(&ControlMsg::AuthFail {
                    reason: "Invalid 4-digit Room PIN.".to_string(),
                })?;
                let _ = write_half.write_all(format!("{}\n", resp).as_bytes()).await;
                return Ok(());
            }

            let ok_msg = serde_json::to_string(&ControlMsg::AuthOk {
                room_name,
                policy: InternetPolicy::BlockAll,
            })?;
            write_half
                .write_all(format!("{}\n", ok_msg).as_bytes())
                .await?;
            (peer_id, username, hostname)
        }
        _ => return Ok(()),
    };

    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    {
        let mut s = state.inner.write().await;
        let current_room = s.room_name.clone();
        s.client_policy_txs.insert(peer_id.clone(), tx);
        let now = Utc::now().timestamp();
        let entry = s
            .peers
            .entry(peer_id.clone())
            .or_insert_with(|| crate::models::PeerInfo {
                peer_id: peer_id.clone(),
                username: username.clone(),
                hostname: hostname.clone(),
                ip: peer_ip.clone(),
                role: RoomRole::Client,
                room_name: current_room,
                ping_ms: None,
                jitter_ms: None,
                packet_loss_pct: 0.0,
                data_blocked: true,
                policy: InternetPolicy::BlockAll,
                active_games: Vec::new(),
                last_seen_unix: now,
                connected_to_host: true,
            });
        entry.connected_to_host = true;
        entry.policy = InternetPolicy::BlockAll;
        entry.data_blocked = true;
    }

    let write_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if write_half
                .write_all(format!("{}\n", msg).as_bytes())
                .await
                .is_err()
            {
                break;
            }
        }
    });

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line).await?;
        if bytes == 0 {
            break;
        }
        if let Ok(ControlMsg::RequestAccess {
            request_id,
            app_name,
            app_path,
            duration_secs,
            max_mb,
            reason,
        }) = serde_json::from_str::<ControlMsg>(line.trim())
        {
            let req = AccessRequest {
                id: request_id,
                peer_id: peer_id.clone(),
                username: username.clone(),
                peer_ip: peer_ip.clone(),
                app_name,
                app_path,
                duration_secs,
                max_mb,
                reason,
                created_unix: Utc::now().timestamp(),
                status: "pending".to_string(),
            };
            state.inner.write().await.pending_requests.push(req.clone());
            let _ = app.emit("host-access-request", req);
        }
    }

    write_task.abort();
    {
        let mut s = state.inner.write().await;
        s.client_policy_txs.remove(&peer_id);
        if let Some(p) = s.peers.get_mut(&peer_id) {
            p.connected_to_host = false;
        }
    }
    Ok(())
}

/// Client joins a Host room using Host IP + 4-digit PIN.
pub async fn join_host_room(
    state: AppState,
    app: AppHandle,
    host_ip: String,
    pin: String,
) -> Result<String> {
    let addr = format!("{}:{}", host_ip.trim(), CONTROL_PORT);
    let stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(&addr))
        .await
        .map_err(|_| anyhow::anyhow!("Timed out connecting to Host at {}", addr))??;

    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);

    let (peer_id, username, hostname) = {
        let s = state.inner.read().await;
        (s.peer_id.clone(), s.username.clone(), s.hostname.clone())
    };

    let auth = ControlMsg::Auth {
        peer_id,
        username,
        hostname,
        pin_hash: hash_pin(&pin),
    };
    let auth_json = serde_json::to_string(&auth)?;
    write_half
        .write_all(format!("{}\n", auth_json).as_bytes())
        .await?;

    let mut line = String::new();
    let n = reader.read_line(&mut line).await?;
    if n == 0 {
        anyhow::bail!("Host closed connection during authentication.");
    }

    let (room_name, initial_policy) = match serde_json::from_str::<ControlMsg>(line.trim())? {
        ControlMsg::AuthOk { room_name, policy } => (room_name, policy),
        ControlMsg::AuthFail { reason } => anyhow::bail!(reason),
        _ => anyhow::bail!("Unexpected response from Host."),
    };

    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    {
        let mut s = state.inner.write().await;
        s.role = RoomRole::Client;
        s.room_name = Some(room_name.clone());
        s.room_pin = Some(pin);
        s.host_ip = Some(host_ip.clone());
        s.host_outbound_tx = Some(tx);
    }

    // Apply initial LAN-only policy pushed by Host
    apply_local_policy(&state, initial_policy).await?;

    let write_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if write_half
                .write_all(format!("{}\n", msg).as_bytes())
                .await
                .is_err()
            {
                break;
            }
        }
    });

    let st_loop = state.clone();
    tokio::spawn(async move {
        let mut buf = String::new();
        loop {
            buf.clear();
            match reader.read_line(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if let Ok(msg) = serde_json::from_str::<ControlMsg>(buf.trim()) {
                        match msg {
                            ControlMsg::SetPolicy { policy } => {
                                let _ = apply_local_policy(&st_loop, policy.clone()).await;
                                let _ = app.emit("policy-updated", policy);
                            }
                            ControlMsg::AccessDecision {
                                approved,
                                policy,
                                note,
                                ..
                            } => {
                                if approved {
                                    if let Some(p) = policy {
                                        let _ = apply_local_policy(&st_loop, p).await;
                                    }
                                }
                                let _ = app.emit(
                                    "access-decision",
                                    serde_json::json!({
                                        "approved": approved,
                                        "note": note
                                    }),
                                );
                            }
                            ControlMsg::Kick { reason } => {
                                let _ = app.emit("room-kicked", reason);
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        write_task.abort();
        // Dead-man's switch: disconnecting from Host automatically restores internet!
        let _ = apply_local_policy_now(&st_loop, InternetPolicy::FullInternet).await;
        let mut s = st_loop.inner.write().await;
        s.role = RoomRole::Standalone;
        s.room_name = None;
        s.host_ip = None;
        s.host_outbound_tx = None;
    });

    Ok(room_name)
}

pub async fn push_policy_to_peer(
    state: &AppState,
    peer_id: &str,
    policy: InternetPolicy,
) -> Result<()> {
    let payload = serde_json::to_string(&ControlMsg::SetPolicy {
        policy: policy.clone(),
    })?;
    let mut s = state.inner.write().await;
    if let Some(tx) = s.client_policy_txs.get(peer_id) {
        tx.send(payload)
            .map_err(|_| anyhow::anyhow!("Peer disconnected from control channel"))?;
        if let Some(peer) = s.peers.get_mut(peer_id) {
            peer.policy = policy.clone();
            peer.data_blocked = !matches!(
                policy,
                InternetPolicy::FullInternet | InternetPolicy::TimedPeek { .. }
            );
        }
        Ok(())
    } else {
        anyhow::bail!("Peer is not connected to your Host room.")
    }
}

pub async fn kick_peer_from_room(state: &AppState, peer_id: &str, reason: String) -> Result<()> {
    let payload = serde_json::to_string(&ControlMsg::Kick { reason })?;
    let mut s = state.inner.write().await;
    if let Some(tx) = s.client_policy_txs.remove(peer_id) {
        let _ = tx.send(payload);
    }
    if let Some(p) = s.peers.get_mut(peer_id) {
        p.connected_to_host = false;
    }
    Ok(())
}

pub async fn send_access_request_to_host(
    state: &AppState,
    app_name: Option<String>,
    app_path: Option<String>,
    duration_secs: u64,
    max_mb: Option<u64>,
    reason: String,
) -> Result<String> {
    let req_id = Uuid::new_v4().to_string();
    let msg = ControlMsg::RequestAccess {
        request_id: req_id.clone(),
        app_name,
        app_path,
        duration_secs,
        max_mb,
        reason,
    };
    let payload = serde_json::to_string(&msg)?;
    let s = state.inner.read().await;
    if let Some(tx) = &s.host_outbound_tx {
        tx.send(payload)
            .map_err(|_| anyhow::anyhow!("Lost connection to Host"))?;
        Ok(req_id)
    } else {
        anyhow::bail!("Not connected to a Host room.")
    }
}
