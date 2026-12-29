#[cfg(windows)]
use anyhow::Result;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;

/// Reads `HKLM\Software\LanGuard\InstallDir` (written by our NSIS installer,
/// even when the user picks a custom directory) using native Win32 Registry APIs.
#[cfg(windows)]
fn read_installed_dir_from_registry() -> Option<PathBuf> {
    use windows::core::w;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
        KEY_WOW64_32KEY, KEY_WOW64_64KEY, REG_VALUE_TYPE,
    };

    // Check both 64-bit registry and legacy 32-bit WOW6432Node (written by pre-2.0.4 NSIS installers)
    for sam in [KEY_READ | KEY_WOW64_64KEY, KEY_READ | KEY_WOW64_32KEY] {
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                w!("Software\\LanGuard"),
                0,
                sam,
                &mut hkey,
            )
            .is_err()
            {
                continue;
            }
            let mut buf = vec![0u16; 520];
            let mut cb_data = (buf.len() * 2) as u32;
            let mut typ = REG_VALUE_TYPE(0);
            let res = RegQueryValueExW(
                hkey,
                w!("InstallDir"),
                None,
                Some(&mut typ),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut cb_data),
            );
            let _ = RegCloseKey(hkey);
            if res.is_err() || cb_data < 2 {
                continue;
            }
            let wchar_len = (cb_data as usize) / 2;
            let slice = &buf[..wchar_len.min(buf.len())];
            let nul_pos = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
            let s = String::from_utf16_lossy(&slice[..nul_pos]).trim().to_string();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn read_installed_dir_from_registry() -> Option<PathBuf> {
    None
}

/// Returns `true` if the currently running `LanGuard.exe` resides inside the
/// recorded NSIS `InstallDir` (installed mode), or `false` if running portable.
pub fn is_installed_mode() -> bool {
    let Ok(cur_exe) = std::env::current_exe() else {
        return false;
    };
    let cur_str = cur_exe
        .to_string_lossy()
        .replace('/', "\\")
        .to_lowercase();

    if let Some(install_dir) = read_installed_dir_from_registry() {
        let dir_str = install_dir
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase();
        if !dir_str.is_empty() && cur_str.starts_with(&dir_str) {
            return true;
        }
    }

    // Fallback: if Uninstall.exe sits next to LanGuard.exe or exe is in Program Files, treat as installed
    if cur_exe
        .parent()
        .map(|d| d.join("Uninstall.exe").exists())
        .unwrap_or(false)
    {
        return true;
    }
    cur_str.contains("\\program files\\") || cur_str.contains("\\program files (x86)\\")
}

/// Launch NSIS Setup silently (/S) with UAC elevation: kills all instances,
/// updates in-place, and auto-relaunches. Returns `false` if elevation failed.
#[cfg(windows)]
pub(super) fn launch_setup_elevated(target_file: &Path) -> bool {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let file_w = HSTRING::from(target_file.as_os_str());
    let rc = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("runas"),
            PCWSTR(file_w.as_ptr()),
            w!("/S"),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    (rc.0 as isize) > 32
}

/// Portable mode: kill ALL running LanGuard.exe instances, retry copy, then relaunch.
#[cfg(windows)]
pub(super) fn spawn_portable_updater(target_file: &Path, update_dir: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let current_exe = std::env::current_exe()?;
    let exe_name = current_exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "LanGuard.exe".to_string());
    let script_path = update_dir.join("apply_update.cmd");
    let script = format!(
        "@echo off\r\n\
         timeout /t 1 /nobreak >nul\r\n\
         taskkill /F /IM \"{exe_name}\" >nul 2>&1\r\n\
         taskkill /F /IM \"LanGuard.exe\" >nul 2>&1\r\n\
         set tries=0\r\n\
         :retry\r\n\
         set /a tries+=1\r\n\
         copy /Y \"{new}\" \"{cur}\" >nul 2>&1\r\n\
         if errorlevel 1 (\r\n\
           if %tries% LSS 10 (\r\n\
             timeout /t 1 /nobreak >nul\r\n\
             goto retry\r\n\
           )\r\n\
         )\r\n\
         start \"\" \"{cur}\"\r\n\
         del /f /q \"{new}\" >nul 2>&1\r\n\
         del /f /q \"%~f0\" >nul 2>&1\r\n",
        exe_name = exe_name,
        new = target_file.to_string_lossy(),
        cur = current_exe.to_string_lossy(),
    );
    std::fs::write(&script_path, script)?;
    std::process::Command::new("cmd.exe")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}
