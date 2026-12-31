//! Update-check version comparison (ARCH §15): manual apply after OBS
//! restart; the check itself is Advanced-gated and off by default.
//! Pure semver-ish comparison for `MAJOR.MINOR.PATCH` (optional leading
//! `v`, prerelease/build suffixes ignored for ordering).

/// Parse `v1.2.3[-pre][+build]` into (major, minor, patch); missing
/// components count as 0. Returns None on empty/non-numeric major.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().strip_prefix('v').unwrap_or(s.trim());
    let core = s.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().map(|p| p.parse().unwrap_or(0)).unwrap_or(0);
    let patch: u32 = parts.next().map(|p| p.parse().unwrap_or(0)).unwrap_or(0);
    Some((major, minor, patch))
}

/// True when `latest` parses and is strictly newer than `current`.
pub fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_version(current), parse_version(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_parsing_and_ordering() {
        assert_eq!(parse_version("v0.1.0"), Some((0, 1, 0)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("2.0.0-beta.1"), Some((2, 0, 0)));
        assert_eq!(parse_version(""), None);
        assert!(is_newer("0.1.0", "0.2.0"));
        assert!(is_newer("0.9.9", "v1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("1.0.0", "garbage"));
    }
}
