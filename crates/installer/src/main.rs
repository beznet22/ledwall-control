//! LED Wall Control standalone installer (ARCH §15).
//!
//! Copies the plugin payload (`ledwall-control/` folder containing the
//! module binary + `data/`) into the OBS 33 plugin directory for the
//! current OS, guarded by an OBS-closed check and verifying SHA-256 of
//! every copied file. Exit codes: 0 ok, 2 usage, 3 blocked (OBS running),
//! 4 payload/copy failure.
//!
//! CLI: `--version` | `[--dry-run] [--payload <dir>] [--dest <plugins-dir>]`
//! Payload default: `ledwall-control/` beside this executable.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sha2::{Digest, Sha256};

pub const PLUGIN_NAME: &str = "ledwall-control";
const MODULE_FILES: [&str; 3] = ["ledwall-control.dll", "ledwall-control.so", "ledwall-control.dylib"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
    Macos,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Linux
        }
    }
}

/// OBS 33 plugin root for an OS (fact-checked against OBS 33.0.3,
/// ARCH §15): Windows honours `OBS_PLUGINS_PATH` (user path) else
/// `C:\ProgramData\obs-studio\plugins`; Linux honours XDG data home;
/// macOS uses Library/Application Support. `%APPDATA%` is not searched
/// on Windows.
pub fn plugins_dir(os: Os, env: &dyn Fn(&str) -> Option<String>, home: &Path) -> PathBuf {
    match os {
        Os::Windows => {
            if let Some(p) = env("OBS_PLUGINS_PATH").filter(|s| !s.is_empty()) {
                return PathBuf::from(p);
            }
            if let Some(pd) = env("ProgramData").filter(|s| !s.is_empty()) {
                return Path::new(&pd).join("obs-studio").join("plugins");
            }
            PathBuf::from(r"C:\ProgramData\obs-studio\plugins")
        }
        Os::Linux => {
            let base = env("XDG_DATA_HOME")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local").join("share"));
            base.join("obs-studio").join("plugins")
        }
        Os::Macos => home
            .join("Library")
            .join("Application Support")
            .join("obs-studio")
            .join("plugins"),
    }
}

pub fn default_plugins_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    plugins_dir(Os::current(), &|k| std::env::var(k).ok(), &home)
}

pub fn default_payload_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("ledwall-installer"));
    exe.parent()
        .map(|p| p.join(PLUGIN_NAME))
        .unwrap_or_else(|| PathBuf::from(PLUGIN_NAME))
}

