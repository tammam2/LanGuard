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
