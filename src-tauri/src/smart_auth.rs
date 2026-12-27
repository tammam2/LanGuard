use crate::models::{BlockedAppEvent, UiEvent};
use crate::state::AppState;
use chrono::Utc;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use sysinfo::{Networks, System};
use uuid::Uuid;

const KNOWN_LAUNCHERS: &[(&str, &str)] = &[
    ("steam.exe", "Steam Client Auth"),
    ("steamwebhelper.exe", "Steam Web Helper"),
    ("epicgameslauncher.exe", "Epic Games Launcher"),
    ("eadesktop.exe", "EA App Launcher"),
    ("minecraftlauncher.exe", "Minecraft Launcher"),
    ("xboxpcapp.exe", "Xbox PC Auth"),
    ("upc.exe", "Ubisoft Connect"),
    ("battle.net.exe", "Battle.net Launcher"),
    ("riotclientservices.exe", "Riot Client Auth"),
    ("launcher.exe", "Rockstar / Game Launcher"),
    ("discord.exe", "Discord Voice/Auth"),
];

pub fn identify_known_launcher(exe_name: &str) -> Option<&'static str> {
    let lower = exe_name.to_lowercase();
    for (bin, label) in KNOWN_LAUNCHERS {
        if lower == *bin {
            return Some(label);
        }
    }
    None
}

fn is_virtual_iface_name(name: &str) -> bool {
    let l = name.to_lowercase();
    l.contains("loopback")
        || l.contains("vethernet")
        || l.contains("wsl")
        || l.contains("radmin")
        || l.contains("proton")
        || l.contains("wireguard")
        || l.contains("tailscale")
        || l.contains("zerotier")
        || l.contains("hamachi")
        || l.contains("vmware")
        || l.contains("virtualbox")
        || l.contains("hyper-v")
        || l.contains("local area connection*")
        || l.contains("teredo")
        || l.contains("isatap")
}

