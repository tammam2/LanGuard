#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod actions;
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
pub mod ui;
pub mod updater;
pub mod wfp_engine;
pub mod wfp_ffi;
pub mod win_drop;

use crate::state::AppState;
use crate::ui::LanGuardView;
use gpui::{
    App, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px,
    size,
};
use gpui_platform::application;
use std::path::PathBuf;
use std::sync::Arc;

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

#[cfg(windows)]
fn ensure_admin_elevation() {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    unsafe {
        if IsUserAnAdmin().as_bool() {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let exe_w = HSTRING::from(exe.as_os_str());
            let args: Vec<String> = std::env::args().skip(1).collect();
            let args_joined = args.join(" ");
            let args_w = HSTRING::from(&args_joined);
            let params = if args_joined.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(args_w.as_ptr())
            };
            let h = ShellExecuteW(
                HWND::default(),
                w!("runas"),
                PCWSTR(exe_w.as_ptr()),
                params,
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            // ShellExecuteW returns > 32 on success
            if (h.0 as isize) > 32 {
                std::process::exit(0);
            }
        }
    }
}

#[cfg(not(windows))]
fn ensure_admin_elevation() {}

fn main() {
    install_panic_logger();
    ensure_admin_elevation();

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to build Tokio runtime"),
    );

    let app_state = AppState::new(rt.clone());
    let bg_state = app_state.clone();
    let cleanup_state = app_state.clone();

    // Start all pure-Rust background networking & monitoring engines
    rt.spawn(async move {
        let _ = lan_fixer::restore_network_snapshot().await;
        let _ = lan_fixer::refresh_adapters_in_state(&bg_state).await;

        lan_discovery::spawn_discovery_and_ping(bg_state.clone());
        smart_auth::spawn_smart_auth_and_traffic_monitor(bg_state.clone());
        lan_fixer::spawn_ssid_failsafe_watcher(bg_state.clone());
        file_drop::spawn_file_drop_server(bg_state.clone());
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            let _ = updater::check_for_updates(&bg_state, true).await;
        });
    });

    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1160.0), px(740.0)), cx);
            let ui_state = app_state.clone();
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("LanGuard — Zero-Leak LAN Gaming (Pure Rust + GPUI)".into()),
                        appears_transparent: false,
                        ..Default::default()
                    }),
                    window_min_size: Some(size(px(980.0), px(640.0))),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| LanGuardView::new(ui_state, window, cx)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });

    // Clean exit rollback: WFP Data Blocker, Hotspot, Self-Share Firewall, and Network Snapshot
    rt.block_on(async {
        cleanup_state.wfp.lock().await.shutdown();
        let _ = offline_hotspot::stop_offline_hotspot(&cleanup_state).await;
        let _ = self_share::stop_self_share_server(&cleanup_state).await;
        let _ = lan_fixer::restore_network_snapshot().await;
    });
}
