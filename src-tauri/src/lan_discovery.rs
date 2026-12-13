use crate::models::{ActiveGameServer, InternetPolicy, PeerInfo, RoomRole};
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
    role: RoomRole,
    room_name: Option<String>,
    data_blocked: bool,
    policy: InternetPolicy,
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

const KNOWN_GAME_PORTS: &[(&str, u16, &str)] = &[
    ("Minecraft Java", 25565, "TCP"),
    ("Terraria", 7777, "TCP"),
    ("Source / CS2 / GMod", 27015, "TCP"),
    ("Stardew Valley", 24642, "TCP"),
    ("Factorio", 34197, "TCP"),
    ("Valheim", 2456, "TCP"),
    ("Project Zomboid", 16261, "TCP"),
    ("Minecraft Bedrock", 19132, "UDP"),
    ("Unreal / Satisfactory", 7777, "UDP"),
];

fn create_reusable_udp(port: u16) -> anyhow::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    let addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port);
    socket.bind(&addr.into())?;
    let std_sock: std::net::UdpSocket = socket.into();
    Ok(UdpSocket::from_std(std_sock)?)
}

pub fn spawn_discovery_and_ping(state: AppState) {
    // 1. UDP Discovery Broadcaster + Listener
    let st_disc = state.clone();
    tokio::spawn(async move {
        let sock = match create_reusable_udp(DISCOVERY_PORT) {
            Ok(s) => std::sync::Arc::new(s),
            Err(_) => return,
        };

        // Receiver loop
        let recv_sock = sock.clone();
        let recv_state = st_disc.clone();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 8192];
            loop {
                if let Ok((len, src)) = recv_sock.recv_from(&mut buf).await {
                    if let Ok(beacon) = serde_json::from_slice::<DiscoveryBeacon>(&buf[..len]) {
                        let mut s = recv_state.inner.write().await;
                        if beacon.peer_id == s.peer_id {
                            continue;
                        }
                        let ip = src.ip().to_string();
                        let now = Utc::now().timestamp();
                        let entry = s.peers.entry(beacon.peer_id.clone()).or_insert_with(|| PeerInfo {
                            peer_id: beacon.peer_id.clone(),
                            username: beacon.username.clone(),
                            hostname: beacon.hostname.clone(),
                            ip: ip.clone(),
                            role: beacon.role.clone(),
                            room_name: beacon.room_name.clone(),
                            ping_ms: None,
                            jitter_ms: None,
                            packet_loss_pct: 0.0,
                            data_blocked: beacon.data_blocked,
                            policy: beacon.policy.clone(),
                            active_games: beacon.active_games.clone(),
                            last_seen_unix: now,
                            connected_to_host: false,
                        });
                        entry.username = beacon.username;
                        entry.hostname = beacon.hostname;
                        entry.ip = ip;
                        entry.role = beacon.role;
                        entry.room_name = beacon.room_name;
                        entry.data_blocked = beacon.data_blocked;
                        entry.policy = beacon.policy;
                        entry.active_games = beacon.active_games;
                        entry.last_seen_unix = now;
                    }
                }
            }
        });

        // Broadcaster + Stale Peer Pruner
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        loop {
            interval.tick().await;
            let beacon = {
                let mut s = st_disc.inner.write().await;
                if let Ok(ip) = local_ip_address::local_ip() {
                    s.local_ip = ip.to_string();
                }
                let now = Utc::now().timestamp();
                s.peers.retain(|_, p| now - p.last_seen_unix < 12 || p.connected_to_host);
                DiscoveryBeacon {
                    peer_id: s.peer_id.clone(),
                    username: s.username.clone(),
                    hostname: s.hostname.clone(),
                    role: s.role.clone(),
                    room_name: s.room_name.clone(),
                    data_blocked: s.data_blocker_active,
                    policy: s.policy.clone(),
                    active_games: s.active_games.clone(),
                    version: "1.0.0".to_string(),
                }
            };

            if let Ok(payload) = serde_json::to_vec(&beacon) {
                let broadcast_addr: SocketAddr =
                    SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), DISCOVERY_PORT);
                let _ = sock.send_to(&payload, broadcast_addr).await;
            }
        }
    });

    // 2. App-Level UDP Ping Responder & Prober (bypasses Windows ICMP blocks)
    let st_ping = state.clone();
    tokio::spawn(async move {
        let sock = match create_reusable_udp(PING_PORT) {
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

                                let mut s = recv_state.inner.write().await;
                                if let Some(peer) = s.peers.get_mut(&pkt.peer_id) {
                                    peer.ping_ms = Some((rtt * 10.0).round() / 10.0);
                                    peer.jitter_ms = Some((jitter * 10.0).round() / 10.0);
                                    peer.packet_loss_pct = (loss * 10.0).round() / 10.0;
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

            // Prune old timed-out pings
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

    // 3. Active Local Game Server Scanner (every 6 seconds)
    let st_scan = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(6));
        loop {
            interval.tick().await;
            let local_ip = st_scan.inner.read().await.local_ip.clone();
            let mut found = Vec::new();
            for (name, port, proto) in KNOWN_GAME_PORTS {
                if *proto == "TCP" {
                    let addr = format!("127.0.0.1:{}", port);
                    if tokio::time::timeout(Duration::from_millis(120), TcpStream::connect(&addr))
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
            st_scan.inner.write().await.active_games = found;
        }
    });

    // 4. LAN Broadcast Relay (forwards common game LAN beacons when enabled)
    let st_relay = state;
    tokio::spawn(async move {
        // Relay Minecraft LAN (4445) & Source/Terraria/Generic beacons
        let relay_ports: [u16; 2] = [4445, 19132];
        for port in relay_ports {
            let st_c = st_relay.clone();
            tokio::spawn(async move {
                let sock = match create_reusable_udp(port) {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let mut buf = vec![0u8; 2048];
                loop {
                    if let Ok((len, src)) = sock.recv_from(&mut buf).await {
                        let enabled = st_c.inner.read().await.broadcast_relay_active;
                        if !enabled {
                            continue;
                        }
                        let my_ip = st_c.inner.read().await.local_ip.clone();
                        if src.ip().to_string() == my_ip {
                            continue;
                        }
                        let bcast = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), port);
                        let _ = sock.send_to(&buf[..len], bcast).await;
                    }
                }
            });
        }
    });
}
