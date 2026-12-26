use crate::actions;
use crate::file_drop;
use crate::lan_discovery;
use crate::lan_fixer;
use crate::models::{
    AppSettings, AppSnapshot, FileTransferProgress, GameProfile, HotspotStatus, LanHealthReport,
    SelfShareStatus, UpdateInfo,
};
use crate::profiles;
use crate::state::AppState;
use crate::updater;
use crate::win_drop;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

/// Runs a blocking Windows Shell dialog (`rfd::FileDialog`) on a dedicated OS thread
/// with an explicit STA COM apartment (`COINIT_APARTMENTTHREADED`) so the Windows
/// Explorer picker always opens reliably.
async fn run_sta<T: Send + 'static, F: FnOnce() -> T + Send + 'static>(f: F) -> Option<T> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        #[cfg(windows)]
        let hr = unsafe {
            use windows::Win32::System::Com::{
                CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            };
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
        };

        let result = f();

        #[cfg(windows)]
        if hr.is_ok() {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }

        let _ = tx.send(result);
    });
    rx.await.ok()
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
pub async fn select_adapter(
    state: State<'_, AppState>,
    interface_index: u32,
) -> Result<AppSnapshot, String> {
    actions::select_adapter(&state, interface_index)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn set_username(state: State<'_, AppState>, username: String) -> Result<(), String> {
    let mut updated = state.inner.read().await.settings.clone();
    updated.device_name = username;
    actions::update_settings(&state, updated)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSnapshot, String> {
    actions::update_settings(&state, settings)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn reset_receive_folder(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let mut updated = state.inner.read().await.settings.clone();
    updated.receive_folder = None;
    actions::update_settings(&state, updated)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn set_local_data_block(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<AppSnapshot, String> {
    actions::set_local_data_block(&state, enabled)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn trigger_local_auth_peek(
    state: State<'_, AppState>,
    duration_secs: u64,
    app_path: Option<String>,
) -> Result<AppSnapshot, String> {
    if let Some(p) = app_path {
        if !p.trim().is_empty() {
            let _ = actions::unblock_game_exe(&state, p).await;
        }
    }
    actions::trigger_local_auth_peek(&state, duration_secs)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn emergency_restore_internet(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    actions::emergency_restore_internet(&state)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn unblock_game_exe(
    state: State<'_, AppState>,
    exe_path: String,
) -> Result<AppSnapshot, String> {
    actions::unblock_game_exe(&state, exe_path)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn run_health_check(state: State<'_, AppState>) -> Result<LanHealthReport, String> {
    Ok(lan_fixer::run_health_check(&state).await)
}

#[tauri::command]
pub async fn fix_lan_issues(state: State<'_, AppState>) -> Result<String, String> {
    let rep = lan_fixer::fix_all_lan_issues(&state)
        .await
        .map_err(|e| e.to_string())?;
    Ok(rep.summary)
}

#[tauri::command]
pub async fn toggle_broadcast_relay(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<AppSnapshot, String> {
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
    actions::start_hotspot(&state, ssid, password, mode, band)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stop_hotspot(state: State<'_, AppState>) -> Result<HotspotStatus, String> {
    actions::stop_hotspot(&state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn start_self_share(state: State<'_, AppState>) -> Result<SelfShareStatus, String> {
    actions::start_self_share(&state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stop_self_share(state: State<'_, AppState>) -> Result<SelfShareStatus, String> {
    actions::stop_self_share(&state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_ping_cmd(ip: String) -> Result<(), String> {
    actions::open_ping_cmd(&ip);
    Ok(())
}

#[tauri::command]
pub async fn pick_file(title: Option<String>, exe_only: Option<bool>) -> Result<Option<String>, String> {
    let t = title.unwrap_or_else(|| "Select File".to_string());
    let exe = exe_only.unwrap_or(false);
    let res: Option<Option<PathBuf>> = run_sta(move || {
        let mut dlg = rfd::FileDialog::new().set_title(&t);
        if exe {
            dlg = dlg.add_filter("Windows Executable", &["exe"]);
        }
        dlg.pick_file()
    })
    .await;
    Ok(res.flatten().map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn pick_files(title: Option<String>) -> Result<Vec<String>, String> {
    let t = title.unwrap_or_else(|| "Select File(s) to Send Over LAN".to_string());
    let res: Option<Option<Vec<PathBuf>>> =
        run_sta(move || rfd::FileDialog::new().set_title(&t).pick_files()).await;
    Ok(res
        .flatten()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect())
}

#[tauri::command]
pub async fn pick_folder(title: Option<String>) -> Result<Option<String>, String> {
    let t = title.unwrap_or_else(|| "Select Folder".to_string());
    let res: Option<Option<PathBuf>> =
        run_sta(move || rfd::FileDialog::new().set_title(&t).pick_folder()).await;
    Ok(res.flatten().map(|p| p.to_string_lossy().to_string()))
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
        .map_err(|e| e.to_string())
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
        .map_err(|e| e.to_string())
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
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cancel_transfer(state: State<'_, AppState>, transfer_id: String) -> Result<(), String> {
    actions::cancel_transfer(&state, &transfer_id).await;
    Ok(())
}

#[tauri::command]
pub async fn toggle_pause_transfer(
    state: State<'_, AppState>,
    transfer_id: String,
) -> Result<bool, String> {
    Ok(actions::toggle_pause_transfer(&state, transfer_id).await)
}

#[tauri::command]
pub async fn retry_transfer(state: State<'_, AppState>, transfer_id: String) -> Result<(), String> {
    actions::retry_transfer(&state, transfer_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_transfer_history(
    state: State<'_, AppState>,
) -> Result<Vec<FileTransferProgress>, String> {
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
    actions::respond_incoming_transfer(
        &state,
        transfer_id,
        accept,
        trust_sender.unwrap_or(false),
    )
    .await;

    // Destroy on-demand popup window immediately if no pending transfers remain (0 MB idle RAM)
    if state.inner.read().await.pending_incoming.is_empty() {
        if let Some(w) = app.get_webview_window("incoming-notify") {
            let _ = w.destroy();
        }
    }

    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn get_transfers(state: State<'_, AppState>) -> Result<Vec<FileTransferProgress>, String> {
    Ok(state.inner.read().await.transfers.clone())
}

#[tauri::command]
pub async fn open_drops_folder(state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.effective_drops_dir().await;
    let s = dir.to_string_lossy().to_string();
    actions::open_path_in_shell(&s);
    Ok(s)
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
    let prof = GameProfile {
        id: Uuid::new_v4().to_string(),
        name,
        exe_path,
        lan_ports,
        needs_auth_peek,
        auth_launcher,
        unblocked_in_session: false,
    };
    let mut s = state.inner.write().await;
    s.profiles.push(prof);
    let _ = profiles::save_profiles(&s.profiles);
    let out = s.profiles.clone();
    drop(s);
    state.emit_ui(crate::models::UiEvent::StateChanged);
    Ok(out)
}

#[tauri::command]
pub async fn delete_game_profile(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<GameProfile>, String> {
    actions::delete_game_profile(&state, &id).await;
    Ok(state.inner.read().await.profiles.clone())
}

#[tauri::command]
pub async fn paste_clipboard_files() -> Result<Vec<String>, String> {
    Ok(win_drop::read_clipboard_files())
}

#[tauri::command]
pub async fn relaunch_as_admin() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::core::{w, HSTRING, PCWSTR};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        if let Ok(exe) = std::env::current_exe() {
            let exe_w = HSTRING::from(exe.as_os_str());
            unsafe {
                let h = ShellExecuteW(
                    HWND::default(),
                    w!("runas"),
                    PCWSTR(exe_w.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
                if (h.0 as isize) > 32 {
                    std::process::exit(0);
                }
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn check_for_updates(
    state: State<'_, AppState>,
    silent: Option<bool>,
) -> Result<Option<UpdateInfo>, String> {
    updater::check_for_updates(&state, silent.unwrap_or(false))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn download_and_install_update(state: State<'_, AppState>) -> Result<(), String> {
    updater::download_and_install_update(&state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn focus_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    if let Some(p) = app.get_webview_window("incoming-notify") {
        let _ = p.destroy();
    }
    Ok(())
}

#[tauri::command]
pub async fn close_notify_popup(app: AppHandle) -> Result<(), String> {
    if let Some(p) = app.get_webview_window("incoming-notify") {
        let _ = p.destroy();
    }
    Ok(())
}
