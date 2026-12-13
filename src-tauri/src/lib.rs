pub mod commands;
pub mod file_drop;
pub mod lan_discovery;
pub mod lan_fixer;
pub mod models;
pub mod offline_hotspot;
pub mod profiles;
pub mod room_control;
pub mod smart_auth;
pub mod state;
pub mod wfp_engine;
pub mod wfp_ffi;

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

            // Run ALL background spawners inside Tauri's Tokio runtime context
            // (calling tokio::spawn directly on the main UI thread panics!)
            tauri::async_runtime::spawn(async move {
                // 1. Crash recovery: restore any leftover adapter metric/profile snapshot
                let _ = lan_fixer::restore_network_snapshot().await;

                // 2. Start all background LAN & monitoring engines inside Tokio reactor
                lan_discovery::spawn_discovery_and_ping(st.clone());
                room_control::spawn_host_server(st.clone(), handle.clone());
                smart_auth::spawn_smart_auth_and_traffic_monitor(st.clone(), handle.clone());
                lan_fixer::spawn_ssid_failsafe_watcher(st.clone(), handle.clone());
                file_drop::spawn_file_drop_server(st, handle);
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_room_snapshot,
            commands::set_username,
            commands::set_local_data_block,
            commands::trigger_local_auth_peek,
            commands::emergency_restore_internet,
            commands::start_host_room,
            commands::join_room,
            commands::leave_room,
            commands::host_set_peer_policy,
            commands::host_respond_request,
            commands::host_kick_peer,
            commands::client_request_access,
            commands::unblock_game_exe,
            commands::run_health_check,
            commands::fix_lan_issues,
            commands::toggle_broadcast_relay,
            commands::start_hotspot,
            commands::stop_hotspot,
            commands::open_ping_cmd,
            commands::send_file,
            commands::get_transfers,
            commands::open_drops_folder,
            commands::get_profiles,
            commands::save_game_profile,
            commands::delete_game_profile,
        ])
        .build(tauri::generate_context!())
        .expect("error while building LanGuard");

    app.run(move |_app_handle, event| {
        if let RunEvent::Exit = event {
            // Zero-junk graceful shutdown: destroy dynamic WFP session, stop hotspot, restore network
            tauri::async_runtime::block_on(async {
                cleanup_state.wfp.lock().await.shutdown();
                let _ = offline_hotspot::stop_offline_hotspot(&cleanup_state).await;
                let _ = lan_fixer::restore_network_snapshot().await;
            });
        }
    });
}
