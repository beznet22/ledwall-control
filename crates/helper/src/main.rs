//! LED Wall Control EDID helper — one-shot elevated CLI (ARCH §9.2).
//!
//! Fixed surface: `apply --timings w:h:Hz,… [--match substr]` |
//! `reset [--match substr]` | `status [--match substr]`.
//! Stdout is a single JSON line; exit codes: 0 ok, 2 validation,
//! 3 not-found (no matching monitor/EDID), 4 elevated-operation failure.
//!
//! Windows backend mirrors the proven setup-app path (led-l2-protocols
//! `setup/edid.ts`): find the Enum\DISPLAY instance matching `NOVE45E`
//! (configurable via --match), build EDID_OVERRIDE blocks with
//! `edid-core` (byte-parity with CRU/TS), import via `reg.exe`, then
//! restart the display driver via `pnputil`. Writes need elevation —
//! the plugin launches this helper elevated; failures exit 4.

use std::process::ExitCode;

const DEFAULT_MATCH: &str = "NOVE45E";

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

struct Parsed {
    cmd: String,
    specs: Option<Vec<edid_core::TimingSpec>>,
    pattern: String,
}

fn parse_args(args: &[String]) -> Result<Parsed, (i32, String)> {
    let cmd = args.get(1).cloned().unwrap_or_default();
    if cmd.is_empty() {
        return Err((2, "subcommand required: apply|reset|status".into()));
    }
    if !matches!(cmd.as_str(), "apply" | "reset" | "status") {
        return Err((2, format!("unknown subcommand '{cmd}' (allowed: apply|reset|status)")));
    }
    let mut timings: Option<String> = None;
    let mut pattern = DEFAULT_MATCH.to_string();
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--timings" => {
                timings = args.get(i + 1).cloned();
                i += 2;
            }
            "--match" => {
                pattern = args
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| (2, "--match <substr> requires a value".to_string()))?;
                i += 2;
            }
            other => return Err((2, format!("unknown argument '{other}'"))),
        }
    }
    let specs = if cmd == "apply" {
        let t = timings.ok_or_else(|| (2, "--timings <w:h:Hz,…> required for apply".to_string()))?;
        Some(edid_core::parse_timings(&t).map_err(|e| (2, e.to_string()))?)
    } else {
        None
    };
    Ok(Parsed { cmd, specs, pattern })
}

fn err_json(msg: &str) -> String {
    format!("{{\"status\":\"error\",\"detail\":\"{}\"}}", json_escape(&protokit::redact(msg)))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match parse_args(&args) {
        Ok(parsed) => {
            let (code, json) = backend::run(&parsed);
            println!("{json}");
            ExitCode::from(code as u8)
        }
        Err((code, msg)) => {
            println!("{}", err_json(&msg));
            ExitCode::from(code as u8)
        }
    }
}

mod backend {
    use super::*;

    #[cfg(windows)]
    pub fn run(parsed: &Parsed) -> (i32, String) {
        imp::run(parsed)
    }

