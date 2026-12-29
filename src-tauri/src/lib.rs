pub mod actions;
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
pub mod updater;
pub mod wfp_engine;
pub mod wfp_ffi;
pub mod win_drop;

use crate::models::UiEvent;
use crate::state::AppState;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

const SINGLE_INSTANCE_ADDR: &str = "127.0.0.1:45459";

fn acquire_single_instance_lock() -> Option<std::net::TcpListener> {
    let is_elevated_takeover = std::env::args().any(|a| a == "--elevated");
    let max_attempts = if is_elevated_takeover { 30 } else { 1 };

    for attempt in 0..max_attempts {
        match std::net::TcpListener::bind(SINGLE_INSTANCE_ADDR) {
            Ok(listener) => return Some(listener),
            Err(_) => {
                if is_elevated_takeover && attempt + 1 < max_attempts {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    continue;
                }
                if let Ok(addr) = SINGLE_INSTANCE_ADDR.parse() {
                    if let Ok(mut stream) = std::net::TcpStream::connect_timeout(
                        &addr,
                        std::time::Duration::from_millis(400),
                    ) {
                        use std::io::Write;
                        let _ = stream.write_all(b"SHOW\n");
                        let _ = stream.flush();
                    }
                }
                return None;
            }
        }
    }
    None
}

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

