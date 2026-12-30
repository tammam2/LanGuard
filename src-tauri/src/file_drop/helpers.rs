use super::protocol::FolderManifestEntry;
use crate::settings::default_drops_dir;
use anyhow::Result;
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

pub fn drops_directory() -> PathBuf {
    default_drops_dir()
}

pub(super) fn text_preview(text: &str) -> String {
    let preview: String = text.chars().take(60).collect();
    if preview.is_empty() {
        "Text Snippet".to_string()
    } else {
        preview
    }
}

fn compute_file_sha256_blocking(path: PathBuf) -> Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(&path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", b);
    }
    Ok(hex)
}

pub(super) async fn compute_file_sha256(path: PathBuf) -> Option<String> {
    tokio::task::spawn_blocking(move || compute_file_sha256_blocking(path))
        .await
        .ok()
        .and_then(|r| r.ok())
}

fn is_windows_reserved_stem(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Sanitize filename for Windows while preserving Arabic and all Unicode characters.
pub fn sanitize_leaf_name(raw: &str, fallback: &str) -> String {
    let leaf = raw
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let cleaned: String = leaf
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(|c| c == ' ' || c == '.');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        fallback.to_string()
    } else if is_windows_reserved_stem(trimmed) {
        format!("_{}", trimmed)
    } else {
        trimmed.to_string()
    }
}

pub(super) fn sanitize_rel_path(rel: &str) -> PathBuf {
    let normalized = rel.replace('\\', "/");
    let mut clean = PathBuf::new();
    for comp in Path::new(&normalized).components() {
        if let Component::Normal(part) = comp {
            let safe_part = sanitize_leaf_name(&part.to_string_lossy(), "item");
            clean.push(safe_part);
        }
    }
    if clean.as_os_str().is_empty() {
        clean.push("file.bin");
    }
    clean
}

pub(super) fn sort_category_for_filename(filename: &str) -> &'static str {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "svg" => "Images",
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" | "3gp" => "Videos",
        "apk" | "apks" | "xapk" => "APKs",
        _ => "Files",
    }
}

pub(super) fn resolve_dest_path(
    base_dir: &Path,
    filename: &str,
    duplicate_policy: &str,
) -> PathBuf {
    let candidate = base_dir.join(filename);
    if duplicate_policy == "overwrite" || !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e))
        .unwrap_or_default();
    for i in 1..10_000 {
        let next = base_dir.join(format!("{} ({}){}", stem, i, ext));
        if !next.exists() {
            return next;
        }
    }
    candidate
}

pub(super) fn part_file_path(base_dir: &Path, safe_name: &str, transfer_id: &str) -> PathBuf {
    let short_id: String = transfer_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(12)
        .collect();
    base_dir.join(format!(".{}.{}.lgpart", safe_name, short_id))
}

/// Pause-aware speed and ETA calculation excluding cumulative paused time.
pub(super) fn compute_speed_eta(
    start: Instant,
    paused_total: Duration,
    session_bytes: u64,
    total_done: u64,
    total: u64,
) -> (u64, Option<u64>) {
    let active = start.elapsed().saturating_sub(paused_total);
    let elapsed = active.as_secs_f64();
    if elapsed < 0.05 || session_bytes == 0 {
        return (0, None);
    }
    let bps = (session_bytes as f64 / elapsed) as u64;
    let eta = if bps > 0 && total > total_done {
        Some((total - total_done) / bps)
    } else {
        Some(0)
    };
    (bps, eta)
}

pub(super) fn collect_folder_files(
    root: &Path,
    current: &Path,
    out: &mut Vec<(PathBuf, String, u64)>,
) -> Result<()> {
    for entry in std::fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let meta = entry.metadata()?;
        if meta.is_dir() {
            collect_folder_files(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((path, rel, meta.len()));
        }
    }
    Ok(())
}

/// Find files already present in `folder_dest` matching both relative path and exact size.
pub(super) fn collect_existing_skip_files(
    folder_dest: &Path,
    manifest: &[FolderManifestEntry],
) -> Vec<String> {
    let mut skip = Vec::new();
    for entry in manifest {
        let rel_clean = sanitize_rel_path(&entry.rel_path);
        let dest = folder_dest.join(rel_clean);
        if let Ok(meta) = std::fs::metadata(&dest) {
            if meta.is_file() && meta.len() == entry.size {
                skip.push(entry.rel_path.clone());
            }
        }
    }
    skip
}