    #[cfg(not(windows))]
    pub fn run(parsed: &Parsed) -> (i32, String) {
        (
            4,
            format!(
                "{{\"command\":\"{}\",\"status\":\"not_implemented\",\"detail\":\"EDID registry backend is Windows-only in v0.2; Linux/macOS paths land per ARCH §9.2\"}}",
                json_escape(&parsed.cmd)
            ),
        )
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::process::Command;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    const DISPLAY_ROOT: &str = "SYSTEM\\CurrentControlSet\\Enum\\DISPLAY";

    pub struct Device {
        /// HKLM-relative enum path of the instance key.
        enum_path: String,
        matched: bool,
        edid: Option<Vec<u8>>,
        override_present: bool,
    }

    pub fn enumerate_devices(pattern: &str) -> Vec<Device> {
        let root = RegKey::predef(HKEY_LOCAL_MACHINE);
        let Ok(display) = root.open_subkey(DISPLAY_ROOT) else {
            return Vec::new();
        };
        let pat = pattern.to_ascii_lowercase();
        let mut out = Vec::new();
        for dev_name in display.enum_keys().flatten() {
            let Ok(dev_key) = display.open_subkey(&dev_name) else { continue };
            for inst_name in dev_key.enum_keys().flatten() {
                let enum_path = format!("{DISPLAY_ROOT}\\{dev_name}\\{inst_name}");
                let matched = dev_name.to_ascii_lowercase().contains(&pat)
                    || inst_name.to_ascii_lowercase().contains(&pat);
                let (edid, override_present) = match dev_key.open_subkey(&inst_name) {
                    Ok(inst_key) => match inst_key.open_subkey("Device Parameters") {
                        Ok(params) => {
                            let edid: Option<Vec<u8>> =
                                params.get_raw_value("EDID").ok().map(|v| v.bytes);
                            let override_present = params.open_subkey("EDID_OVERRIDE").is_ok();
                            (edid, override_present)
                        }
                        Err(_) => (None, false),
                    },
                    Err(_) => (None, false),
                };
                out.push(Device { enum_path, matched, edid, override_present });
            }
        }
        out
    }

    fn find_target<'a>(devices: &'a [Device]) -> Option<&'a Device> {
        devices
            .iter()
            .find(|d| d.matched && d.edid.as_ref().map(|e| e.len() >= 128).unwrap_or(false))
    }

    /// HKLM-relative path → `HKLM\...` form reg.exe expects.
    fn reg_key(enum_path: &str) -> String {
        format!("HKLM\\{enum_path}\\Device Parameters\\EDID_OVERRIDE")
    }

    fn reg_key_hklm_full(enum_path: &str) -> String {
        format!("HKEY_LOCAL_MACHINE\\{enum_path}\\Device Parameters\\EDID_OVERRIDE")
    }

    /// Display-driver restart via the proven PowerShell snippet
    /// (Get-PnpDevice → pnputil /restart-device). Returns success.
    fn restart_display_driver() -> bool {
        let script = "$d = Get-PnpDevice -Class Display -PresentOnly -ErrorAction SilentlyContinue | Select-Object -First 1\n\
                      if ($d) { & pnputil.exe /restart-device $d.InstanceId }";
        Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn reg_delete(key: &str) -> bool {
        Command::new("reg.exe")
            .args(["delete", key, "/f"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub fn run(parsed: &Parsed) -> (i32, String) {
        let devices = enumerate_devices(&parsed.pattern);
        match parsed.cmd.as_str() {
            "status" => {
                let items: Vec<String> = devices
                    .iter()
                    .map(|d| {
                        format!(
                            "{{\"instance\":\"{}\",\"matched\":{},\"edid_bytes\":{},\"override_on\":{}}}",
                            json_escape(&d.enum_path),
                            d.matched,
                            d.edid.as_ref().map(|e| e.len()).unwrap_or(0),
                            d.override_present
                        )
                    })
                    .collect();
                let code = if devices.is_empty() { 3 } else { 0 };
                (
                    code,
                    format!(
                        "{{\"command\":\"status\",\"status\":\"{}\",\"pattern\":\"{}\",\"devices\":[{}]}}",
                        if devices.is_empty() { "not_found" } else { "ok" },
                        json_escape(&parsed.pattern),
                        items.join(",")
                    ),
                )
            }
            "apply" => {
                let specs = parsed.specs.as_ref().expect("apply requires specs");
                let Some(dev) = find_target(&devices) else {
                    return (
                        3,
                        format!(
                            "{{\"command\":\"apply\",\"status\":\"error\",\"detail\":\"no matching display with EDID for pattern '{}' (is the NovaStar HDMI detected?)\"}}",
                            json_escape(&parsed.pattern)
                        ),
                    );
                };
                let edid = dev.edid.clone().unwrap();
                let fragment = match edid_core::emit_reg(&edid, &reg_key_hklm_full(&dev.enum_path), specs) {
                    Ok(f) => f,
                    Err(e) => return (4, format!("{{\"command\":\"apply\",\"status\":\"error\",\"detail\":\"{}\"}}", json_escape(&e.to_string()))),
                };
                let reg_path = std::env::temp_dir().join("ledwall-edid-override.reg");
                let crlf = fragment.replace("\r\n", "\n").replace('\n', "\r\n");
                if std::fs::write(&reg_path, &crlf).is_err() {
                    return (4, "{\"command\":\"apply\",\"status\":\"error\",\"detail\":\"temp .reg write failed\"}".to_string());
                }
                let key = reg_key(&dev.enum_path);
                let _ = reg_delete(&key); // mirror proven flow: clear stale override first
                let imported = Command::new("reg.exe")
                    .args(["import", &reg_path.to_string_lossy()])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                let _ = std::fs::remove_file(&reg_path);
                if !imported {
                    return (
                        4,
                        format!(
                            "{{\"command\":\"apply\",\"status\":\"error\",\"instance\":\"{}\",\"detail\":\"reg import failed - helper must run elevated\"}}",
                            json_escape(&dev.enum_path)
                        ),
                    );
                }
                let restarted = restart_display_driver();
                (
                    0,
                    format!(
                        "{{\"command\":\"apply\",\"status\":\"ok\",\"instance\":\"{}\",\"timings\":{},\"driver_restart\":{},\"detail\":\"EDID_OVERRIDE written; timing active after driver restart (or reboot)\"}}",
                        json_escape(&dev.enum_path),
                        specs.len(),
                        restarted
                    ),
                )
            }
            "reset" => {
                let Some(dev) = find_target(&devices) else {
                    return (
                        3,
                        format!(
                            "{{\"command\":\"reset\",\"status\":\"error\",\"detail\":\"no matching display with EDID for pattern '{}'\"}}",
                            json_escape(&parsed.pattern)
                        ),
                    );
                };
                if !dev.override_present {
                    return (
                        0,
                        format!(
                            "{{\"command\":\"reset\",\"status\":\"ok\",\"instance\":\"{}\",\"detail\":\"no EDID_OVERRIDE present - nothing to remove\"}}",
                            json_escape(&dev.enum_path)
                        ),
                    );
                }
                if !reg_delete(&reg_key(&dev.enum_path)) {
                    return (
                        4,
                        format!(
                            "{{\"command\":\"reset\",\"status\":\"error\",\"instance\":\"{}\",\"detail\":\"reg delete failed - helper must run elevated\"}}",
                            json_escape(&dev.enum_path)
                        ),
                    );
                }
                let restarted = restart_display_driver();
                (
                    0,
                    format!(
                        "{{\"command\":\"reset\",\"status\":\"ok\",\"instance\":\"{}\",\"driver_restart\":{},\"detail\":\"EDID_OVERRIDE removed\"}}",
                        json_escape(&dev.enum_path),
                        restarted
                    ),
                )
            }
            _ => unreachable!("cmd validated in parse_args"),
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

    #[test]
    fn match_pattern_parsing() {
        let p = parse_args(&["h".into(), "status".into(), "--match".into(), "NOVE45E".into()]).unwrap();
        assert_eq!(p.pattern, "NOVE45E");
        let p2 = parse_args(&["h".into(), "reset".into()]).unwrap();
        assert_eq!(p2.pattern, DEFAULT_MATCH);
        assert!(parse_args(&["h".into(), "status".into(), "--match".into()]).is_err());
        assert!(parse_args(&["h".into(), "status".into(), "--bogus".into()]).is_err());
    }
}
