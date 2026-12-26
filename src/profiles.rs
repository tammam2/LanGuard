use crate::models::GameProfile;
use std::path::PathBuf;

fn profiles_path() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("LanGuard");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("game_profiles.json")
}

pub fn default_profiles() -> Vec<GameProfile> {
    vec![
        GameProfile {
            id: "preset-minecraft".to_string(),
            name: "Minecraft (Java / Bedrock)".to_string(),
            exe_path: r"C:\Program Files (x86)\Minecraft Launcher\MinecraftLauncher.exe".to_string(),
            lan_ports: vec![25565, 19132, 4445],
            needs_auth_peek: true,
            auth_launcher: Some("MinecraftLauncher.exe".to_string()),
            unblocked_in_session: false,
        },
        GameProfile {
            id: "preset-terraria".to_string(),
            name: "Terraria".to_string(),
            exe_path: r"C:\Program Files (x86)\Steam\steamapps\common\Terraria\Terraria.exe".to_string(),
            lan_ports: vec![7777],
            needs_auth_peek: false,
            auth_launcher: Some("steam.exe".to_string()),
            unblocked_in_session: false,
        },
        GameProfile {
            id: "preset-cs2".to_string(),
            name: "Counter-Strike 2 / Source".to_string(),
            exe_path: r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe".to_string(),
            lan_ports: vec![27015],
            needs_auth_peek: true,
            auth_launcher: Some("steam.exe".to_string()),
            unblocked_in_session: false,
        },
        GameProfile {
            id: "preset-scrap-mechanic".to_string(),
            name: "Scrap Mechanic".to_string(),
            exe_path: r"C:\Program Files (x86)\Steam\steamapps\common\Scrap Mechanic\Release\ScrapMechanic.exe".to_string(),
            lan_ports: vec![27015],
            needs_auth_peek: true,
            auth_launcher: Some("steam.exe".to_string()),
            unblocked_in_session: false,
        },
    ]
}

pub fn load_profiles() -> Vec<GameProfile> {
    let path = profiles_path();
    if let Ok(content) = std::fs::read_to_string(&path) {
        if let Ok(list) = serde_json::from_str::<Vec<GameProfile>>(&content) {
            return list;
        }
    }
    let defaults = default_profiles();
    let _ = save_profiles(&defaults);
    defaults
}

pub fn save_profiles(profiles: &[GameProfile]) -> anyhow::Result<()> {
    let path = profiles_path();
    let json = serde_json::to_string_pretty(profiles)?;
    std::fs::write(path, json)?;
    Ok(())
}
