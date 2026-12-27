use crate::lan_fixer::refresh_adapters_in_state;
use crate::models::{ActiveGameServer, PeerInfo, UiEvent};
use crate::state::AppState;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::{Duration, Instant};
use tokio::net::{TcpStream, UdpSocket};

pub const DISCOVERY_PORT: u16 = 45454;
pub const PING_PORT: u16 = 45455;

#[derive(Debug, Serialize, Deserialize)]
struct DiscoveryBeacon {
    peer_id: String,
    username: String,
    hostname: String,
    local_ip: String,
    data_blocked: bool,
    active_games: Vec<ActiveGameServer>,
    version: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct PingPacket {
    kind: String, // "req" | "res"
    peer_id: String,
    seq: u64,
    sent_ms: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TransferControlPacket {
    pub kind: String,        // "xfer_ctrl"
    pub transfer_id: String,
    pub action: String,      // "pause" | "resume" | "cancel"
}

const KNOWN_GAME_PORTS: &[(&str, u16, &str, &[&str])] = &[
    ("Minecraft Java", 25565, "TCP", &["java", "javaw", "minecraft"]),
    ("Terraria", 7777, "TCP", &["terraria"]),
    ("Source / CS2 / GMod", 27015, "TCP", &["cs2", "csgo", "hl2", "gmod", "srcds"]),
    ("Stardew Valley", 24642, "TCP", &["stardew"]),
    ("Factorio", 34197, "TCP", &["factorio"]),
    ("Valheim", 2456, "TCP", &["valheim"]),
    ("Project Zomboid", 16261, "TCP", &["projectzomboid", "zomboid"]),
];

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

fn create_reusable_udp(bind_ip: Ipv4Addr, port: u16) -> anyhow::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    let addr = SocketAddrV4::new(bind_ip, port);
    socket.bind(&addr.into())?;
    let std_sock: std::net::UdpSocket = socket.into();
    Ok(UdpSocket::from_std(std_sock)?)
}

/// Compute directed subnet broadcast IPv4 (e.g. 192.168.43.15 / 24 -> 192.168.43.255)
/// so broadcasts go strictly out the real Wi-Fi/Ethernet interface and bypass Radmin/ProtonVPN.
pub fn compute_subnet_broadcast(ip_str: &str, prefix: u8) -> Option<Ipv4Addr> {
    let ip: Ipv4Addr = ip_str.parse().ok()?;
    let ip_u32 = u32::from(ip);
    let mask = if prefix == 0 {
        0u32
    } else if prefix >= 32 {
        u32::MAX
    } else {
        !0u32 << (32 - prefix)
    };
    Some(Ipv4Addr::from(ip_u32 | !mask))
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

/// Scan localhost for active LAN game servers, requiring BOTH a matching running game process
/// AND its listening TCP port so unrelated apps on common ports (e.g. 7777) never false-positive.
pub async fn scan_local_games_once(state: &AppState) {
    let local_ip = state.inner.read().await.local_ip.clone();
    let running_procs: Vec<String> = tokio::task::spawn_blocking(|| {
        let mut sys = sysinfo::System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All);
        sys.processes()
            .values()
            .map(|p| p.name().to_string_lossy().to_lowercase())
            .collect()
    })
    .await
    .unwrap_or_default();

    let mut found = Vec::new();
    for (name, port, proto, proc_keywords) in KNOWN_GAME_PORTS {
        let has_game_proc = running_procs
            .iter()
            .any(|pname| proc_keywords.iter().any(|kw| pname.contains(kw)));
        if !has_game_proc {
            continue;
        }
        if *proto == "TCP" {
            let addr = format!("127.0.0.1:{}", port);
            if tokio::time::timeout(Duration::from_millis(100), TcpStream::connect(&addr))
                .await
                .map(|r| r.is_ok())
                .unwrap_or(false)
            {
                found.push(ActiveGameServer {
                    game_name: name.to_string(),
                    ip: local_ip.clone(),
                    port: *port,
                    protocol: "TCP".to_string(),
                });
            }
        }
    }
    let changed = {
        let mut s = state.inner.write().await;
        if s.active_games != found {
            s.active_games = found;
            true
        } else {
            false
        }
    };
    if changed {
        state.emit_ui(UiEvent::StateChanged);
    }
}

/// Trigger an immediate full refresh (adapters + discovery burst + game scan + stale prune).
pub async fn refresh_lobby_now(state: &AppState) {
    let _ = refresh_adapters_in_state(state).await;
    scan_local_games_once(state).await;
    {
        let mut s = state.inner.write().await;
        let now = Utc::now().timestamp();
        s.peers.retain(|_, p| now - p.last_seen_unix < 10);
    }
    send_discovery_beacon_once(state).await;
    tokio::time::sleep(Duration::from_millis(180)).await;
    send_discovery_beacon_once(state).await;
}

pub fn spawn_discovery_and_ping(state: AppState) {
    // 1. UDP Discovery Listener & Broadcaster (bound to selected physical LAN IP)
    let st_disc = state.clone();
    tokio::spawn(async move {
        let _ = refresh_adapters_in_state(&st_disc).await;

        let recv_sock = match create_reusable_udp(Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT) {
            Ok(s) => std::sync::Arc::new(s),
            Err(_) => return,
        };

        let recv_state = st_disc.clone();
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
                            let is_new = !s.peers.contains_key(&beacon.peer_id);
                            let entry = s.peers.entry(beacon.peer_id.clone()).or_insert_with(|| PeerInfo {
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
                            });
                            let dirty = is_new
                                || entry.username != beacon.username
                                || entry.hostname != beacon.hostname
                                || entry.ip != ip
                                || entry.data_blocked != beacon.data_blocked
                                || entry.active_games != beacon.active_games;
                            entry.username = beacon.username;
                            entry.hostname = beacon.hostname;
                            entry.ip = ip;
                            entry.data_blocked = beacon.data_blocked;
                            entry.active_games = beacon.active_games;
                            entry.last_seen_unix = now;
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
                let _ = refresh_adapters_in_state(&st_disc).await;
            }
            let pruned = {
                let mut s = st_disc.inner.write().await;
                let before = s.peers.len();
                let now = Utc::now().timestamp();
                s.peers.retain(|_, p| now - p.last_seen_unix < 12);
                s.peers.len() != before
            };
            if pruned {
                st_disc.emit_ui(UiEvent::StateChanged);
            }
            send_discovery_beacon_once(&st_disc).await;
        }
    });

    // 2. App-Level UDP Ping Responder & Prober (bypasses Windows ICMP blocks & VPNs)
    let st_ping = state.clone();
    tokio::spawn(async move {
        let sock = match create_reusable_udp(Ipv4Addr::UNSPECIFIED, PING_PORT) {
            Ok(s) => std::sync::Arc::new(s),
            Err(_) => return,
        };

        let pending: std::sync::Arc<tokio::sync::Mutex<HashMap<(String, u64), Instant>>> =
            std::sync::Arc::new(tokio::sync::Mutex::new(HashMap::new()));
        let stats: std::sync::Arc<tokio::sync::Mutex<HashMap<String, (u64, u64, Option<f64>)>>> =
            std::sync::Arc::new(tokio::sync::Mutex::new(HashMap::new()));

        let recv_sock = sock.clone();
        let recv_pending = pending.clone();
        let recv_stats = stats.clone();
        let recv_state = st_ping.clone();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 2048];
            loop {
                if let Ok((len, src)) = recv_sock.recv_from(&mut buf).await {
                    if let Ok(pkt) = serde_json::from_slice::<PingPacket>(&buf[..len]) {
                        if pkt.kind == "req" {
                            let my_id = recv_state.inner.read().await.peer_id.clone();
                            let reply = PingPacket {
                                kind: "res".to_string(),
                                peer_id: my_id,
                                seq: pkt.seq,
                                sent_ms: pkt.sent_ms,
                            };
                            if let Ok(bytes) = serde_json::to_vec(&reply) {
                                let _ = recv_sock.send_to(&bytes, src).await;
                            }
                        } else if pkt.kind == "res" {
                            let key = (pkt.peer_id.clone(), pkt.seq);
                            if let Some(started) = recv_pending.lock().await.remove(&key) {
                                let rtt = started.elapsed().as_secs_f64() * 1000.0;
                                let mut st_map = recv_stats.lock().await;
                                let entry = st_map.entry(pkt.peer_id.clone()).or_insert((0, 0, None));
                                entry.1 += 1;
                                let jitter = entry.2.map(|prev| (rtt - prev).abs()).unwrap_or(0.0);
                                entry.2 = Some(rtt);
                                let loss = if entry.0 > 0 {
                                    let lost = entry.0.saturating_sub(entry.1);
                                    ((lost as f64 / entry.0 as f64) * 100.0).min(100.0)
                                } else {
                                    0.0
                                };
                                drop(st_map);

                                let ping_changed = {
                                    let mut s = recv_state.inner.write().await;
                                    if let Some(peer) = s.peers.get_mut(&pkt.peer_id) {
                                        let new_ping = Some((rtt * 10.0).round() / 10.0);
                                        let new_jitter = Some((jitter * 10.0).round() / 10.0);
                                        let new_loss = (loss * 10.0).round() / 10.0;
                                        let dirty = peer.ping_ms != new_ping
                                            || peer.jitter_ms != new_jitter
                                            || (peer.packet_loss_pct - new_loss).abs() > f64::EPSILON;
                                        peer.ping_ms = new_ping;
                                        peer.jitter_ms = new_jitter;
                                        peer.packet_loss_pct = new_loss;
                                        dirty
                                    } else {
                                        false
                                    }
                                };
                                if ping_changed {
                                    recv_state.emit_ui(UiEvent::StateChanged);
                                }
                            }
                        }
                    }
                }
            }
        });

        let mut seq: u64 = 1;
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        loop {
            interval.tick().await;
            let (my_id, targets): (String, Vec<(String, String)>) = {
                let s = st_ping.inner.read().await;
                (
                    s.peer_id.clone(),
                    s.peers
                        .values()
                        .map(|p| (p.peer_id.clone(), p.ip.clone()))
                        .collect(),
                )
            };

            {
                let mut p_map = pending.lock().await;
                p_map.retain(|_, t| t.elapsed() < Duration::from_secs(6));
            }

            for (peer_id, ip) in targets {
                if let Ok(parsed) = ip.parse::<Ipv4Addr>() {
                    let req = PingPacket {
                        kind: "req".to_string(),
                        peer_id: my_id.clone(),
                        seq,
                        sent_ms: Utc::now().timestamp_millis(),
                    };
                    if let Ok(bytes) = serde_json::to_vec(&req) {
                        let dest = SocketAddr::new(IpAddr::V4(parsed), PING_PORT);
                        pending.lock().await.insert((peer_id.clone(), seq), Instant::now());
                        {
                            let mut st_map = stats.lock().await;
                            let entry = st_map.entry(peer_id).or_insert((0, 0, None));
                            entry.0 += 1;
                        }
                        let _ = sock.send_to(&bytes, dest).await;
                    }
                }
            }
            seq = seq.wrapping_add(1);
        }
    });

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
    let st_relay = state;
    tokio::spawn(async move {
        let relay_ports: [u16; 2] = [4445, 19132];
        for port in relay_ports {
            let st_c = st_relay.clone();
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
