use crate::models::UiEvent;
use crate::state::AppState;
use crate::{actions, file_drop, lan_discovery, lan_fixer, smart_auth, updater};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::broadcast::error::RecvError;

const SINGLE_INSTANCE_ADDR: &str = "127.0.0.1:45459";

pub(crate) fn acquire_single_instance_lock() -> Option<std::net::TcpListener> {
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

pub(crate) fn install_panic_logger() {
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

    if let Ok(w) = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("LanGuard")
        .inner_size(1200.0, 760.0)
        .min_inner_size(760.0, 540.0)
        .resizable(true)
        .center()
        .build()
    {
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
            (
                (sw - popup_w - 20.0).max(20.0),
                (sh - popup_h - 64.0).max(20.0),
            )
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

pub(crate) fn spawn_wake_listener(handle: AppHandle, listener: std::net::TcpListener) {
    std::thread::spawn(move || {
        use std::io::Read;
        for stream in listener.incoming().flatten() {
            let mut s = stream;
            let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(300)));
            let mut buf = [0u8; 32];
            let n = s.read(&mut buf).unwrap_or(0);
            if n == 0 || buf[..n].starts_with(b"SHOW") {
                let h = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    open_or_create_main_window(&h);
                });
            }
        }
    });
}

pub(crate) fn build_tray(
    app: &mut App,
    st: AppState,
    quitting: Arc<AtomicBool>,
) -> tauri::Result<()> {
    let open_i = MenuItemBuilder::with_id("tray_open", "Open LanGuard").build(app)?;
    let fix_i = MenuItemBuilder::with_id("tray_fix", "Quick Fix LAN & Ping").build(app)?;
    let restore_i = MenuItemBuilder::with_id("tray_restore", "Restore Internet").build(app)?;
    let quit_i = MenuItemBuilder::with_id("tray_quit", "Quit LanGuard").build(app)?;

    let tray_menu = MenuBuilder::new(app)
        .items(&[&open_i, &fix_i, &restore_i, &quit_i])
        .build()?;

    let mut tray_builder = TrayIconBuilder::new()
        .menu(&tray_menu)
        .tooltip("LanGuard")
        .on_menu_event({
            let st_menu = st.clone();
            move |app, event| match event.id().as_ref() {
                "tray_open" => open_or_create_main_window(app),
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
                    quitting.store(true, Ordering::SeqCst);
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
    Ok(())
}

pub(crate) fn spawn_background_engines(st: AppState) {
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
}

pub(crate) fn spawn_ui_event_bridge(handle: AppHandle, st: AppState) {
    let mut ui_rx = st.ui_tx.subscribe();
    st.rt.clone().spawn(async move {
        loop {
            match ui_rx.recv().await {
                Ok(ev) => match ev {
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
                },
                Err(RecvError::Lagged(_)) => {
                    let _ = handle.emit("languard://state", ());
                }
                Err(RecvError::Closed) => break,
            }
        }
    });
}