/// Pure-Rust background monitor:
/// 1. Tracks REAL Download (RX) & Upload (TX) bytes/sec on the selected physical adapter
///    (excluding virtual/VPN/loopback adapters) + active LanGuard Drop throughput.
/// 2. Detects running game launchers that may need a Smart Auth Peek while Data Blocker is active.
pub fn spawn_smart_auth_and_traffic_monitor(state: AppState) {
    tokio::spawn(async move {
        let mut networks = Networks::new_with_refreshed_list();
        let mut sys = System::new_all();
        let mut prompted_launchers: HashSet<String> = HashSet::new();
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        let mut last_tick = Instant::now();
        let mut tick_count: u64 = 0;

        loop {
            interval.tick().await;
            let now_inst = Instant::now();
            let elapsed_secs = now_inst.duration_since(last_tick).as_secs_f64().max(0.25);
            last_tick = now_inst;
            tick_count = tick_count.wrapping_add(1);

            networks.refresh();
            if tick_count % 15 == 0 {
                networks.refresh_list();
            }

            // Pick the selected physical adapter name from AppState
            let (selected_name, blocking, active_drop_bps) = {
                let s = state.inner.read().await;
                let sel = s
                    .selected_adapter_index
                    .and_then(|idx| s.adapters.iter().find(|a| a.interface_index == idx))
                    .or_else(|| s.adapters.iter().find(|a| !a.is_virtual))
                    .map(|a| a.name.clone());
                let drop_bps: u64 = s
                    .transfers
                    .iter()
                    .filter(|t| {
                        !t.paused && (t.status == "sending" || t.status == "receiving")
                    })
                    .map(|t| t.speed_bps)
                    .sum();
                (sel, s.data_blocker_active, drop_bps)
            };

            let mut rx_delta: u64 = 0;
            let mut tx_delta: u64 = 0;
            let mut matched_iface: Option<String> = None;

            if let Some(ref target) = selected_name {
                let target_lower = target.to_lowercase();
                for (iface, data) in &networks {
                    if iface.to_lowercase() == target_lower {
                        rx_delta = data.received();
                        tx_delta = data.transmitted();
                        matched_iface = Some(iface.clone());
                        break;
                    }
                }
            }

            // Fallback: sum only real physical non-virtual adapters
            if matched_iface.is_none() {
                for (iface, data) in &networks {
                    if !is_virtual_iface_name(iface) {
                        rx_delta = rx_delta.saturating_add(data.received());
                        tx_delta = tx_delta.saturating_add(data.transmitted());
                        if matched_iface.is_none() {
                            matched_iface = Some(iface.clone());
                        }
                    }
                }
            }

            let rx_bps = (rx_delta as f64 / elapsed_secs).round() as u64;
            let tx_bps = (tx_delta as f64 / elapsed_secs).round() as u64;
            let total_bps = rx_bps.saturating_add(tx_bps);

            let traffic_changed = {
                let mut s = state.inner.write().await;
                let next_iface = matched_iface.or(selected_name);
                let dirty = s.traffic.rx_bytes_per_sec != rx_bps
                    || s.traffic.tx_bytes_per_sec != tx_bps
                    || s.traffic.active_transfer_bps != active_drop_bps
                    || s.traffic.monitored_adapter != next_iface
                    || s.traffic.data_blocker_active != blocking;
                s.traffic.rx_bytes_per_sec = rx_bps;
                s.traffic.tx_bytes_per_sec = tx_bps;
                s.traffic.active_transfer_bps = active_drop_bps;
                s.traffic.monitored_adapter = next_iface;
                if blocking {
                    s.traffic.lan_bytes_per_sec = total_bps;
                    s.traffic.internet_bytes_per_sec = 0;
                    s.traffic.total_lan_bytes = s
                        .traffic
                        .total_lan_bytes
                        .saturating_add(rx_delta.saturating_add(tx_delta));
                } else {
                    s.traffic.lan_bytes_per_sec = active_drop_bps;
                    s.traffic.internet_bytes_per_sec = total_bps.saturating_sub(active_drop_bps);
                }
                s.traffic.data_blocker_active = blocking;
                dirty
            };
            if traffic_changed {
                state.emit_ui(UiEvent::StateChanged);
            }

            // Check launchers every 2 seconds when Data Blocker is active
            if !blocking {
                prompted_launchers.clear();
                continue;
            }
            if tick_count % 2 != 0 {
                continue;
            }

            sys.refresh_processes(sysinfo::ProcessesToUpdate::All);
            let now = Utc::now().timestamp();
            for proc in sys.processes().values() {
                let name = proc.name().to_string_lossy().to_string();
                if let Some(label) = identify_known_launcher(&name) {
                    let path_str = proc
                        .exe()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| name.clone());
                    let key = path_str.to_lowercase();

                    let mut emit_prompt = false;
                    let event_snapshot = {
                        let mut s = state.inner.write().await;
                        let snapshot = {
                            let entry = s.blocked_apps.entry(key.clone()).or_insert_with(|| BlockedAppEvent {
                                id: Uuid::new_v4().to_string(),
                                app_name: name.clone(),
                                app_path: path_str.clone(),
                                is_known_launcher: true,
                                launcher_label: Some(label.to_string()),
                                blocked_count: 1,
                                last_seen_unix: now,
                            });
                            entry.blocked_count += 1;
                            entry.last_seen_unix = now;
                            entry.clone()
                        };
                        s.traffic.total_blocked_attempts += 1;
                        if !prompted_launchers.contains(&key) {
                            prompted_launchers.insert(key);
                            emit_prompt = true;
                        }
                        snapshot
                    };

                    if emit_prompt {
                        state.emit_ui(UiEvent::SmartAuthDetected(event_snapshot));
                    }
                    state.emit_ui(UiEvent::StateChanged);
                }
            }
        }
    });
}
