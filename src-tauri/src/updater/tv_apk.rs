use super::{build_http_client, select_release_asset, GhRelease, GITHUB_RELEASES_API};
use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

fn is_tv_apk_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with("languard-tv-v") && lower.ends_with(".apk")
}

pub fn tv_apk_cache_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("LanGuard")
        .join("cache")
}

pub fn cached_tv_apk_path() -> Option<PathBuf> {
    let dir = tv_apk_cache_dir();
    let entries = std::fs::read_dir(&dir).ok()?;

    entries
        .filter_map(|e| e.ok())
        .filter_map(|entry| {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !is_tv_apk_name(&file_name) {
                return None;
            }
            let meta = entry.metadata().ok()?;
            if !meta.is_file() || meta.len() == 0 {
                return None;
            }
            Some((meta.modified().ok(), file_name, entry.path()))
        })
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
        .map(|(_, _, path)| path)
}

fn cleanup_old_tv_apks(dir: &Path, keep_name: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if name != keep_name && is_tv_apk_name(&name) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub async fn download_tv_apk_to_cache() -> Result<PathBuf> {
    let api_client = build_http_client(Some(15))?;
    let resp = api_client.get(GITHUB_RELEASES_API).send().await?;
    if !resp.status().is_success() {
        return Err(anyhow!("GitHub API HTTP {}", resp.status()));
    }

    let releases: Vec<GhRelease> = resp.json().await?;
    let (_, asset, _, _) = select_release_asset(&releases, |assets| {
        assets.iter().find(|a| is_tv_apk_name(&a.name))
    })
    .ok_or_else(|| anyhow!("No LanGuard TV APK release asset found on GitHub."))?;

    let asset_name = Path::new(&asset.name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| anyhow!("Invalid TV APK asset filename: {}", asset.name))?;
    let download_url = asset.browser_download_url.clone();

    let cache_dir = tv_apk_cache_dir();
    std::fs::create_dir_all(&cache_dir)?;

    let dest_path = cache_dir.join(&asset_name);
    let part_path = cache_dir.join(format!("{}.part", asset_name));

    let dl_client = build_http_client(None)?;
    let dl_resp = dl_client.get(&download_url).send().await?;
    if !dl_resp.status().is_success() {
        return Err(anyhow!("TV APK download failed (HTTP {})", dl_resp.status()));
    }

    let stream_res: Result<()> = async {
        let mut file = tokio::fs::File::create(&part_path).await?;
        let mut stream = dl_resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            file.write_all(&bytes).await?;
        }
        file.flush().await?;
        drop(file);
        if dest_path.exists() {
            let _ = tokio::fs::remove_file(&dest_path).await;
        }
        tokio::fs::rename(&part_path, &dest_path).await?;
        Ok(())
    }
    .await;

    if let Err(e) = stream_res {
        let _ = std::fs::remove_file(&part_path);
        return Err(e);
    }

    cleanup_old_tv_apks(&cache_dir, &asset_name);
    Ok(dest_path)
}
