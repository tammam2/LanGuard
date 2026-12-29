use crate::models::{ActiveGameServer, UiEvent};
use crate::state::AppState;
use std::time::Duration;
use tokio::net::TcpStream;

const KNOWN_GAME_PORTS: &[(&str, u16, &str, &[&str])] = &[
    ("Minecraft Java", 25565, "TCP", &["java", "javaw", "minecraft"]),
    ("Terraria", 7777, "TCP", &["terraria"]),
    ("Source / CS2 / GMod", 27015, "TCP", &["cs2", "csgo", "hl2", "gmod", "srcds"]),
    ("Stardew Valley", 24642, "TCP", &["stardew"]),
    ("Factorio", 34197, "TCP", &["factorio"]),
    ("Valheim", 2456, "TCP", &["valheim"]),
    ("Project Zomboid", 16261, "TCP", &["projectzomboid", "zomboid"]),
];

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
