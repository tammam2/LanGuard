pub mod commands;
pub mod file_drop;
pub mod lan_discovery;
pub mod lan_fixer;
pub mod models;
pub mod offline_hotspot;
pub mod profiles;
pub mod self_share;
pub mod settings;
pub mod smart_auth;
pub mod state;
pub mod wfp_engine;
pub mod wfp_ffi;
pub mod win_drop;

use crate::state::AppState;
use std::path::PathBuf;
use tauri::{Manager, RunEvent};

fn install_panic_logger() {
    std::panic::set_hook(Box::new(|info| {
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("LanGuard");
        let _ = std::fs::create_dir_all(&dir);
        let log_path = dir.join("crash.log");
        let msg = format!("[{}] PANIC: {}\n", chrono::Utc::now(), info);
        let _ = std::fs::write(log_path, msg);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_logger();

    let app_state = AppState::new();
    let cleanup_state = app_state.clone();

    let app = tauri::Builder::default()
        .manage(app_state.clone())
        .setup(move |app| {
            let handle = app.handle().clone();
            let st = app.state::<AppState>().inner().clone();

            // Enable OS drag-and-drop across Windows Admin UIPI immediately on startup
            win_drop::install_elevated_drop(handle.clone());

            tauri::async_runtime::spawn(async move {
                let _ = lan_fixer::restore_network_snapshot().await;
                let _ = lan_fixer::refresh_adapters_in_state(&st).await;

                lan_discovery::spawn_discovery_and_ping(st.clone());
                smart_auth::spawn_smart_auth_and_traffic_monitor(st.clone(), handle.clone());
                lan_fixer::spawn_ssid_failsafe_watcher(st.clone(), handle.clone());
                file_drop::spawn_file_drop_server(st, handle);
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_snapshot,
            commands::refresh_peers,
            commands::select_adapter,
            commands::set_username,
            commands::update_settings,
            commands::reset_receive_folder,
            commands::set_local_data_block,
            commands::trigger_local_auth_peek,
            commands::emergency_restore_internet,
            commands::unblock_game_exe,
            commands::run_health_check,
            commands::fix_lan_issues,
            commands::toggle_broadcast_relay,
            commands::start_hotspot,
            commands::stop_hotspot,
            commands::start_self_share,
            commands::stop_self_share,
            commands::open_ping_cmd,
            commands::pick_file,
            commands::pick_files,
            commands::pick_folder,
            commands::send_file,
            commands::send_files,
            commands::send_text,
            commands::cancel_transfer,
            commands::clear_transfer_history,
            commands::respond_incoming_transfer,
            commands::get_transfers,
            commands::open_drops_folder,
            commands::open_file_path,
            commands::get_profiles,
            commands::save_game_profile,
            commands::delete_game_profile,
        ])
        .build(tauri::generate_context!())
        .expect("error while building LanGuard");

    app.run(move |app_handle, event| {
        if let RunEvent::Exit = event {
            if let Some(w) = app_handle.get_webview_window("incoming-notify") {
                let _ = w.close();
            }
            tauri::async_runtime::block_on(async {
                cleanup_state.wfp.lock().await.shutdown();
                let _ = offline_hotspot::stop_offline_hotspot(&cleanup_state).await;
                let _ = self_share::stop_self_share_server(&cleanup_state).await;
                let _ = lan_fixer::restore_network_snapshot().await;
            });
        }
    });
}
