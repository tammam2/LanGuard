pub mod actions;
pub mod app_setup;
pub mod commands;
pub mod file_drop;
pub mod lan_discovery;
pub mod lan_fixer;
pub mod lan_tls;
pub mod models;
pub mod offline_hotspot;
pub mod profiles;
pub mod self_share;
pub mod self_share_upload;
pub mod settings;
pub mod smart_auth;
pub mod state;
pub mod updater;
pub mod wfp_engine;
pub mod wfp_ffi;
pub mod wfp_ffi_events;
pub mod win_drop;

pub use app_setup::open_or_create_main_window;

use crate::state::AppState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Manager, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    app_setup::install_panic_logger();

    let Some(single_instance_listener) = app_setup::acquire_single_instance_lock() else {
        return;
    };

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to build Tokio runtime"),
    );

    let app_state = AppState::new(rt);
    let cleanup_state = app_state.clone();
    let quitting = Arc::new(AtomicBool::new(false));
    let quitting_setup = quitting.clone();
    let quitting_run = quitting.clone();

    let app = tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            let handle = app.handle().clone();
            let st = app.state::<AppState>().inner().clone();

            app_setup::spawn_wake_listener(handle.clone(), single_instance_listener);
            app_setup::build_tray(app, st.clone(), quitting_setup.clone())?;
            app_setup::spawn_background_engines(st.clone());
            app_setup::spawn_ui_event_bridge(handle, st);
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
            commands::toggle_pause_transfer,
            commands::retry_transfer,
            commands::clear_transfer_history,
            commands::respond_incoming_transfer,
            commands::get_transfers,
            commands::open_drops_folder,
            commands::open_file_path,
            commands::get_profiles,
            commands::save_game_profile,
            commands::delete_game_profile,
            commands::paste_clipboard_files,
            commands::relaunch_as_admin,
            commands::check_for_updates,
            commands::download_and_install_update,
            commands::download_tv_apk_cache,
            commands::send_tv_apk,
            commands::trust_peer_cert,
            commands::remove_trusted_peer_cert,
            commands::get_self_cert_info,
            commands::get_browser_upload_pin,
            commands::focus_main_window,
            commands::close_notify_popup,
        ])
        .build(tauri::generate_context!())
        .expect("error while building LanGuard");

    app.run(move |app_handle, event| match event {
        RunEvent::ExitRequested { api, .. } => {
            if !quitting_run.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            if let Some(w) = app_handle.get_webview_window("incoming-notify") {
                let _ = w.destroy();
            }
            cleanup_state.rt.block_on(async {
                cleanup_state.wfp.lock().await.shutdown();
                let _ = offline_hotspot::stop_offline_hotspot(&cleanup_state).await;
                let _ = self_share::stop_self_share_server(&cleanup_state).await;
                let _ = lan_fixer::restore_network_snapshot().await;
            });
        }
        _ => {}
    });
}