pub fn open_or_create_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }

    if let Ok(w) = WebviewWindowBuilder::new(
        app,
        "main",
        WebviewUrl::App("index.html".into()),
    )
    .title("LanGuard")
    .inner_size(1200.0, 760.0)
    .min_inner_size(760.0, 540.0)
    .resizable(true)
    .center()
    .build() {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn spawn_on_demand_notify_popup(app: &AppHandle) {
    if let Some(existing) = app.get_webview_window("incoming-notify") {
        let _ = existing.show();
        let _ = existing.set_always_on_top(true);
        return;
    }

    let popup_w = 390.0_f64;
    let popup_h = 185.0_f64;

    let (x, y) = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let scale = m.scale_factor();
            let sw = m.size().width as f64 / scale;
            let sh = m.size().height as f64 / scale;
            ((sw - popup_w - 20.0).max(20.0), (sh - popup_h - 64.0).max(20.0))
        })
        .unwrap_or((800.0, 500.0));

    let _ = WebviewWindowBuilder::new(
        app,
        "incoming-notify",
        WebviewUrl::App("index.html?mode=notify".into()),
    )
    .title("LanGuard")
    .inner_size(popup_w, popup_h)
    .position(x, y)
    .decorations(false)
    .resizable(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .build();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_logger();

    let Some(single_instance_listener) = acquire_single_instance_lock() else {
        return;
    };

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to build Tokio runtime"),
    );

    let app_state = AppState::new(rt.clone());
    let cleanup_state = app_state.clone();
    let quitting = Arc::new(AtomicBool::new(false));
    let quitting_setup = quitting.clone();
    let quitting_run = quitting.clone();

    let app = tauri::Builder::default()
        .manage(app_state.clone())
        .setup(move |app| {
            let handle = app.handle().clone();
            let st = app.state::<AppState>().inner().clone();

            // Wake-up listener: double-clicking the shortcut reopens this instance instead of spawning a duplicate
            let wake_handle = handle.clone();
            std::thread::spawn(move || {
                use std::io::Read;
                for stream in single_instance_listener.incoming().flatten() {
                    let mut s = stream;
                    let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(300)));
                    let mut buf = [0u8; 32];
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 || buf[..n].starts_with(b"SHOW") {
                        let h = wake_handle.clone();
                        let _ = wake_handle.run_on_main_thread(move || {
                            open_or_create_main_window(&h);
                        });
                    }
                }
            });

            // Build System Tray (Minimize to Tray keeps LAN drop + WFP active with flat RAM)
            let open_i = MenuItemBuilder::with_id("tray_open", "Open LanGuard").build(app)?;
            let fix_i = MenuItemBuilder::with_id("tray_fix", "Quick Fix LAN & Ping").build(app)?;
            let restore_i =
                MenuItemBuilder::with_id("tray_restore", "Restore Internet").build(app)?;
            let quit_i = MenuItemBuilder::with_id("tray_quit", "Quit LanGuard").build(app)?;

            let tray_menu = MenuBuilder::new(app)
                .items(&[&open_i, &fix_i, &restore_i, &quit_i])
                .build()?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&tray_menu)
                .tooltip("LanGuard")
                .on_menu_event({
                    let st_menu = st.clone();
                    let quitting_tray = quitting_setup.clone();
                    move |app, event| match event.id().as_ref() {
                        "tray_open" => {
                            open_or_create_main_window(app);
                        }
                        "tray_fix" => {
                            let st_bg = st_menu.clone();
                            st_bg.rt.clone().spawn(async move {
                                let _ = lan_fixer::fix_all_lan_issues(&st_bg).await;
                            });
                        }
                        "tray_restore" => {
                            let st_bg = st_menu.clone();
                            st_bg.rt.clone().spawn(async move {
                                let _ = actions::emergency_restore_internet(&st_bg).await;
                            });
                        }
                        "tray_quit" => {
                            quitting_tray.store(true, Ordering::SeqCst);
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        open_or_create_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            // Close (X) on main window destroys WebView2 immediately (~15 MB idle RAM in tray).
            // RunEvent::ExitRequested keeps the pure-Rust backend & tray alive until Quit LanGuard.

            // Start 100% Pure-Rust background networking & monitoring engines
            let st_bg = st.clone();
            st.rt.clone().spawn(async move {
                let _ = lan_fixer::restore_network_snapshot().await;
                let _ = lan_fixer::refresh_adapters_in_state(&st_bg).await;

                lan_discovery::spawn_discovery_and_ping(st_bg.clone());
                smart_auth::spawn_smart_auth_and_traffic_monitor(st_bg.clone());
                lan_fixer::spawn_ssid_failsafe_watcher(st_bg.clone());
                file_drop::spawn_file_drop_server(st_bg.clone());

                let st_upd = st_bg.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                    let _ = updater::check_for_updates(&st_upd, true).await;
                });
            });

            // Single lightweight event bridge: forwards Rust UiEvents to frontend (skips UI chatter when hidden!)
            let mut ui_rx = st.ui_tx.subscribe();
            st.rt.clone().spawn(async move {
                while let Ok(ev) = ui_rx.recv().await {
                    match ev {
                        UiEvent::IncomingTransfer(pending) => {
                            let main_focused = handle
                                .get_webview_window("main")
                                .map(|w| {
                                    w.is_visible().unwrap_or(false)
                                        && w.is_focused().unwrap_or(false)
                                })
                                .unwrap_or(false);
                            if !main_focused {
                                spawn_on_demand_notify_popup(&handle);
                            }
                            let _ = handle.emit("languard://incoming", &pending);
                            let _ = handle.emit("languard://state", ());
                        }
                        UiEvent::PendingCleared => {
                            if let Some(w) = handle.get_webview_window("incoming-notify") {
                                let _ = w.destroy();
                            }
                            let _ = handle.emit("languard://pending-cleared", ());
                            let _ = handle.emit("languard://state", ());
                        }
                        UiEvent::SmartAuthDetected(ev) => {
                            let _ = handle.emit("languard://smart-auth", &ev);
                        }
                        UiEvent::Toast { message, is_error } => {
                            let _ = handle.emit(
                                "languard://toast",
                                serde_json::json!({ "message": message, "is_error": is_error }),
                            );
                        }
                        UiEvent::StateChanged => {
                            let visible = handle
                                .get_webview_window("main")
                                .and_then(|w| w.is_visible().ok())
                                .unwrap_or(false);
                            if visible {
                                let _ = handle.emit("languard://state", ());
                            }
                        }
                    }
                }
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
