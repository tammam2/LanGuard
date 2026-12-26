use crate::file_drop;
use crate::lan_discovery;
use crate::lan_fixer;
use crate::models::{AppSettings, GameProfile, InternetPolicy, UiEvent};
use crate::offline_hotspot;
use crate::profiles;
use crate::self_share;
use crate::settings;
use crate::state::AppState;
use anyhow::Result;
use chrono::Utc;
use uuid::Uuid;

pub async fn select_adapter(state: &AppState, interface_index: u32) -> Result<()> {
    {
        let mut s = state.inner.write().await;
        if let Some(a) = s
            .adapters
            .iter()
            .find(|a| a.interface_index == interface_index)
            .cloned()
        {
            s.selected_adapter_index = Some(a.interface_index);
            s.local_ip = a.ip;
            s.subnet_prefix = a.subnet_prefix;
        }
    }
    lan_discovery::refresh_lobby_now(state).await;
    state.emit_ui(UiEvent::StateChanged);
    Ok(())
}

pub async fn update_settings(state: &AppState, mut new_settings: AppSettings) -> Result<()> {
    let trimmed_name = new_settings.device_name.trim().to_string();
    if !trimmed_name.is_empty() {
        new_settings.device_name = trimmed_name;
    }
    if let Some(ref f) = new_settings.receive_folder {
        if f.trim().is_empty() {
            new_settings.receive_folder = None;
        }
    }
    settings::save_settings(&new_settings)?;
    {
        let mut s = state.inner.write().await;
        s.username = new_settings.device_name.clone();
        s.settings = new_settings;
    }
    state.emit_ui(UiEvent::StateChanged);
    Ok(())
}

pub async fn set_local_data_block(state: &AppState, enabled: bool) -> Result<()> {
    let policy = if enabled {
        InternetPolicy::BlockAll
    } else {
        InternetPolicy::FullInternet
    };
    lan_fixer::apply_local_policy_now(state, policy).await
}

pub async fn trigger_local_auth_peek(state: &AppState, duration_secs: u64) -> Result<()> {
    let secs = duration_secs.clamp(5, 300);
    let until = Utc::now().timestamp() + secs as i64;
    lan_fixer::apply_local_policy_now(state, InternetPolicy::TimedPeek { until_unix: until }).await
}

pub async fn emergency_restore_internet(state: &AppState) -> Result<()> {
    let _ = lan_fixer::apply_local_policy_now(state, InternetPolicy::FullInternet).await;
    let _ = lan_fixer::restore_network_snapshot().await;
    state.emit_ui(UiEvent::StateChanged);
    Ok(())
}

pub async fn unblock_game_exe(state: &AppState, exe_path: String) -> Result<()> {
    {
        let mut s = state.inner.write().await;
        if !s
            .unblocked_exes
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&exe_path))
        {
            s.unblocked_exes.push(exe_path.clone());
        }
        for prof in &mut s.profiles {
            if prof.exe_path.eq_ignore_ascii_case(&exe_path) {
                prof.unblocked_in_session = true;
            }
        }
    }
    let blocking = state.inner.read().await.data_blocker_active;
    if blocking {
        lan_fixer::apply_local_policy_now(state, InternetPolicy::BlockAll).await?;
    }
    state.emit_ui(UiEvent::StateChanged);
    Ok(())
}

pub async fn toggle_broadcast_relay(state: &AppState, enabled: bool) {
    state.inner.write().await.broadcast_relay_active = enabled;
    state.emit_ui(UiEvent::StateChanged);
}

pub async fn respond_incoming_transfer(
    state: &AppState,
    transfer_id: String,
    accept: bool,
    trust_5min: bool,
) {
    let (sender_ip, batch_id) = {
        let mut s = state.inner.write().await;
        let found = s
            .pending_incoming
            .iter()
            .find(|p| p.transfer_id == transfer_id)
            .map(|p| (p.sender_ip.clone(), p.batch_id.clone()));
        s.pending_incoming.retain(|p| p.transfer_id != transfer_id);
        found.unwrap_or_default()
    };

    if accept && trust_5min && !sender_ip.is_empty() {
        let until = Utc::now().timestamp() + 300;
        state.auto_accept_ips.lock().await.insert(sender_ip, until);
    }
    if accept {
        if let Some(bid) = batch_id {
            let until = Utc::now().timestamp() + 180;
            state.accepted_batches.lock().await.insert(bid, until);
        }
    }

    if let Some(tx) = state.pending_approvals.lock().await.remove(&transfer_id) {
        let _ = tx.send(accept);
    }

    if state.inner.read().await.pending_incoming.is_empty() {
        state.emit_ui(UiEvent::PendingCleared);
    } else {
        state.emit_ui(UiEvent::StateChanged);
    }
}

