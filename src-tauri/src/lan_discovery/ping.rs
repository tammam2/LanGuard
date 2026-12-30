use super::{create_reusable_udp, PING_PORT};
use crate::lan_fixer::refresh_adapters_in_state;
use crate::models::UiEvent;
use crate::state::AppState;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

#[derive(Debug, Serialize, Deserialize)]
struct PingPacket {
    kind: String, // "req" | "res"
    peer_id: String,
    seq: u64,
    sent_ms: i64,
}

#[derive(Default)]
struct PingStat {
    sent: u64,
    received: u64,
    last_rtt: Option<f64>,
}

fn round_tenth(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

/// App-Level UDP Ping Responder & Prober (bypasses Windows ICMP blocks & VPNs).
/// Auto-rebinds every 1.5s on transient socket/Wi-Fi errors.
pub(super) fn spawn_ping_task(state: AppState) {
    tokio::spawn(async move {
        let mut seq: u64 = 1;
        loop {
            let sock = match create_reusable_udp(Ipv4Addr::UNSPECIFIED, PING_PORT) {
                Ok(s) => Arc::new(s),
                Err(_) => {
                    let _ = refresh_adapters_in_state(&state).await;
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    continue;
                }
            };

            let pending: Arc<Mutex<HashMap<(String, u64), Instant>>> =
                Arc::new(Mutex::new(HashMap::new()));
            let stats: Arc<Mutex<HashMap<String, PingStat>>> =
                Arc::new(Mutex::new(HashMap::new()));

            let recv_sock = sock.clone();
            let recv_pending = pending.clone();
            let recv_stats = stats.clone();
            let recv_state = state.clone();
            let recv_handle = tokio::spawn(async move {
                let mut buf = vec![0u8; 2048];
                loop {
                    let Ok((len, src)) = recv_sock.recv_from(&mut buf).await else {
                        break;
                    };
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
                                let (jitter, loss) = {
                                    let mut st_map = recv_stats.lock().await;
                                    let entry = st_map.entry(pkt.peer_id.clone()).or_default();
                                    entry.received += 1;
                                    let jitter =
                                        entry.last_rtt.map(|prev| (rtt - prev).abs()).unwrap_or(0.0);
                                    entry.last_rtt = Some(rtt);
                                    let loss = if entry.sent > 0 {
                                        let lost = entry.sent.saturating_sub(entry.received);
                                        ((lost as f64 / entry.sent as f64) * 100.0).min(100.0)
                                    } else {
                                        0.0
                                    };
                                    (jitter, loss)
                                };

                                let ping_changed = {
                                    let mut s = recv_state.inner.write().await;
                                    if let Some(peer) = s.peers.get_mut(&pkt.peer_id) {
                                        let new_ping = Some(round_tenth(rtt));
                                        let new_jitter = Some(round_tenth(jitter));
                                        let new_loss = round_tenth(loss);
                                        let dirty = peer.ping_ms != new_ping
                                            || peer.jitter_ms != new_jitter
                                            || (peer.packet_loss_pct - new_loss).abs()
                                                > f64::EPSILON;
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
            });

            let mut interval = tokio::time::interval(Duration::from_secs(2));
            loop {
                interval.tick().await;
                if recv_handle.is_finished() {
                    break;
                }
                let (my_id, targets): (String, Vec<(String, String)>) = {
                    let s = state.inner.read().await;
                    (
                        s.peer_id.clone(),
                        s.peers
                            .values()
                            .map(|p| (p.peer_id.clone(), p.ip.clone()))
                            .collect(),
                    )
                };

                pending
                    .lock()
                    .await
                    .retain(|_, t| t.elapsed() < Duration::from_secs(6));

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
                            pending
                                .lock()
                                .await
                                .insert((peer_id.clone(), seq), Instant::now());
                            stats.lock().await.entry(peer_id).or_default().sent += 1;
                            let _ = sock.send_to(&bytes, dest).await;
                        }
                    }
                }
                seq = seq.wrapping_add(1);
            }

            recv_handle.abort();
            let _ = refresh_adapters_in_state(&state).await;
            tokio::time::sleep(Duration::from_millis(1500)).await;
        }
    });
}
