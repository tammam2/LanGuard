fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set_manifest_file("app.manifest");
        res.set("ProductName", "LanGuard");
        res.set("FileDescription", "LanGuard — Zero-Leak LAN Gaming Control Center");
        res.set("CompanyName", "Tammam Jahjah");
        res.set("LegalCopyright", "by Tammam Jahjah");
        res.compile().expect("failed to compile Windows resources");
    }
}
