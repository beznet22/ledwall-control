//! Testkit (dev-only): scrubbed fixture loading (ARCH §12/§16).
//!
//! Golden vectors live in the repo-root `fixtures/` tree (no secrets).
//! ATEM oracle captures are stored as JSONL session logs — one frame per
//! line: `{"dir":"in"|"out","hex":"<packet bytes hex>"}` plus optional
//! `{"note":"..."}` lines. Every capture passes through [`scrub_text`]
//! (protokit redaction) and [`assert_no_secrets`] before it may be
//! committed; frame hex itself carries no keys (stream keys live in
//! Streaming* state strings, which the scrubber masks).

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

/// Scrub secret-bearing substrings from capture text (delegates to the
/// workspace single choke point, protokit::redact).
pub fn scrub_text(text: &str) -> String {
    protokit::redact(text)
}

/// Return the labels whose values look like secrets in `text`
/// (empty = clean). A fixture is committable only when this is empty.
pub fn find_secret_labels(text: &str) -> Vec<&'static str> {
    const LABELS: [&str; 6] = ["key=", "token=", "authkey=", "auth-key=", "password=", "rtmp"];
    let lower = text.to_lowercase();
    LABELS
        .iter()
        .copied()
        .filter(|lab| {
            if *lab == "rtmp" {
                // An rtmp(s) URL whose redacted form differs carried a key.
                protokit::redact(text) != text && lower.contains("rtmp")
            } else {
                lower.contains(lab)
            }
        })
        .collect()
}

pub fn assert_no_secrets(text: &str, what: &str) -> Result<()> {
    let found = find_secret_labels(text);
    if found.is_empty() {
        Ok(())
    } else {
        Err(Error::Validation(format!("{what} contains secret-like labels {found:?}; scrub before committing")))
    }
}

/// Decode an even-length hex string (frames in captures).
pub fn decode_hex(s: &str) -> Result<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 {
        return Err(Error::Validation("odd-length hex string".into()));
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    let val = |c: u8| -> Result<u8> {
        match c {
            b'0'..=b'9' => Ok(c - b'0'),
            b'a'..=b'f' => Ok(c - b'a' + 10),
            b'A'..=b'F' => Ok(c - b'A' + 10),
            _ => Err(Error::Validation(format!("invalid hex byte '{}'", c as char))),
        }
    };
    for i in (0..bytes.len()).step_by(2) {
        out.push((val(bytes[i])? << 4) | val(bytes[i + 1])?);
    }
    Ok(out)
}

/// Direction of a captured ATEM frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameDir {
    /// Switcher → client (daemon responses/state).
    In,
    /// Client → switcher (commands).
    Out,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedFrame {
    pub dir: FrameDir,
    pub bytes: Vec<u8>,
}

/// Parse a JSONL ATEM session capture. Note lines (`{"note":...}`) and
/// blank lines are skipped; frame lines must carry `dir` + `hex`.
pub fn parse_session_jsonl(text: &str) -> Result<Vec<CapturedFrame>> {
    assert_no_secrets(text, "session capture")?;
    let mut out = Vec::new();
    for (lineno, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let v: serde_json::Value =
            serde_json::from_str(line).map_err(|e| Error::Validation(format!("line {}: {e}", lineno + 1)))?;
        if v.get("note").is_some() {
            continue;
        }
        let dir = match v.get("dir").and_then(|d| d.as_str()) {
            Some("in") => FrameDir::In,
            Some("out") => FrameDir::Out,
            other => return Err(Error::Validation(format!("line {}: bad dir {other:?}", lineno + 1))),
        };
        let hex = v
            .get("hex")
            .and_then(|h| h.as_str())
            .ok_or_else(|| Error::Validation(format!("line {}: missing hex", lineno + 1)))?;
        let bytes = decode_hex(hex).map_err(|e| Error::Validation(format!("line {}: {e}", lineno + 1)))?;
        out.push(CapturedFrame { dir, bytes });
    }
    Ok(out)
}

/// Load + parse a session capture from a fixture path.
pub fn load_atem_session(manifest_dir: &Path, rel: &str) -> Result<Vec<CapturedFrame>> {
    let raw = load_fixture(manifest_dir, rel)?;
    let text = String::from_utf8(raw).map_err(|e| Error::Validation(format!("capture not UTF-8: {e}")))?;
    parse_session_jsonl(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fixture_is_not_found() {
        let r = load_fixture(Path::new(env!("CARGO_MANIFEST_DIR")), "nope/missing.bin");
        assert!(matches!(r, Err(Error::NotFound(_))));
    }

    #[test]
    fn scrub_and_secret_scan() {
        let dirty = "streaming rtmps://ingest.example.com/live/SECRETKEY123 key=abc";
        assert!(!find_secret_labels(dirty).is_empty());
        assert!(assert_no_secrets(dirty, "capture").is_err());
        let clean = scrub_text(dirty);
        assert!(!clean.contains("SECRETKEY123"));
        assert!(find_secret_labels(&clean).iter().all(|l| *l != "rtmp"), "redacted URL still flagged: {clean}");
    }

    #[test]
    fn session_jsonl_roundtrip() {
        let text = "\
{\"note\":\"handshake\"}\n\
{\"dir\":\"in\",\"hex\":\"00\"}\n\
{\"dir\":\"out\",\"hex\":\"DEADBEEF\"}\n";
        let frames = parse_session_jsonl(text).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0], CapturedFrame { dir: FrameDir::In, bytes: vec![0x00] });
        assert_eq!(frames[1].bytes, vec![0xDE, 0xAD, 0xBE, 0xEF]);
        assert!(parse_session_jsonl("{\"dir\":\"sideways\",\"hex\":\"00\"}").is_err());
        assert!(parse_session_jsonl("{\"dir\":\"in\",\"hex\":\"0\"}").is_err());
        assert!(parse_session_jsonl("{\"dir\":\"in\"}").is_err());
        assert!(parse_session_jsonl("not json").is_err());
    }

    #[test]
    fn hex_decode_edges() {
        assert_eq!(decode_hex("").unwrap(), Vec::<u8>::new());
        assert_eq!(decode_hex("Aa09").unwrap(), vec![0xAA, 0x09]);
        assert!(decode_hex("zz").is_err());
        assert!(decode_hex("abc").is_err());
    }
}
