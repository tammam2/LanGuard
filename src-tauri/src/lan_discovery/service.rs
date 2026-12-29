use super::game_scan::scan_local_games_once;
use super::ping::spawn_ping_task;
use super::{
    compute_subnet_broadcast, create_reusable_udp, TransferControlPacket, DISCOVERY_PORT,
};
use crate::lan_fixer::refresh_adapters_in_state;
use crate::models::{ActiveGameServer, PeerInfo, UiEvent};
use crate::state::AppState;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Serialize, Deserialize)]
struct DiscoveryBeacon {
    peer_id: String,
    username: String,
    hostname: String,
    local_ip: String,
    data_blocked: bool,
    active_games: Vec<ActiveGameServer>,
    version: String,
    #[serde(default)]
    device_type: Option<String>,
}

async fn prune_stale_peers(state: &AppState, max_age_secs: i64) -> bool {
    let mut s = state.inner.write().await;
    let before = s.peers.len();
    let now = Utc::now().timestamp();
    s.peers.retain(|_, p| now - p.last_seen_unix < max_age_secs);
    s.peers.len() != before
}

/// Send a lightweight UDP transfer control signal ("pause" | "resume" | "cancel") directly to peer_ip:45454.
pub async fn send_transfer_control(peer_ip: &str, transfer_id: &str, action: &str) {
    let Ok(parsed_ip) = peer_ip.trim().parse::<Ipv4Addr>() else {
        return;
    };
    let pkt = TransferControlPacket {
        kind: "xfer_ctrl".to_string(),
        transfer_id: transfer_id.to_string(),
        action: action.to_string(),
    };
    let Ok(payload) = serde_json::to_vec(&pkt) else {
        return;
    };
    let Ok(sock) = create_reusable_udp(Ipv4Addr::UNSPECIFIED, 0) else {
        return;
    };
    let dest = SocketAddr::new(IpAddr::V4(parsed_ip), DISCOVERY_PORT);
    let _ = sock.send_to(&payload, dest).await;
    tokio::time::sleep(Duration::from_millis(15)).await;
    let _ = sock.send_to(&payload, dest).await;
}

/// Send one discovery beacon directly out of the selected physical LAN IP
/// to its directed subnet broadcast address (bypassing Radmin / ProtonVPN).
pub async fn send_discovery_beacon_once(state: &AppState) {
    let (beacon, bind_ip_str, prefix) = {
        let s = state.inner.read().await;
        (
            DiscoveryBeacon {
                peer_id: s.peer_id.clone(),
                username: s.username.clone(),
                hostname: s.hostname.clone(),
                local_ip: s.local_ip.clone(),
                data_blocked: s.data_blocker_active,
                active_games: s.active_games.clone(),
                version: "1.1.0".to_string(),
                device_type: Some("desktop".to_string()),
            },
            s.local_ip.clone(),
            s.subnet_prefix,
        )
    };

    let Ok(payload) = serde_json::to_vec(&beacon) else {
        return;
    };
    let bind_ip = bind_ip_str
        .parse::<Ipv4Addr>()
        .unwrap_or(Ipv4Addr::UNSPECIFIED);
    let Ok(sock) = create_reusable_udp(bind_ip, 0) else {
        return;
    };

    // 1. Send to directed subnet broadcast (e.g. 192.168.43.255) — bypasses VPN/Radmin adapters!
    if let Some(subnet_bcast) = compute_subnet_broadcast(&bind_ip_str, prefix) {
        let dest = SocketAddr::new(IpAddr::V4(subnet_bcast), DISCOVERY_PORT);
        let _ = sock.send_to(&payload, dest).await;
    }
    // 2. Also send to 255.255.255.255 from the bound physical IP as fallback
    let global_bcast = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), DISCOVERY_PORT);
    let _ = sock.send_to(&payload, global_bcast).await;
}

/// Trigger an immediate full refresh (adapters + discovery burst + game scan + stale prune).
pub async fn refresh_lobby_now(state: &AppState) {
    let _ = refresh_adapters_in_state(state).await;
    scan_local_games_once(state).await;
    let _ = prune_stale_peers(state, 10).await;
    send_discovery_beacon_once(state).await;
    tokio::time::sleep(Duration::from_millis(180)).await;
    send_discovery_beacon_once(state).await;
}