pub async fn cancel_transfer(state: &AppState, transfer_id: &str) {
    if let Some(flag) = state.cancel_flags.lock().await.get(transfer_id) {
        flag.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    if let Some(pflag) = state.pause_flags.lock().await.get(transfer_id) {
        pflag.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    let peer_ip = {
        let s = state.inner.read().await;
        s.transfers
            .iter()
            .find(|t| t.transfer_id == transfer_id)
            .map(|t| t.peer_ip.clone())
    };
    if let Some(ip) = peer_ip {
        let tid = transfer_id.to_string();
        tokio::spawn(async move {
            lan_discovery::send_transfer_control(&ip, &tid, "cancel").await;
        });
    }
    state.emit_ui(UiEvent::StateChanged);
}

pub async fn clear_transfer_history(state: &AppState) {
    let mut s = state.inner.write().await;
    s.transfers
        .retain(|t| t.status == "sending" || t.status == "receiving" || t.status == "paused" || t.status.starts_with("waiting"));
    state.emit_ui(UiEvent::StateChanged);
}

pub async fn save_game_profile(state: &AppState, name: String, exe_path: String) -> Result<()> {
    let prof = GameProfile {
        id: Uuid::new_v4().to_string(),
        name,
        exe_path,
        lan_ports: Vec::new(),
        needs_auth_peek: false,
        auth_launcher: None,
        unblocked_in_session: false,
    };
    let mut s = state.inner.write().await;
    s.profiles.push(prof);
    let _ = profiles::save_profiles(&s.profiles);
    drop(s);
    state.emit_ui(UiEvent::StateChanged);
    Ok(())
}

pub async fn delete_game_profile(state: &AppState, id: &str) {
    let mut s = state.inner.write().await;
    s.profiles.retain(|p| p.id != id);
    let _ = profiles::save_profiles(&s.profiles);
    drop(s);
    state.emit_ui(UiEvent::StateChanged);
}

pub fn open_path_in_shell(path: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = path;
}

pub fn open_ping_cmd(ip: &str) {
    #[cfg(windows)]
    {
        let clean: String = ip
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if !clean.is_empty() {
            let _ = std::process::Command::new("cmd.exe")
                .args(["/K", &format!("ping -t {}", clean)])
                .spawn();
        }
    }
    #[cfg(not(windows))]
    let _ = ip;
}

pub async fn send_files_batch(
    state: &AppState,
    target_ip: String,
    target_name: String,
    paths: Vec<String>,
) -> Result<()> {
    file_drop::send_paths_to_peer(state.clone(), target_ip, target_name, paths).await?;
    Ok(())
}

pub async fn send_text_msg(
    state: &AppState,
    target_ip: String,
    target_name: String,
    text: String,
) -> Result<()> {
    file_drop::send_text_to_peer(state.clone(), target_ip, target_name, text).await?;
    Ok(())
}

pub async fn start_hotspot(
    state: &AppState,
    ssid: String,
    pass: String,
    mode: String,
    band: String,
) -> Result<crate::models::HotspotStatus> {
    offline_hotspot::start_offline_hotspot(state, ssid, pass, mode, band).await
}

pub async fn stop_hotspot(state: &AppState) -> Result<crate::models::HotspotStatus> {
    offline_hotspot::stop_offline_hotspot(state).await
}

pub async fn start_self_share(state: &AppState) -> Result<crate::models::SelfShareStatus> {
    self_share::start_self_share_server(state).await
}

pub async fn stop_self_share(state: &AppState) -> Result<crate::models::SelfShareStatus> {
    self_share::stop_self_share_server(state).await
}


pub async fn toggle_pause_transfer(state: &AppState, transfer_id: String) -> bool {
    file_drop::toggle_pause_transfer(state, &transfer_id).await
}

pub async fn retry_transfer(state: &AppState, transfer_id: String) -> Result<()> {
    file_drop::retry_transfer(state.clone(), transfer_id).await
}

pub async fn check_for_updates(state: &AppState, silent: bool) -> Result<Option<crate::models::UpdateInfo>> {
    crate::updater::check_for_updates(state, silent).await
}

pub async fn download_and_install_update(state: &AppState) -> Result<()> {
    crate::updater::download_and_install_update(state).await
}
