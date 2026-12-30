pub(super) fn parse_semver(v: &str) -> (u64, u64, u64) {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    let clean = clean.split('-').next().unwrap_or(clean);
    let mut parts = clean.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// Extract version `X.Y.Z` directly from a filename like
/// `LanGuard-Windows-v2.0.2-Setup.exe` or `LanGuard-Windows-v2.0.2.exe`.
pub(super) fn extract_version_from_filename(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    let idx = lower.find("-v")?;
    let after = &name[idx + 2..];
    let ver: String = after
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let trimmed = ver.trim_end_matches('.');
    if trimmed.matches('.').count() >= 1
        && trimmed
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

pub fn is_newer_version(remote: &str, local: &str) -> bool {
    parse_semver(remote) > parse_semver(local)
}

/// Parses a standard `sha256sum` text file and returns the lowercase 64-hex hash
/// matching `asset_name` (supports `<hash>  <file>` and `<hash> *<file>` formats).
pub(super) fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.trim().to_lowercase();
    for line in sums_text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(raw_name) = parts.next() else {
            continue;
        };
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let cleaned = raw_name
            .trim_start_matches('*')
            .trim_start_matches("./")
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(raw_name)
            .to_lowercase();
        if cleaned == target {
            return Some(hash.to_lowercase());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_version_comparison() {
        assert!(is_newer_version("2.1.0", "2.0.5"));
        assert!(is_newer_version("v2.1.1", "2.1.0"));
        assert!(is_newer_version("3.0.0", "2.9.9"));
        assert!(!is_newer_version("2.1.0", "2.1.0"));
        assert!(!is_newer_version("2.0.5", "2.1.0"));
    }

    #[test]
    fn extract_version_from_release_assets() {
        assert_eq!(
            extract_version_from_filename("LanGuard-Windows-v2.1.0-Setup.exe"),
            Some("2.1.0".to_string())
        );
        assert_eq!(
            extract_version_from_filename("LanGuard-Windows-v2.1.0.exe"),
            Some("2.1.0".to_string())
        );
        assert_eq!(
            extract_version_from_filename("LanGuard-TV-v2.0.3.apk"),
            Some("2.0.3".to_string())
        );
        assert_eq!(extract_version_from_filename("LanGuard.exe"), None);
    }

    #[test]
    fn parse_sha256sums_entry() {
        let hash = "a".repeat(64);
        let other = "b".repeat(64);
        let txt = format!("{other}  LanGuard-TV-v2.0.3.apk\n{hash} *./LanGuard-Windows-v2.1.0.exe\n");
        assert_eq!(
            parse_sha256_for_asset(&txt, "LanGuard-Windows-v2.1.0.exe"),
            Some(hash)
        );
        assert_eq!(parse_sha256_for_asset(&txt, "missing.exe"), None);
    }
}
