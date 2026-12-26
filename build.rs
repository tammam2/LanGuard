fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        // NOTE: Do NOT embed a second MANIFEST here — gpui_platform_windows already embeds
        // manifest #1 (DPI + Common-Controls v6). Admin elevation is handled cleanly at startup
        // via Win32 IsUserAnAdmin + ShellExecuteW("runas") in src/main.rs.
        res.set("ProductName", "LanGuard");
        res.set("FileDescription", "LanGuard — Zero-Leak LAN Gaming Control Center");
        res.set("CompanyName", "Tammam Jahjah");
        res.set("LegalCopyright", "by Tammam Jahjah");
        res.compile().expect("failed to compile Windows resources");
    }
}
