use crate::models::BlockedAppEvent;
use crate::state::AppState;
use chrono::Utc;
use std::collections::HashSet;
use std::time::Duration;
use sysinfo::{Networks, System};
use tauri::{AppHandle, Emitter};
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

/// Background monitor that:
/// 1. Tracks live network bytes/sec for the Data-Saved bar.
/// 2. Watches for running known game launchers & Windows WFP drop events (Event ID 5157)
///    when the Data Blocker is active, emitting Smart Auth detection prompts.
pub fn spawn_smart_auth_and_traffic_monitor(state: AppState, app: AppHandle) {
    tokio::spawn(async move {
        let mut networks = Networks::new_with_refreshed_list();
        let mut sys = System::new_all();
        let mut prompted_launchers: HashSet<String> = HashSet::new();
        let mut interval = tokio::time::interval(Duration::from_secs(2));

        loop {
            interval.tick().await;
            networks.refresh();

            let mut delta_bytes: u64 = 0;
            for (_iface, data) in &networks {
                delta_bytes = delta_bytes.saturating_add(data.received());
                delta_bytes = delta_bytes.saturating_add(data.transmitted());
            }
            let bytes_per_sec = delta_bytes / 2;

            let blocking = state.inner.read().await.data_blocker_active;
            {
                let mut s = state.inner.write().await;
                if blocking {
                    s.traffic.lan_bytes_per_sec = bytes_per_sec;
                    s.traffic.internet_bytes_per_sec = 0;
                    s.traffic.total_lan_bytes = s.traffic.total_lan_bytes.saturating_add(delta_bytes);
                } else {
                    s.traffic.lan_bytes_per_sec = bytes_per_sec / 2;
                    s.traffic.internet_bytes_per_sec = bytes_per_sec / 2;
                }
                s.traffic.data_blocker_active = blocking;
            }

            if !blocking {
                prompted_launchers.clear();
                continue;
            }

            // Detect running launchers that may need a Smart Auth Peek while blocked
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
                        let _ = app.emit("smart-auth-detected", event_snapshot);
                    }
                }
            }

            // Also poll Windows Security Log 5157 (WFP Drop) if auditing is enabled
            #[cfg(windows)]
            {
                if let Some(dropped_paths) = poll_recent_wfp_drops().await {
                    let mut s = state.inner.write().await;
                    for path_str in dropped_paths {
                        let app_name = std::path::Path::new(&path_str)
                            .file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or_else(|| path_str.clone());
                        let label = identify_known_launcher(&app_name);
                        let key = path_str.to_lowercase();
                        {
                            let entry = s.blocked_apps.entry(key).or_insert_with(|| BlockedAppEvent {
                                id: Uuid::new_v4().to_string(),
                                app_name,
                                app_path: path_str.clone(),
                                is_known_launcher: label.is_some(),
                                launcher_label: label.map(|l| l.to_string()),
                                blocked_count: 0,
                                last_seen_unix: now,
                            });
                            entry.blocked_count += 1;
                            entry.last_seen_unix = now;
                        }
                        s.traffic.total_blocked_attempts += 1;
                    }
                }
            }
        }
    });
}

#[cfg(windows)]
async fn poll_recent_wfp_drops() -> Option<Vec<String>> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let script = r#"
$since = (Get-Date).AddSeconds(-3)
Get-WinEvent -FilterHashtable @{LogName='Security'; Id=5157; StartTime=$since} -MaxEvents 10 -ErrorAction SilentlyContinue |
ForEach-Object {
  $xml = [xml]$_.ToXml()
  ($xml.Event.EventData.Data | Where-Object { $_.Name -eq 'Application' }).'#text'
}
"#;

    let out = tokio::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await
        .ok()?;

    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let paths: Vec<String> = text
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if paths.is_empty() {
        None
    } else {
        Some(paths)
    }
}