fn spawn_discovery_task(state: AppState) {
    tokio::spawn(async move {
        let _ = refresh_adapters_in_state(&state).await;

        let recv_sock = match create_reusable_udp(Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT) {
            Ok(s) => Arc::new(s),
            Err(_) => return,
        };

        let recv_state = state.clone();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 8192];
            loop {
                if let Ok((len, src)) = recv_sock.recv_from(&mut buf).await {
                    if let Ok(ctrl) = serde_json::from_slice::<TransferControlPacket>(&buf[..len]) {
                        if ctrl.kind == "xfer_ctrl" {
                            crate::file_drop::handle_peer_control(
                                &recv_state,
                                &ctrl.transfer_id,
                                &ctrl.action,
                            )
                            .await;
                            continue;
                        }
                    }
                    if let Ok(beacon) = serde_json::from_slice::<DiscoveryBeacon>(&buf[..len]) {
                        let changed = {
                            let mut s = recv_state.inner.write().await;
                            if beacon.peer_id == s.peer_id {
                                continue;
                            }
                            // Prefer source IP from actual LAN packet (always real Wi-Fi IP)
                            let ip = src.ip().to_string();
                            let now = Utc::now().timestamp();
                            let device_type = beacon
                                .device_type
                                .filter(|t| !t.trim().is_empty())
                                .unwrap_or_else(|| {
                                    if beacon.hostname.eq_ignore_ascii_case("Android") {
                                        "phone".to_string()
                                    } else {
                                        "desktop".to_string()
                                    }
                                });
                            let is_new = !s.peers.contains_key(&beacon.peer_id);
                            let entry =
                                s.peers.entry(beacon.peer_id.clone()).or_insert_with(|| PeerInfo {
                                    peer_id: beacon.peer_id.clone(),
                                    username: beacon.username.clone(),
                                    hostname: beacon.hostname.clone(),
                                    ip: ip.clone(),
                                    ping_ms: None,
                                    jitter_ms: None,
                                    packet_loss_pct: 0.0,
                                    data_blocked: beacon.data_blocked,
                                    active_games: beacon.active_games.clone(),
                                    last_seen_unix: now,
                                    device_type: device_type.clone(),
                                });
                            let dirty = is_new
                                || entry.username != beacon.username
                                || entry.hostname != beacon.hostname
                                || entry.ip != ip
                                || entry.data_blocked != beacon.data_blocked
                                || entry.active_games != beacon.active_games
                                || entry.device_type != device_type;
                            entry.username = beacon.username;
                            entry.hostname = beacon.hostname;
                            entry.ip = ip;
                            entry.data_blocked = beacon.data_blocked;
                            entry.active_games = beacon.active_games;
                            entry.last_seen_unix = now;
                            entry.device_type = device_type;
                            dirty
                        };
                        if changed {
                            recv_state.emit_ui(UiEvent::StateChanged);
                        }
                    }
                }
            }
        });

        let mut tick_count: u64 = 0;
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        loop {
            interval.tick().await;
            tick_count += 1;
            if tick_count % 5 == 0 {
                let _ = refresh_adapters_in_state(&state).await;
            }
            if prune_stale_peers(&state, 12).await {
                state.emit_ui(UiEvent::StateChanged);
            }
            send_discovery_beacon_once(&state).await;
        }
    });
}

fn spawn_broadcast_relay(state: AppState) {
    tokio::spawn(async move {
        let relay_ports: [u16; 2] = [4445, 19132];
        for port in relay_ports {
            let st_c = state.clone();
            tokio::spawn(async move {
                let sock = match create_reusable_udp(Ipv4Addr::UNSPECIFIED, port) {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let mut buf = vec![0u8; 2048];
                loop {
                    if let Ok((len, src)) = sock.recv_from(&mut buf).await {
                        let (enabled, my_ip, prefix) = {
                            let s = st_c.inner.read().await;
                            (s.broadcast_relay_active, s.local_ip.clone(), s.subnet_prefix)
                        };
                        if !enabled || src.ip().to_string() == my_ip {
                            continue;
                        }
                        let dest_ip = compute_subnet_broadcast(&my_ip, prefix)
                            .unwrap_or(Ipv4Addr::BROADCAST);
                        let bcast = SocketAddr::new(IpAddr::V4(dest_ip), port);
                        let _ = sock.send_to(&buf[..len], bcast).await;
                    }
                }
            });
        }
    });
}

pub fn spawn_discovery_and_ping(state: AppState) {
    // 1. UDP Discovery Listener & Broadcaster (bound to selected physical LAN IP)
    spawn_discovery_task(state.clone());
    // 2. App-Level UDP Ping Responder & Prober (bypasses Windows ICMP blocks & VPNs)
    spawn_ping_task(state.clone());
    // 3. Active Local Game Server Scanner
    let st_scan = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(6));
        loop {
            interval.tick().await;
            scan_local_games_once(&st_scan).await;
        }
    });
    // 4. LAN Broadcast Relay (forwards game LAN beacons strictly to selected physical subnet)
    spawn_broadcast_relay(state);
}
