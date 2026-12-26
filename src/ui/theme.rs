use gpui::{rgb, Rgba};

pub fn bg_app() -> Rgba {
    rgb(0x090d16)
}
pub fn bg_sidebar() -> Rgba {
    rgb(0x0c1220)
}
pub fn bg_card() -> Rgba {
    rgb(0x111827)
}
pub fn bg_elevated() -> Rgba {
    rgb(0x162033)
}
pub fn bg_input() -> Rgba {
    rgb(0x0b101d)
}
pub fn border_subtle() -> Rgba {
    rgb(0x1e293b)
}
pub fn text_primary() -> Rgba {
    rgb(0xf1f5f9)
}
pub fn text_muted() -> Rgba {
    rgb(0x94a3b8)
}
pub fn text_faint() -> Rgba {
    rgb(0x64748b)
}
pub fn emerald() -> Rgba {
    rgb(0x10b981)
}
pub fn emerald_bright() -> Rgba {
    rgb(0x34d399)
}
pub fn emerald_bg() -> Rgba {
    rgb(0x0b2a22)
}
pub fn cyan() -> Rgba {
    rgb(0x0ea5e9)
}
pub fn cyan_bg() -> Rgba {
    rgb(0x0c2436)
}
pub fn amber() -> Rgba {
    rgb(0xf59e0b)
}
pub fn amber_bg() -> Rgba {
    rgb(0x261d0e)
}
pub fn rose() -> Rgba {
    rgb(0xf43f5e)
}
pub fn rose_bg() -> Rgba {
    rgb(0x2b111a)
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

pub fn format_speed(bps: u64) -> String {
    if bps == 0 {
        "0 KB/s".to_string()
    } else if bps < 1024 * 1024 {
        format!("{:.1} KB/s", bps as f64 / 1024.0)
    } else {
        format!("{:.1} MB/s", bps as f64 / (1024.0 * 1024.0))
    }
}

pub fn format_eta(eta_secs: Option<u64>) -> String {
    match eta_secs {
        Some(s) if s > 0 => {
            if s < 60 {
                format!("{}s left", s)
            } else {
                format!("{}m {}s left", s / 60, s % 60)
            }
        }
        _ => String::new(),
    }
}

pub fn path_leaf(path: &str) -> String {
    path.replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .to_string()
}