/// Is OBS running? (Best-effort process check per OS; false on failure —
/// the copy itself will fail loudly if the DLL is locked.)
pub fn obs_running() -> bool {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq obs64.exe", "/NH"])
            .output();
        if let Ok(o) = out {
            let s = String::from_utf8_lossy(&o.stdout).to_lowercase();
            if s.contains("obs64.exe") {
                return true;
            }
        }
        let out = std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq obs.exe", "/NH"])
            .output();
        if let Ok(o) = out {
            return String::from_utf8_lossy(&o.stdout).to_lowercase().contains("obs.exe");
        }
        false
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("pgrep")
            .args(["-x", "obs"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

pub fn sha256_hex(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn collect_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .map_err(|e| format!("read {}: {e}", dir.display()))?
            .flatten()
            .collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let p = e.path();
            if p.is_dir() {
                walk(&p, root, out)?;
            } else if p.is_file() {
                out.push(p.strip_prefix(root).unwrap().to_path_buf());
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    Ok(out)
}

#[derive(Debug, PartialEq, Eq)]
pub enum InstallError {
    BlockedObsRunning,
    PayloadMissing(String),
    CopyFailed(String),
    VerifyFailed(String),
}

pub struct Report {
    pub lines: Vec<String>,
    pub files: usize,
}

/// Install `payload` (a `ledwall-control/` folder) into `plugins_root`.
/// `dry_run` changes nothing. `obs_is_running` is injected for tests.
pub fn install(payload: &Path, plugins_root: &Path, dry_run: bool, obs_is_running: bool) -> Result<Report, InstallError> {
    if !payload.is_dir() {
        return Err(InstallError::PayloadMissing(format!("payload folder not found: {}", payload.display())));
    }
    let module = MODULE_FILES.iter().map(|f| payload.join(f)).find(|p| p.exists());
    let Some(module_path) = module else {
        return Err(InstallError::PayloadMissing(
            "payload has no ledwall-control module binary (.dll/.so/.dylib)".into(),
        ));
    };
    if obs_is_running && !dry_run {
        return Err(InstallError::BlockedObsRunning);
    }
    let files = collect_files(payload).map_err(InstallError::CopyFailed)?;
    let dest_root = plugins_root.join(PLUGIN_NAME);
    let mut lines = Vec::new();
    lines.push(format!("Payload : {}", payload.display()));
    lines.push(format!("Module  : {}", module_path.display()));
    lines.push(format!("Target  : {}", dest_root.display()));
    for rel in &files {
        let src = payload.join(rel);
        let dst = dest_root.join(rel);
        let hash = sha256_hex(&src).map_err(InstallError::CopyFailed)?;
        if dry_run {
            lines.push(format!("DRY-RUN would copy {} (sha256 {})", dst.display(), &hash[..12]));
            continue;
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| InstallError::CopyFailed(e.to_string()))?;
        }
        std::fs::copy(&src, &dst).map_err(|e| InstallError::CopyFailed(format!("copy {}: {e}", dst.display())))?;
        let got = sha256_hex(&dst).map_err(InstallError::CopyFailed)?;
        if got != hash {
            return Err(InstallError::VerifyFailed(format!("sha256 mismatch after copy: {}", dst.display())));
        }
        lines.push(format!("installed {} (sha256 {})", dst.display(), &hash[..12]));
    }
    Ok(Report { lines, files: files.len() })
}

fn usage() -> &'static str {
    "LED Wall Control installer\n\
     Usage: ledwall-installer [--dry-run] [--payload <dir>] [--dest <plugins-dir>]\n\
     Payload default: ledwall-control/ beside this executable.\n\
     Close OBS first. On Windows, approve the admin prompt this may raise."
}

fn os_note(os: Os) -> &'static str {
    match os {
        Os::Windows => "Windows SmartScreen: if prompted, click \"More info\" then \"Run anyway\" (unsigned beta).",
        Os::Macos => "macOS Gatekeeper: if blocked, right-click the installer and choose Open once (unsigned beta).",
        Os::Linux => "Linux: if the controller is not detected later, check the udev-rules note in the plugin data folder.",
    }
}

fn parse_cli(args: &[String]) -> Result<(bool, PathBuf, PathBuf), i32> {
    let mut dry = false;
    let mut payload = default_payload_dir();
    let mut dest = default_plugins_dir();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dry-run" => dry = true,
            "--payload" => {
                let v = args.get(i + 1).ok_or(2)?;
                payload = PathBuf::from(v);
                i += 1;
            }
            "--dest" => {
                let v = args.get(i + 1).ok_or(2)?;
                dest = PathBuf::from(v);
                i += 1;
            }
            _ => return Err(2),
        }
        i += 1;
    }
    Ok((dry, payload, dest))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("ledwall-installer {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::from(0);
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", usage());
        return ExitCode::from(0);
    }
    let (dry, payload, dest) = match parse_cli(&args) {
        Ok(v) => v,
        Err(code) => {
            eprintln!("{}", usage());
            return ExitCode::from(code as u8);
        }
    };
    match install(&payload, &dest, dry, obs_running()) {
        Ok(report) => {
            for l in &report.lines {
                println!("{l}");
            }
            println!("{}", os_note(Os::current()));
            println!(
                "{} {} file(s). {}",
                if dry { "DRY-RUN:" } else { "Installed" },
                report.files,
                "Start OBS - the LED Wall Control dock appears under View > Docks."
            );
            ExitCode::from(0)
        }
        Err(InstallError::BlockedObsRunning) => {
            eprintln!("OBS is running. Close OBS first, then run the installer again.");
            ExitCode::from(3)
        }
        Err(InstallError::PayloadMissing(m)) => {
            eprintln!("{m}");
            eprintln!("{}", usage());
            ExitCode::from(4)
        }
        Err(InstallError::CopyFailed(m)) | Err(InstallError::VerifyFailed(m)) => {
            eprintln!("Install failed: {m}");
            ExitCode::from(4)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ledwall-installer-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_payload(dir: &Path) {
        std::fs::create_dir_all(dir.join("data").join("locale")).unwrap();
        std::fs::write(dir.join("ledwall-control.dll"), b"fake-module-bytes").unwrap();
        std::fs::write(dir.join("data").join("locale").join("en-US.ini"), "k=\"v\"\n").unwrap();
    }

    #[test]
    fn version_string_present() {
        assert!(!env!("CARGO_PKG_VERSION").is_empty());
    }

    #[test]
    fn plugins_dir_per_os() {
        let home = Path::new("/home/op");
        let none = |_: &str| None;
        assert_eq!(
            plugins_dir(Os::Linux, &none, home),
            Path::new("/home/op/.local/share/obs-studio/plugins")
        );
        let xdg = |k: &str| (k == "XDG_DATA_HOME").then(|| "/xdg".to_string());
        assert_eq!(plugins_dir(Os::Linux, &xdg, home), Path::new("/xdg/obs-studio/plugins"));
        assert!(plugins_dir(Os::Macos, &none, home).ends_with("obs-studio/plugins"));
        let win_env = |k: &str| match k {
            "OBS_PLUGINS_PATH" => Some("/user/plugins".to_string()),
            _ => None,
        };
        assert_eq!(plugins_dir(Os::Windows, &win_env, home), PathBuf::from("/user/plugins"));
        assert_eq!(
            plugins_dir(Os::Windows, &none, home),
            PathBuf::from(r"C:\ProgramData\obs-studio\plugins")
        );
    }

    #[test]
    fn install_copies_and_verifies() {
        let root = tmpdir("install");
        let payload = root.join(PLUGIN_NAME);
        make_payload(&payload);
        let dest = root.join("plugins");
        let report = install(&payload, &dest, false, false).unwrap();
        assert_eq!(report.files, 2);
        let installed = dest.join(PLUGIN_NAME).join("ledwall-control.dll");
        assert_eq!(sha256_hex(&installed).unwrap(), sha256_hex(&payload.join("ledwall-control.dll")).unwrap());
        assert!(dest.join(PLUGIN_NAME).join("data/locale/en-US.ini").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dry_run_writes_nothing() {
        let root = tmpdir("dry");
        let payload = root.join(PLUGIN_NAME);
        make_payload(&payload);
        let dest = root.join("plugins");
        let report = install(&payload, &dest, true, false).unwrap();
        assert_eq!(report.files, 2);
        assert!(!dest.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn obs_running_blocks_real_install_but_not_dry_run() {
        let root = tmpdir("guard");
        let payload = root.join(PLUGIN_NAME);
        make_payload(&payload);
        let dest = root.join("plugins");
        assert_eq!(
            install(&payload, &dest, false, true).err(),
            Some(InstallError::BlockedObsRunning)
        );
        assert!(install(&payload, &dest, true, true).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_payload_and_module_are_errors() {
        let root = tmpdir("missing");
        assert!(matches!(
            install(&root.join("nope"), &root.join("plugins"), false, false),
            Err(InstallError::PayloadMissing(_))
        ));
        let payload = root.join(PLUGIN_NAME);
        std::fs::create_dir_all(&payload).unwrap();
        std::fs::write(payload.join("readme.txt"), "x").unwrap();
        assert!(matches!(
            install(&payload, &root.join("plugins"), false, false),
            Err(InstallError::PayloadMissing(_))
        ));
        let _ = std::fs::remove_dir_all(&root);
    }
}
