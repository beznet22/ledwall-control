//! Sync Check (ARCH §8/§9): compares OBS profile video settings and the
//! EDID override state against the chosen wall size at locked 60 fps.
//! Pure evaluation — the shim supplies profile values (frontend config)
//! and the EDID override flag (helper status); this module decides.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncReport {
    pub ok: bool,
    pub issues: Vec<String>,
    pub profile_width: u32,
    pub profile_height: u32,
    pub wall_width: u32,
    pub wall_height: u32,
}

pub fn evaluate_sync(
    profile_width: u32,
    profile_height: u32,
    fps_num: u32,
    fps_den: u32,
    wall_width: u32,
    wall_height: u32,
    edid_override_on: Option<bool>,
) -> SyncReport {
    let mut issues = Vec::new();
    if profile_width != wall_width || profile_height != wall_height {
        issues.push(format!(
            "OBS canvas {profile_width}x{profile_height} != wall {wall_width}x{wall_height}"
        ));
    }
    if fps_num != 60 || fps_den != 1 {
        issues.push(format!("OBS frame rate {fps_num}/{fps_den} != 60/1 (locked)"));
    }
    match edid_override_on {
        Some(true) => {}
        Some(false) => issues.push(format!(
            "EDID override off: Windows may not offer {wall_width}x{wall_height}@60"
        )),
        None => issues.push("EDID status unknown: run the EDID status check".to_string()),
    }
    SyncReport {
        ok: issues.is_empty(),
        issues,
        profile_width,
        profile_height,
        wall_width,
        wall_height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_aligned_is_ok() {
        let r = evaluate_sync(2304, 512, 60, 1, 2304, 512, Some(true));
        assert!(r.ok && r.issues.is_empty());
    }

    #[test]
    fn each_mismatch_reported() {
        let r = evaluate_sync(1920, 1080, 30, 1, 2304, 512, Some(false));
        assert!(!r.ok);
        assert_eq!(r.issues.len(), 3);
        assert!(r.issues[0].contains("canvas"));
        assert!(r.issues[1].contains("60/1"));
        assert!(r.issues[2].contains("EDID override off"));
    }

    #[test]
    fn unknown_edid_is_an_issue() {
        let r = evaluate_sync(2304, 512, 60, 1, 2304, 512, None);
        assert!(!r.ok);
        assert!(r.issues.iter().any(|i| i.contains("unknown")));
    }
}
