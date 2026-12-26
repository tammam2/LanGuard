/// Windows helper utilities:
/// - `read_clipboard_files`: reads CF_HDROP file/folder paths copied in Windows Explorer (Ctrl+C -> Ctrl+V).
/// - `relaunch_as_admin`: restarts LanGuard elevated via UAC when the user enables Admin-only WFP/Firewall features.

#[cfg(windows)]
mod win32 {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    const CF_HDROP: u32 = 15;
    const SW_SHOWNORMAL: i32 = 1;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd_new_owner: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(format: u32) -> isize;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragQueryFileW(hdrop: isize, file_idx: u32, lpsz_file: *mut u16, cch: u32) -> u32;
        fn ShellExecuteW(
            hwnd: isize,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> isize;
    }

    pub fn read_clipboard_files() -> Vec<String> {
        let mut paths = Vec::new();
        unsafe {
            if OpenClipboard(0) == 0 {
                return paths;
            }
            let hdrop = GetClipboardData(CF_HDROP);
            if hdrop != 0 {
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
            }
            CloseClipboard();
        }
        paths
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn relaunch_as_admin() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let verb = to_wide("runas");
        let file = to_wide(&exe.to_string_lossy());
        let rc = unsafe {
            ShellExecuteW(
                0,
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if rc <= 32 {
            return Err("Elevation cancelled or failed.".to_string());
        }
        Ok(())
    }
}

pub fn read_clipboard_files() -> Vec<String> {
    #[cfg(windows)]
    {
        win32::read_clipboard_files()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn relaunch_as_admin() -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::relaunch_as_admin()
    }
    #[cfg(not(windows))]
    {
        Err("Only supported on Windows".to_string())
    }
}
