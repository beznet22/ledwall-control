//! Shared primitives: error type and secret redaction (ARCH §12/§13).
//! Single choke point for log redaction — all logging in the workspace goes
//! through `redact` before reaching sinks/fixtures.

pub mod credstore;

use std::fmt;

/// Workspace-wide error type. Variants carry no secret material by construction:
/// callers must pass already-redacted context strings.
#[derive(Debug)]
pub enum Error {
    /// Caller-supplied validation failure (message is safe to log/display).
    Validation(String),
    /// External resource not found (device, file, display).
    NotFound(String),
    /// Transport/protocol failure (message must be pre-redacted by caller).
    Protocol(String),
    /// Operation not yet implemented (component pending its Phase 0 spike).
    NotImplemented(&'static str),
    /// Cross-boundary I/O failures.
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Validation(m) => write!(f, "validation: {m}"),
            Error::NotFound(m) => write!(f, "not found: {m}"),
            Error::Protocol(m) => write!(f, "protocol: {m}"),
            Error::NotImplemented(what) => write!(f, "not implemented: {what}"),
            Error::Io(e) => write!(f, "io: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Redact secret-bearing substrings from a log/display string.
///
/// Covers: RTMP(S) stream keys in URLs (last path segment or `?key=`),
/// `key=`/`token=`/`authkey=` query-style pairs, and long opaque tokens
/// following known secret labels. Deliberately conservative: anything
/// unsure is left alone rather than mangling diagnostics — callers pass
/// secrets through here, never raw.
pub fn redact(input: &str) -> String {
    let mut out = input.to_string();
    for pat in ["rtmps://", "rtmp://"] {
        out = redact_rtmp(&out, pat);
    }
    out = redact_labelled(&out, &["key=", "token=", "authkey=", "auth-key=", "password="]);
    out
}

fn redact_rtmp(input: &str, scheme: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(scheme) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        // URL runs until whitespace or quote.
        let end = after.find(|c: char| c.is_whitespace() || c == '"' || c == '\'').unwrap_or(after.len());
        let url = &after[..end];
        out.push_str(&redact_rtmp_url(url));
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn redact_rtmp_url(url: &str) -> String {
    // Keep scheme://host[:port]/app/ then mask the stream-key segment and any key query.
    let mut s = url.to_string();
    if let Some(q) = s.find('?') {
        s = format!("{}?key=REDACTED", &s[..q]);
        return s;
    }
    if let Some(scheme_end) = s.find("://") {
        let host_start = scheme_end + 3;
        // Path form is /<app>/<stream-key>… — keep scheme+host+app, mask the rest.
        if let Some(app_slash) = s[host_start..].find('/') {
            let app_start = host_start + app_slash + 1;
            if let Some(key_slash) = s[app_start..].find('/') {
                let key_start = app_start + key_slash + 1;
                if key_start < s.len() {
                    s.truncate(key_start);
                    s.push_str("REDACTED");
                }
            }
        }
    }
    s
}

fn redact_labelled(input: &str, labels: &[&str]) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let mut best: Option<(usize, &str)> = None;
        for lab in labels {
            if let Some(p) = rest.to_lowercase().find(lab) {
                if best.map_or(true, |(bp, _)| p < bp) {
                    best = Some((p, lab));
                }
            }
        }
        let Some((pos, lab)) = best else {
            out.push_str(rest);
            break;
        };
        let val_start = pos + lab.len();
        out.push_str(&rest[..val_start]);
        let tail = &rest[val_start..];
        let vlen = tail.find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '&' || c == ',').unwrap_or(tail.len());
        out.push_str("REDACTED");
        rest = &tail[vlen..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_rtmp_stream_key() {
        let s = redact("connecting rtmps://ingest.example.com/live/SECRETKEY123 now");
        assert!(!s.contains("SECRETKEY123"), "leaked: {s}");
        assert!(s.contains("rtmps://ingest.example.com/live/REDACTED"));
    }

    #[test]
    fn redacts_query_and_labelled_secrets() {
        let s = redact("rtmp://host/app/key?token=abc123&x=1 authkey=TSKEY-xyz done");
        assert!(!s.contains("abc123") && !s.contains("TSKEY-xyz"), "leaked: {s}");
    }

    #[test]
    fn leaves_plain_text_alone() {
        let s = redact("NovaStar link ok, 36 cards responding");
        assert_eq!(s, "NovaStar link ok, 36 cards responding");
    }
}
