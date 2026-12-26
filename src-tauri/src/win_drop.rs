use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[cfg(windows)]
mod win32 {
    use super::*;
    use std::ffi::c_void;
    use std::sync::OnceLock;

    const WM_DROPFILES: u32 = 0x0233;
    const WM_COPYDATA: u32 = 0x004A;
    const WM_COPYGLOBALDATA: u32 = 0x0049;
    const MSGFLT_ALLOW: u32 = 1;
    const SUBCLASS_ID: usize = 0x4C47_4452; // "LGDR"

    static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

    #[link(name = "user32")]
    extern "system" {
        fn ChangeWindowMessageFilterEx(
            hwnd: isize,
            message: u32,
            action: u32,
            change_filter_struct: *mut c_void,
        ) -> i32;
        fn EnumChildWindows(
            hwnd_parent: isize,
            enum_func: extern "system" fn(isize, isize) -> i32,
            lparam: isize,
        ) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragAcceptFiles(hwnd: isize, accept: i32);
        fn DragQueryFileW(hdrop: isize, file_idx: u32, lpsz_file: *mut u16, cch: u32) -> u32;
        fn DragFinish(hdrop: isize);
    }

    #[link(name = "ole32")]
    extern "system" {
        fn RevokeDragDrop(hwnd: isize) -> i32;
    }

    #[link(name = "comctl32")]
    extern "system" {
        fn SetWindowSubclass(
            hwnd: isize,
            pfn_subclass: extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize,
            uid_subclass: usize,
            dw_ref_data: usize,
        ) -> i32;
        fn DefSubclassProc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    }

    extern "system" fn drop_subclass_proc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
        _uid_subclass: usize,
        _dw_ref_data: usize,
    ) -> isize {
        if msg == WM_DROPFILES {
            let hdrop = wparam as isize;
            let mut paths = Vec::new();
            unsafe {
                let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
                for i in 0..count {
                    let len = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0);
                    if len > 0 {
                        let mut buf = vec![0u16; (len + 1) as usize];
                        let copied = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1);
                        if copied > 0 {
                            let s = String::from_utf16_lossy(&buf[..copied as usize]);
                            if !s.trim().is_empty() {
                                paths.push(s);
                            }
                        }
                    }
                }
                DragFinish(hdrop);
            }
            if !paths.is_empty() {
                if let Some(app) = APP_HANDLE.get() {
                    let _ = app.emit("native-files-dropped", paths);
                }
            }
            return 0;
        }
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    unsafe fn attach_to_hwnd(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        // Revoke WebView2's OLE IDropTarget (which Windows UIPI blocks when running as Admin)
        // so Windows Explorer falls back cleanly to WM_DROPFILES.
        let _ = RevokeDragDrop(hwnd);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_DROPFILES, MSGFLT_ALLOW, std::ptr::null_mut());
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, std::ptr::null_mut());
        let _ = ChangeWindowMessageFilterEx(
            hwnd,
            WM_COPYGLOBALDATA,
            MSGFLT_ALLOW,
            std::ptr::null_mut(),
        );
        DragAcceptFiles(hwnd, 1);
        let _ = SetWindowSubclass(hwnd, drop_subclass_proc, SUBCLASS_ID, 0);
    }

    extern "system" fn enum_child_proc(child_hwnd: isize, _lparam: isize) -> i32 {
        unsafe {
            attach_to_hwnd(child_hwnd);
        }
        1
    }

    fn apply_on_window(window: &WebviewWindow) {
        let win_clone = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Ok(hwnd) = win_clone.hwnd() {
                let raw = hwnd.0 as isize;
                unsafe {
                    attach_to_hwnd(raw);
                    EnumChildWindows(raw, enum_child_proc, 0);
                }
            }
        });
    }

    pub fn install(app: AppHandle) {
        let _ = APP_HANDLE.set(app.clone());
        if let Some(window) = app.get_webview_window("main") {
            apply_on_window(&window);
            // WebView2 spawns child HWNDs asynchronously; re-attach after WebView2 initializes.
            for delay_ms in [500u64, 1500u64, 3500u64] {
                let app_c = app.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                    if let Some(w) = app_c.get_webview_window("main") {
                        apply_on_window(&w);
                    }
                });
            }
        }
    }
}

pub fn install_elevated_drop(app: AppHandle) {
    #[cfg(windows)]
    win32::install(app);
    #[cfg(not(windows))]
    let _ = app;
}
