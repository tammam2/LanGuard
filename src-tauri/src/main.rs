#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Keep WebView2 RAM flat and low: single renderer process, no background networking/extensions/shader disk cache
    #[cfg(windows)]
    {
        if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
            std::env::set_var(
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                "--disable-gpu-shader-disk-cache --disable-extensions --disable-background-networking --renderer-process-limit=1 --disable-features=Translate,msEdgeSidebarV2,msHubApps",
            );
        }
    }

    languard_lib::run();
}
