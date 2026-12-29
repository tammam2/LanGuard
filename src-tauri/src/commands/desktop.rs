use std::path::PathBuf;
use tauri::{AppHandle, Manager};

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

pub(super) async fn pick_file(title: Option<String>, exe_only: Option<bool>) -> Option<String> {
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
    res.flatten().map(|p| p.to_string_lossy().to_string())
}

pub(super) async fn pick_files(title: Option<String>) -> Vec<String> {
    let t = title.unwrap_or_else(|| "Select File(s) to Send Over LAN".to_string());
    let res: Option<Option<Vec<PathBuf>>> =
        run_sta(move || rfd::FileDialog::new().set_title(&t).pick_files()).await;
    res.flatten()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect()
}

pub(super) async fn pick_folder(title: Option<String>) -> Option<String> {
    let t = title.unwrap_or_else(|| "Select Folder".to_string());
    let res: Option<Option<PathBuf>> =
        run_sta(move || rfd::FileDialog::new().set_title(&t).pick_folder()).await;
    res.flatten().map(|p| p.to_string_lossy().to_string())
}

pub(super) fn relaunch_as_admin() {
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
                    w!("--elevated"),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
                if (h.0 as isize) > 32 {
                    std::process::exit(0);
                }
            }
        }
    }
}

pub(super) fn destroy_notify_popup(app: &AppHandle) {
    if let Some(p) = app.get_webview_window("incoming-notify") {
        let _ = p.destroy();
    }
}

pub(super) fn focus_main_window(app: &AppHandle) {
    crate::open_or_create_main_window(app);
    destroy_notify_popup(app);
}
