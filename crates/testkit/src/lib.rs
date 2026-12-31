//! Testkit (dev-only): scrubbed fixture loading. Golden vectors live in
//! the repo-root `fixtures/` tree (no secrets — ARCH §12/§16).
//! Fake ATEM daemon / fake serial loopbacks arrive with their Phase 0
//! captures; loaders are ready for them.

use protokit::{Error, Result};
use std::path::{Path, PathBuf};

/// Locate the workspace `fixtures/` dir from a crate manifest dir
/// (crates are two levels below the repo root).
pub fn fixtures_dir(manifest_dir: &Path) -> PathBuf {
    manifest_dir.join("../..").join("fixtures")
}

/// Load a fixture file by repo-relative path (e.g. `edid/synth_edid.bin`).
pub fn load_fixture(manifest_dir: &Path, rel: &str) -> Result<Vec<u8>> {
    let p = fixtures_dir(manifest_dir).join(rel);
    std::fs::read(&p).map_err(|e| Error::NotFound(format!("fixture {}: {e}", p.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fixture_is_not_found() {
        let r = load_fixture(Path::new(env!("CARGO_MANIFEST_DIR")), "nope/missing.bin");
        assert!(matches!(r, Err(Error::NotFound(_))));
    }
}
