//! LED Wall Control installer — standalone cross-platform (ARCH §15).
//!
//! STATUS (M0): stub. Real behaviour (OBS-closed guard, OBS 33 plugin-dir
//! payload copy per OS, SHA-256 verification) lands with v0.1 packaging;
//! the CLI contract (`--version`, `--dry-run`) is frozen now.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("ledwall-installer {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--dry-run") {
        println!("DRY-RUN: would install LED Wall Control plugin payload (OBS-closed guard, OBS 33 plugin dirs, SHA-256 verify)");
        return;
    }
    println!("LED Wall Control installer (not yet implemented — lands with v0.1; use --dry-run to preview the contract)");
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_string_present() {
        assert!(!env!("CARGO_PKG_VERSION").is_empty());
    }
}
