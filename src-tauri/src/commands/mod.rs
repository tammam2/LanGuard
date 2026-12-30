mod desktop;
mod state_ops;

use crate::actions;
use crate::file_drop;
use crate::lan_discovery;
use crate::lan_fixer;
use crate::models::{
    AppSettings, AppSnapshot, CertInfo, FileTransferProgress, GameProfile, HotspotStatus,
    LanHealthReport, SelfShareStatus, UpdateInfo,
};
use crate::state::AppState;
use crate::updater;
use crate::win_drop;
use tauri::{AppHandle, State};

fn err_str<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
pub async fn get_app_snapshot(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn refresh_peers(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    lan_discovery::refresh_lobby_now(&state).await;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn select_adapter(state: State<'_, AppState>, interface_index: u32) -> Result<AppSnapshot, String> {
    actions::select_adapter(&state, interface_index).await.map_err(err_str)?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn set_username(state: State<'_, AppState>, username: String) -> Result<(), String> {
    state_ops::patch_settings(&state, |s| s.device_name = username).await
}

#[tauri::command]
pub async fn update_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<AppSnapshot, String> {
    actions::update_settings(&state, settings).await.map_err(err_str)?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn reset_receive_folder(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    state_ops::patch_settings(&state, |s| s.receive_folder = None).await?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn set_local_data_block(state: State<'_, AppState>, enabled: bool) -> Result<AppSnapshot, String> {
    actions::set_local_data_block(&state, enabled).await.map_err(err_str)?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn trigger_local_auth_peek(
    state: State<'_, AppState>,
    duration_secs: u64,
    app_path: Option<String>,
) -> Result<AppSnapshot, String> {
    state_ops::trigger_local_auth_peek(&state, duration_secs, app_path).await
}

#[tauri::command]
pub async fn emergency_restore_internet(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    actions::emergency_restore_internet(&state).await.map_err(err_str)?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn unblock_game_exe(state: State<'_, AppState>, exe_path: String) -> Result<AppSnapshot, String> {
    actions::unblock_game_exe(&state, exe_path).await.map_err(err_str)?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn run_health_check(state: State<'_, AppState>) -> Result<LanHealthReport, String> {
    Ok(lan_fixer::run_health_check(&state).await)
}

#[tauri::command]
pub async fn fix_lan_issues(state: State<'_, AppState>) -> Result<String, String> {
    Ok(lan_fixer::fix_all_lan_issues(&state).await.map_err(err_str)?.summary)
}

#[tauri::command]
pub async fn toggle_broadcast_relay(state: State<'_, AppState>, enabled: bool) -> Result<AppSnapshot, String> {
    actions::toggle_broadcast_relay(&state, enabled).await;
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
    actions::start_hotspot(&state, ssid, password, mode, band).await.map_err(err_str)
}

#[tauri::command]
pub async fn stop_hotspot(state: State<'_, AppState>) -> Result<HotspotStatus, String> {
    actions::stop_hotspot(&state).await.map_err(err_str)
}

#[tauri::command]
pub async fn start_self_share(state: State<'_, AppState>) -> Result<SelfShareStatus, String> {
    actions::start_self_share(&state).await.map_err(err_str)
}

#[tauri::command]
pub async fn stop_self_share(state: State<'_, AppState>) -> Result<SelfShareStatus, String> {
    actions::stop_self_share(&state).await.map_err(err_str)
}

#[tauri::command]
pub async fn open_ping_cmd(ip: String) -> Result<(), String> {
    actions::open_ping_cmd(&ip);
    Ok(())
}

#[tauri::command]
pub async fn pick_file(title: Option<String>, exe_only: Option<bool>) -> Result<Option<String>, String> {
    Ok(desktop::pick_file(title, exe_only).await)
}

#[tauri::command]
pub async fn pick_files(title: Option<String>) -> Result<Vec<String>, String> {
    Ok(desktop::pick_files(title).await)
}

#[tauri::command]
pub async fn pick_folder(title: Option<String>) -> Result<Option<String>, String> {
    Ok(desktop::pick_folder(title).await)
}

#[tauri::command]
pub async fn send_file(
    state: State<'_, AppState>,
    peer_ip: String,
    peer_name: String,
    file_path: String,
) -> Result<(), String> {
    file_drop::send_paths_to_peer(state.inner().clone(), peer_ip, peer_name, vec![file_path])
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn send_files(
    state: State<'_, AppState>,
    peer_ip: String,
    peer_name: String,
    file_paths: Vec<String>,
) -> Result<(), String> {
    file_drop::send_paths_to_peer(state.inner().clone(), peer_ip, peer_name, file_paths)
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn send_text(
    state: State<'_, AppState>,
    peer_ip: String,
    peer_name: String,
    text: String,
) -> Result<(), String> {
    file_drop::send_text_to_peer(state.inner().clone(), peer_ip, peer_name, text)
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn cancel_transfer(state: State<'_, AppState>, transfer_id: String) -> Result<(), String> {
    actions::cancel_transfer(&state, &transfer_id).await;
    Ok(())
}

#[tauri::command]
pub async fn toggle_pause_transfer(state: State<'_, AppState>, transfer_id: String) -> Result<bool, String> {
    Ok(actions::toggle_pause_transfer(&state, transfer_id).await)
}

#[tauri::command]
pub async fn retry_transfer(state: State<'_, AppState>, transfer_id: String) -> Result<(), String> {
    actions::retry_transfer(&state, transfer_id).await.map_err(err_str)
}

#[tauri::command]
pub async fn clear_transfer_history(state: State<'_, AppState>) -> Result<Vec<FileTransferProgress>, String> {
    actions::clear_transfer_history(&state).await;
    Ok(state.inner.read().await.transfers.clone())
}

#[tauri::command]
pub async fn respond_incoming_transfer(
    app: AppHandle,
    state: State<'_, AppState>,
    transfer_id: String,
    accept: bool,
    trust_sender: Option<bool>,
) -> Result<AppSnapshot, String> {
    state_ops::respond_incoming_transfer(&app, &state, transfer_id, accept, trust_sender).await
}

#[tauri::command]
pub async fn get_transfers(state: State<'_, AppState>) -> Result<Vec<FileTransferProgress>, String> {
    Ok(state.inner.read().await.transfers.clone())
}

#[tauri::command]
pub async fn open_drops_folder(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state_ops::open_drops_folder(&state).await)
}

#[tauri::command]
pub async fn open_file_path(path: String) -> Result<(), String> {
    actions::open_path_in_shell(&path);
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
    Ok(state_ops::save_game_profile(&state, name, exe_path, lan_ports, needs_auth_peek, auth_launcher).await)
}

#[tauri::command]
pub async fn delete_game_profile(state: State<'_, AppState>, id: String) -> Result<Vec<GameProfile>, String> {
    actions::delete_game_profile(&state, &id).await;
    Ok(state.inner.read().await.profiles.clone())
}

#[tauri::command]
pub async fn paste_clipboard_files() -> Result<Vec<String>, String> {
    Ok(win_drop::read_clipboard_files())
}

#[tauri::command]
pub async fn relaunch_as_admin() -> Result<(), String> {
    desktop::relaunch_as_admin();
    Ok(())
}

#[tauri::command]
pub async fn check_for_updates(state: State<'_, AppState>, silent: Option<bool>) -> Result<Option<UpdateInfo>, String> {
    updater::check_for_updates(&state, silent.unwrap_or(false)).await.map_err(err_str)
}

#[tauri::command]
pub async fn download_and_install_update(state: State<'_, AppState>) -> Result<(), String> {
    updater::download_and_install_update(&state).await.map_err(err_str)
}

#[tauri::command]
pub async fn download_tv_apk_cache() -> Result<String, String> {
    let path = updater::download_tv_apk_to_cache().await.map_err(err_str)?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn send_tv_apk(state: State<'_, AppState>, peer_ip: String, peer_name: String) -> Result<String, String> {
    let path = match updater::cached_tv_apk_path() {
        Some(p) => p,
        None => updater::download_tv_apk_to_cache().await.map_err(err_str)?,
    };
    let path_str = path.to_string_lossy().to_string();
    file_drop::send_paths_to_peer(state.inner().clone(), peer_ip, peer_name, vec![path_str.clone()])
        .await
        .map_err(err_str)?;
    Ok(path_str)
}

#[tauri::command]
pub async fn trust_peer_cert(state: State<'_, AppState>, peer_id: String, fingerprint: String) -> Result<(), String> {
    state_ops::trust_peer_cert(&state, peer_id, fingerprint).await
}

#[tauri::command]
pub async fn remove_trusted_peer_cert(state: State<'_, AppState>, peer_id: String) -> Result<(), String> {
    state_ops::remove_trusted_peer_cert(&state, peer_id).await
}

#[tauri::command]
pub async fn get_self_cert_info(state: State<'_, AppState>) -> Result<CertInfo, String> {
    state_ops::get_self_cert_info(&state)
}

#[tauri::command]
pub async fn get_browser_upload_pin(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state_ops::get_browser_upload_pin(&state).await)
}

#[tauri::command]
pub async fn focus_main_window(app: AppHandle) -> Result<(), String> {
    desktop::focus_main_window(&app);
    Ok(())
}

#[tauri::command]
pub async fn close_notify_popup(app: AppHandle) -> Result<(), String> {
    desktop::destroy_notify_popup(&app);
    Ok(())
}
