use crate::file_drop::{drops_directory, send_file_to_peer};
use crate::lan_fixer::{
    auto_fix_lan_issues, get_current_ssid, restore_network_snapshot, run_lan_health_check,
};
use crate::models::*;
use crate::offline_hotspot::{start_offline_hotspot, stop_offline_hotspot};
use crate::profiles::save_profiles;
use crate::room_control::{
    apply_local_policy, join_host_room, kick_peer_from_room, push_policy_to_peer,
    send_access_request_to_host, ControlMsg,
};
use crate::state::AppState;
use chrono::Utc;
use tauri::{AppHandle, State};
use uuid::Uuid;

#[tauri::command]
pub async fn get_room_snapshot(state: State<'_, AppState>) -> Result<RoomSnapshot, String> {
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn set_username(state: State<'_, AppState>, username: String) -> Result<(), String> {
    let clean = username.trim().to_string();
    if clean.is_empty() {
        return Err("Username cannot be empty.".to_string());
    }
    state.inner.write().await.username = clean;
    Ok(())
}

#[tauri::command]
pub async fn set_local_data_block(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<RoomSnapshot, String> {
    let policy = if enabled {
        InternetPolicy::BlockAll
    } else {
        InternetPolicy::FullInternet
    };
    apply_local_policy(&state, policy)
        .await
        .map_err(|e| e.to_string())?;

    if enabled {
        let ssid = get_current_ssid().await;
        let mut s = state.inner.write().await;
        s.locked_ssid = ssid.clone();
        s.traffic.locked_ssid = ssid;
    } else {
        let mut s = state.inner.write().await;
        s.locked_ssid = None;
        s.traffic.locked_ssid = None;
    }
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn trigger_local_auth_peek(
    state: State<'_, AppState>,
    duration_secs: u64,
    app_path: Option<String>,
) -> Result<RoomSnapshot, String> {
    let until = Utc::now().timestamp() + duration_secs.max(5) as i64;
    let policy = match app_path {
        Some(path) if !path.trim().is_empty() => InternetPolicy::AppWhitelist {
            apps: vec![path],
            until_unix: Some(until),
            max_mb: None,
        },
        _ => InternetPolicy::TimedPeek {
            until_unix: until,
            max_mb: None,
        },
    };
    apply_local_policy(&state, policy)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn emergency_restore_internet(state: State<'_, AppState>) -> Result<RoomSnapshot, String> {
    {
        let mut wfp = state.wfp.lock().await;
        let _ = wfp.disable_lan_only_block();
    }
    let _ = restore_network_snapshot().await;
    {
        let mut s = state.inner.write().await;
        s.policy = InternetPolicy::FullInternet;
        s.data_blocker_active = false;
        s.traffic.data_blocker_active = false;
        s.locked_ssid = None;
        s.traffic.locked_ssid = None;
        s.role = RoomRole::Standalone;
        s.room_name = None;
        s.host_ip = None;
        s.host_outbound_tx = None;
    }
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn start_host_room(
    state: State<'_, AppState>,
    room_name: String,
    pin: String,
    block_host_internet: bool,
) -> Result<RoomSnapshot, String> {
    let clean_name = if room_name.trim().is_empty() {
        "LanGuard Arena".to_string()
    } else {
        room_name.trim().to_string()
    };
    let clean_pin = if pin.trim().len() < 4 {
        format!("{:04}", (Utc::now().timestamp_millis() % 9000 + 1000))
    } else {
        pin.trim().chars().take(6).collect()
    };

    {
        let mut s = state.inner.write().await;
        s.role = RoomRole::Host;
        s.room_name = Some(clean_name);
        s.room_pin = Some(clean_pin);
        s.host_ip = Some(s.local_ip.clone());
    }

    if block_host_internet {
        apply_local_policy(&state, InternetPolicy::BlockAll)
            .await
            .map_err(|e| e.to_string())?;
        let ssid = get_current_ssid().await;
        let mut s = state.inner.write().await;
        s.locked_ssid = ssid.clone();
        s.traffic.locked_ssid = ssid;
    }

    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn join_room(
    state: State<'_, AppState>,
    app: AppHandle,
    host_ip: String,
    pin: String,
) -> Result<RoomSnapshot, String> {
    join_host_room(state.inner().clone(), app, host_ip, pin)
        .await
        .map_err(|e| e.to_string())?;
    let ssid = get_current_ssid().await;
    {
        let mut s = state.inner.write().await;
        s.locked_ssid = ssid.clone();
        s.traffic.locked_ssid = ssid;
    }
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn leave_room(state: State<'_, AppState>) -> Result<RoomSnapshot, String> {
    emergency_restore_internet(state).await
}

#[tauri::command]
pub async fn host_set_peer_policy(
    state: State<'_, AppState>,
    peer_id: String,
    mode: String,
    duration_secs: Option<u64>,
    app_path: Option<String>,
    max_mb: Option<u64>,
) -> Result<RoomSnapshot, String> {
    let until = Utc::now().timestamp() + duration_secs.unwrap_or(60) as i64;
    let policy = match mode.as_str() {
        "block_all" => InternetPolicy::BlockAll,
        "full_internet" => InternetPolicy::FullInternet,
        "timed_peek" => InternetPolicy::TimedPeek {
            until_unix: until,
            max_mb,
        },
        "app_whitelist" => {
            let apps = app_path.map(|p| vec![p]).unwrap_or_default();
            InternetPolicy::AppWhitelist {
                apps,
                until_unix: duration_secs.map(|d| Utc::now().timestamp() + d as i64),
                max_mb,
            }
        }
        _ => return Err("Unsupported policy mode".to_string()),
    };

    push_policy_to_peer(&state, &peer_id, policy)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn host_respond_request(
    state: State<'_, AppState>,
    request_id: String,
    approved: bool,
    app_only: bool,
    duration_secs: u64,
    max_mb: Option<u64>,
) -> Result<RoomSnapshot, String> {
    let req_opt = {
        let mut s = state.inner.write().await;
        let found = s.pending_requests.iter_mut().find(|r| r.id == request_id);
        if let Some(r) = found {
            r.status = if approved {
                "approved".to_string()
            } else {
                "denied".to_string()
            };
            Some(r.clone())
        } else {
            None
        }
    };

    let Some(req) = req_opt else {
        return Err("Request not found".to_string());
    };

    let policy = if approved {
        let until = Utc::now().timestamp() + duration_secs.max(10) as i64;
        if app_only {
            if let Some(path) = req.app_path.clone() {
                Some(InternetPolicy::AppWhitelist {
                    apps: vec![path],
                    until_unix: Some(until),
                    max_mb,
                })
            } else {
                Some(InternetPolicy::TimedPeek {
                    until_unix: until,
                    max_mb,
                })
            }
        } else {
            Some(InternetPolicy::TimedPeek {
                until_unix: until,
                max_mb,
            })
        }
    } else {
        None
    };

    let decision = ControlMsg::AccessDecision {
        request_id: req.id.clone(),
        approved,
        policy: policy.clone(),
        note: if approved {
            format!("Approved by Host for {}s", duration_secs)
        } else {
            "Denied by Host".to_string()
        },
    };
    let payload = serde_json::to_string(&decision).map_err(|e| e.to_string())?;

    {
        let mut s = state.inner.write().await;
        if let Some(tx) = s.client_policy_txs.get(&req.peer_id) {
            let _ = tx.send(payload);
        }
        if let (true, Some(p)) = (approved, policy) {
            if let Some(peer) = s.peers.get_mut(&req.peer_id) {
                peer.policy = p;
            }
        }
        s.pending_requests.retain(|r| r.status == "pending");
    }

    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn host_kick_peer(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<RoomSnapshot, String> {
    kick_peer_from_room(&state, &peer_id, "Removed by Host".to_string())
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn client_request_access(
    state: State<'_, AppState>,
    app_name: Option<String>,
    app_path: Option<String>,
    duration_secs: u64,
    max_mb: Option<u64>,
    reason: String,
) -> Result<String, String> {
    send_access_request_to_host(&state, app_name, app_path, duration_secs, max_mb, reason)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn unblock_game_exe(
    state: State<'_, AppState>,
    exe_path: String,
) -> Result<RoomSnapshot, String> {
    let clean = exe_path.trim().to_string();
    if clean.is_empty() {
        return Err("Provide a valid game .exe path.".to_string());
    }
    {
        let mut wfp = state.wfp.lock().await;
        wfp.unblock_game_lan_ephemeral(&clean)
            .map_err(|e| e.to_string())?;
    }
    {
        let mut s = state.inner.write().await;
        if !s
            .unblocked_exes
            .iter()
            .any(|e| e.eq_ignore_ascii_case(&clean))
        {
            s.unblocked_exes.push(clean.clone());
        }
        for prof in &mut s.profiles {
            if prof.exe_path.eq_ignore_ascii_case(&clean) {
                prof.unblocked_in_session = true;
            }
        }
    }
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn run_health_check(state: State<'_, AppState>) -> Result<LanHealthReport, String> {
    run_lan_health_check(&state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fix_lan_issues() -> Result<String, String> {
    auto_fix_lan_issues().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn toggle_broadcast_relay(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<RoomSnapshot, String> {
    state.inner.write().await.broadcast_relay_active = enabled;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn start_hotspot(
    state: State<'_, AppState>,
    ssid: String,
    password: String,
) -> Result<HotspotStatus, String> {
    start_offline_hotspot(&state, ssid, password)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stop_hotspot(state: State<'_, AppState>) -> Result<HotspotStatus, String> {
    stop_offline_hotspot(&state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_ping_cmd(ip: String) -> Result<(), String> {
    let valid_ip: std::net::Ipv4Addr = ip
        .trim()
        .parse()
        .map_err(|_| "Invalid IPv4 address".to_string())?;
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "cmd", "/K", &format!("ping -t {}", valid_ip)])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    let _ = valid_ip;
    Ok(())
}

#[tauri::command]
pub async fn send_file(
    state: State<'_, AppState>,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    file_path: String,
) -> Result<FileTransferProgress, String> {
    send_file_to_peer(state.inner().clone(), app, peer_ip, peer_name, file_path)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_transfers(state: State<'_, AppState>) -> Result<Vec<FileTransferProgress>, String> {
    Ok(state.inner.read().await.transfers.clone())
}

#[tauri::command]
pub async fn open_drops_folder() -> Result<String, String> {
    let dir = drops_directory();
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    }
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn get_profiles(state: State<'_, AppState>) -> Result<Vec<GameProfile>, String> {
    Ok(state.inner.read().await.profiles.clone())
}

#[tauri::command]
pub async fn save_game_profile(
    state: State<'_, AppState>,
    name: String,
    exe_path: String,
    lan_ports: Vec<u16>,
    needs_auth_peek: bool,
    auth_launcher: Option<String>,
) -> Result<Vec<GameProfile>, String> {
    let profile = GameProfile {
        id: Uuid::new_v4().to_string(),
        name,
        exe_path,
        lan_ports,
        needs_auth_peek,
        auth_launcher,
        unblocked_in_session: false,
    };
    let mut s = state.inner.write().await;
    s.profiles.push(profile);
    save_profiles(&s.profiles).map_err(|e| e.to_string())?;
    Ok(s.profiles.clone())
}

#[tauri::command]
pub async fn delete_game_profile(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<GameProfile>, String> {
    let mut s = state.inner.write().await;
    s.profiles.retain(|p| p.id != id);
    save_profiles(&s.profiles).map_err(|e| e.to_string())?;
    Ok(s.profiles.clone())
}
