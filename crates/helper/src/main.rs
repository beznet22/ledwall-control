//! LED Wall Control EDID helper — one-shot elevated CLI (ARCH §9.2).
//!
//! Fixed surface: `apply --timings w:h:Hz,…` | `reset` | `status`.
//! Stdout is a single JSON line; exit codes: 0 ok, 2 validation,
//! 3 not-found (monitor), 4 elevated-operation failure.
//!
//! STATUS (M0): argument validation + JSON contract implemented and
//! tested; the Windows registry/driver backend lands with the v0.2 slice
//! (needs the elevated test machine pass — see PROGRESS.md).

use std::process::ExitCode;

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn parse_args(args: &[String]) -> Result<(String, Option<Vec<edid_core::TimingSpec>>), (i32, String)> {
    let cmd = args.get(1).cloned().unwrap_or_default();
    match cmd.as_str() {
        "apply" => {
            let mut timings: Option<String> = None;
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--timings" {
                    timings = args.get(i + 1).cloned();
                    i += 2;
                } else {
                    return Err((2, format!("unknown argument '{}'", args[i])));
                }
            }
            let Some(t) = timings else {
                return Err((2, "--timings <w:h:Hz,…> required for apply".into()));
            };
            match edid_core::parse_timings(&t) {
                Ok(specs) => Ok((cmd, Some(specs))),
                Err(e) => Err((2, e.to_string())),
            }
        }
        "reset" | "status" => Ok((cmd, None)),
        "" => Err((2, "subcommand required: apply|reset|status".into())),
        other => Err((2, format!("unknown subcommand '{other}' (allowed: apply|reset|status)"))),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match parse_args(&args) {
        Ok((cmd, specs)) => {
            // Backend lands in v0.2; contract is frozen now.
            let n = specs.map(|s| s.len()).unwrap_or(0);
            println!(
                "{{\"command\":\"{}\",\"status\":\"not_implemented\",\"timings\":{n},\"detail\":\"EDID backend lands in v0.2 (ARCH §9.2)\"}}",
                json_escape(&cmd)
            );
            ExitCode::from(4)
        }
        Err((code, msg)) => {
            println!("{{\"status\":\"error\",\"detail\":\"{}\"}}", json_escape(&protokit::redact(&msg)));
            ExitCode::from(code as u8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_requires_valid_timings() {
        let ok = parse_args(&["h".into(), "apply".into(), "--timings".into(), "2304:512:60".into()]);
        assert!(ok.is_ok());
        assert!(parse_args(&["h".into(), "apply".into()]).is_err());
        assert!(parse_args(&["h".into(), "apply".into(), "--timings".into(), "1:2:3".into()]).is_err());
        assert!(parse_args(&["h".into(), "bogus".into()]).is_err());
        assert!(parse_args(&["h".into(), "status".into()]).is_ok());
    }
}
