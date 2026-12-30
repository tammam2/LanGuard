use crate::models::AppSettings;
use anyhow::Result;
use std::path::PathBuf;

fn settings_file_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("LanGuard");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("settings.json")
}

pub fn default_device_name() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| "Gaming-PC".to_string())
}

pub fn default_drops_dir() -> PathBuf {
    let base = dirs::download_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("LanGuard Drops");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn load_settings() -> AppSettings {
    let path = settings_file_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(mut parsed) = serde_json::from_str::<AppSettings>(&raw) {
            if parsed.device_name.trim().is_empty() {
                parsed.device_name = default_device_name();
            }
            return parsed;
        }
    }
    AppSettings {
        device_name: default_device_name(),
        receive_folder: None,
        receive_policy: "always_ask".to_string(),
        duplicate_policy: "auto_rename".to_string(),
        auto_sort_subfolders: true,
        max_transfer_mbps: None,
        compression_mode: "auto".to_string(),
        allow_legacy_plaintext: true,
        allow_browser_uploads: false,
        trusted_peer_certs: std::collections::HashMap::new(),
    }
}

pub fn save_settings(settings: &AppSettings) -> Result<()> {
    let path = settings_file_path();
    let json = serde_json::to_string_pretty(settings)?;
    std::fs::write(path, json)?;
    Ok(())
}
