use crate::file_drop::{send_path_to_peer, send_paths_to_peer, send_text_to_peer};
use crate::lan_discovery::{refresh_lobby_now, send_discovery_beacon_once};
use crate::lan_fixer::{
    apply_local_policy, apply_local_policy_now, auto_fix_lan_issues, get_current_ssid,
    refresh_adapters_in_state, restore_network_snapshot, run_lan_health_check,
};
use crate::models::*;
use crate::offline_hotspot::{start_offline_hotspot, stop_offline_hotspot};
use crate::profiles::save_profiles;
use crate::self_share::{start_self_share_server, stop_self_share_server};
use crate::settings::save_settings;
use crate::state::AppState;
use chrono::Utc;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

#[tauri::command]
pub async fn get_app_snapshot(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn refresh_peers(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    refresh_lobby_now(&state).await;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn select_adapter(
    state: State<'_, AppState>,
    interface_index: u32,
) -> Result<AppSnapshot, String> {
    {
        let mut s = state.inner.write().await;
        if let Some(found) = s
            .adapters
            .iter()
            .find(|a| a.interface_index == interface_index)
            .cloned()
        {
            s.selected_adapter_index = Some(found.interface_index);
            s.local_ip = found.ip;
            s.subnet_prefix = found.subnet_prefix;
        } else {
            return Err("Adapter not found. Click Refresh to rescan adapters.".to_string());
        }
    }
    send_discovery_beacon_once(&state).await;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn set_username(state: State<'_, AppState>, username: String) -> Result<(), String> {
    let clean = username.trim().to_string();
    if clean.is_empty() {
        return Err("Username cannot be empty.".to_string());
    }
    let updated_settings = {
        let mut s = state.inner.write().await;
        s.username = clean.clone();
        s.settings.device_name = clean;
        s.settings.clone()
    };
    save_settings(&updated_settings).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSnapshot, String> {
    let mut clean = settings;
    clean.device_name = clean.device_name.trim().to_string();
    if clean.device_name.is_empty() {
        return Err("Device name cannot be empty.".to_string());
    }
    if let Some(ref f) = clean.receive_folder {
        if f.trim().is_empty() {
            clean.receive_folder = None;
        }
    }
    save_settings(&clean).map_err(|e| e.to_string())?;
    {
        let mut s = state.inner.write().await;
        s.username = clean.device_name.clone();
        s.settings = clean;
    }
    send_discovery_beacon_once(&state).await;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn reset_receive_folder(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let updated = {
        let mut s = state.inner.write().await;
        s.settings.receive_folder = None;
        s.settings.clone()
    };
    save_settings(&updated).map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn set_local_data_block(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<AppSnapshot, String> {
    let policy = if enabled {
        InternetPolicy::BlockAll
    } else {
        InternetPolicy::FullInternet
    };
    apply_local_policy_now(&state, policy)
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
) -> Result<AppSnapshot, String> {
    let until = Utc::now().timestamp() + duration_secs.max(5) as i64;
    let policy = match app_path {
        Some(path) if !path.trim().is_empty() => InternetPolicy::AppWhitelist {
            apps: vec![path],
            until_unix: Some(until),
        },
        _ => InternetPolicy::TimedPeek { until_unix: until },
    };
    apply_local_policy(&state, policy)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn emergency_restore_internet(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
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
    }
    let _ = refresh_adapters_in_state(&state).await;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn unblock_game_exe(
    state: State<'_, AppState>,
    exe_path: String,
) -> Result<AppSnapshot, String> {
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
pub async fn fix_lan_issues(state: State<'_, AppState>) -> Result<String, String> {
    auto_fix_lan_issues(&state).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn toggle_broadcast_relay(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<AppSnapshot, String> {
    state.inner.write().await.broadcast_relay_active = enabled;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn start_hotspot(
    state: State<'_, AppState>,
    ssid: String,
    password: String,
    mode: String,
    band: String,
) -> Result<HotspotStatus, String> {
    start_offline_hotspot(&state, ssid, password, mode, band)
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
pub async fn start_self_share(state: State<'_, AppState>) -> Result<SelfShareStatus, String> {
    start_self_share_server(&state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stop_self_share(state: State<'_, AppState>) -> Result<SelfShareStatus, String> {
    stop_self_share_server(&state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_ping_cmd(state: State<'_, AppState>, ip: String) -> Result<(), String> {
    let valid_ip: std::net::Ipv4Addr = ip
        .trim()
        .parse()
        .map_err(|_| "Invalid IPv4 address".to_string())?;
    let source_ip = state.inner.read().await.local_ip.clone();
    let ping_cmd = if source_ip.parse::<std::net::Ipv4Addr>().is_ok() {
        format!("ping -t -S {} {}", source_ip, valid_ip)
    } else {
        format!("ping -t {}", valid_ip)
    };
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "cmd", "/K", &ping_cmd])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    let _ = ping_cmd;
    Ok(())
}

#[tauri::command]
pub async fn pick_file(
    title: Option<String>,
    exe_only: Option<bool>,
) -> Result<Option<String>, String> {
    let dlg_title = title.unwrap_or_else(|| "Select File to Send".to_string());
    let filter_exe = exe_only.unwrap_or(false);
    let picked = tokio::task::spawn_blocking(move || {
        let mut dlg = rfd::FileDialog::new().set_title(&dlg_title);
        if filter_exe {
            dlg = dlg.add_filter("Windows Executable", &["exe"]);
        }
        dlg.pick_file()
            .map(|p| p.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(picked)
}

#[tauri::command]
pub async fn pick_files(title: Option<String>) -> Result<Vec<String>, String> {
    let dlg_title = title.unwrap_or_else(|| "Select Files to Send Over LAN".to_string());
    let picked = tokio::task::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title(&dlg_title)
            .pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect::<Vec<String>>()
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(picked)
}

#[tauri::command]
pub async fn pick_folder(title: Option<String>) -> Result<Option<String>, String> {
    let dlg_title = title.unwrap_or_else(|| "Select Folder".to_string());
    let picked = tokio::task::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title(&dlg_title)
            .pick_folder()
            .map(|p| p.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(picked)
}

#[tauri::command]
pub async fn send_file(
    state: State<'_, AppState>,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    file_path: String,
) -> Result<FileTransferProgress, String> {
    send_path_to_peer(state.inner().clone(), app, peer_ip, peer_name, file_path)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_files(
    state: State<'_, AppState>,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    file_paths: Vec<String>,
) -> Result<Vec<FileTransferProgress>, String> {
    send_paths_to_peer(state.inner().clone(), app, peer_ip, peer_name, file_paths)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_text(
    state: State<'_, AppState>,
    app: AppHandle,
    peer_ip: String,
    peer_name: String,
    text: String,
) -> Result<FileTransferProgress, String> {
    send_text_to_peer(state.inner().clone(), app, peer_ip, peer_name, text)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cancel_transfer(
    state: State<'_, AppState>,
    transfer_id: String,
) -> Result<(), String> {
    if let Some(flag) = state.cancel_flags.lock().await.get(&transfer_id) {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub async fn clear_transfer_history(
    state: State<'_, AppState>,
) -> Result<Vec<FileTransferProgress>, String> {
    let mut s = state.inner.write().await;
    s.transfers.retain(|t| {
        t.status == "transferring" || t.status == "connecting" || t.status == "waiting_approval"
    });
    Ok(s.transfers.clone())
}

#[tauri::command]
pub async fn respond_incoming_transfer(
    state: State<'_, AppState>,
    app: AppHandle,
    transfer_id: String,
    accept: bool,
    trust_sender: Option<bool>,
) -> Result<AppSnapshot, String> {
    if accept && trust_sender.unwrap_or(false) {
        let sender_ip = {
            let s = state.inner.read().await;
            s.pending_incoming
                .iter()
                .find(|p| p.transfer_id == transfer_id)
                .map(|p| p.sender_ip.clone())
        };
        if let Some(ip) = sender_ip {
            let exp = Utc::now().timestamp() + 300; // 5 minutes auto-accept
            state.auto_accept_ips.lock().await.insert(ip, exp);
        }
    }
    if let Some(tx) = state.pending_approvals.lock().await.remove(&transfer_id) {
        let _ = tx.send(accept);
    }
    state
        .inner
        .write()
        .await
        .pending_incoming
        .retain(|p| p.transfer_id != transfer_id);
    crate::file_drop::close_incoming_popup_if_empty(state.inner(), &app).await;
    let _ = app.emit("incoming-transfer-updated", ());
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn get_transfers(state: State<'_, AppState>) -> Result<Vec<FileTransferProgress>, String> {
    Ok(state.inner.read().await.transfers.clone())
}

#[tauri::command]
pub async fn open_drops_folder(state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.effective_drops_dir().await;
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    }
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn open_file_path(path: String) -> Result<(), String> {
    let clean = path.trim().to_string();
    if clean.is_empty() {
        return Err("Empty path".to_string());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&clean)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    let _ = clean;
    Ok(())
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


#[tauri::command]
pub async fn paste_clipboard_files() -> Result<Vec<String>, String> {
    Ok(crate::win_drop::read_clipboard_files())
}

#[tauri::command]
pub async fn relaunch_as_admin(app: AppHandle) -> Result<(), String> {
    crate::win_drop::relaunch_as_admin()?;
    app.exit(0);
    Ok(())
}
