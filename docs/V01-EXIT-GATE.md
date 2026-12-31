# v0.1 exit gate — Wall Builder slice

Vertical-slice exit criteria (ARCH §17): a fresh machine installs v0.1 and reaches
canonical-structure profile parity. Each item: evidence link (PROGRESS.md entry) or
the post-service verification still owed. Nothing here is waived silently.

## Installer + packaging
- [x] Standalone Rust installer: OBS 33 dirs per OS, OBS-closed guard, SHA-256 verified copy (`crates/installer`, 6 tests)
- [x] Payload assembly: CMake install staging → `dist/` (module + helper + locale)
- [x] Release zip assembly (`scripts/package.ps1`) with `SHA256SUMS.txt`; extracted-zip installer dry-run verified
- [ ] Fresh-machine rehearsal: clean Windows account/VM → install → OBS load (post-service window)
- [ ] Installer real-install path against ProgramData with OBS closed (guard tested live vs running OBS; copy path unit-tested)

## Dock shell + Setup
- [x] Shim MODULE compiles against libobs/frontend-api 33.0.3 and loads in OBS (spike-complete entry)
- [x] Setup tab first-load prompt driven by core settings state (`needs_first_run_setup`)
- [x] Settings persist to module config (`settings.json` load/save; roundtrip ABI test)
- [ ] Load re-verification of Setup/catalogue/hotkey slices (compiled; runtime owed — next OBS-closed window)

## Wall Builder core
- [x] Catalogue seed (verified 128×256 + flagged market sizes) with generated presets; preset picker in Wall tab
- [x] `build_plan` (canvas/zones/assignments/wide/border at locked 60 fps)
- [x] `generate_collection` template-transform; canonical 18×2 + 1152×256 generated collections load-validated in OBS 33.0.3
- [x] Profile `basic.ini` renderer validated in OBS (1152×256@60; BOM bug found+fixed)
- [x] `wall_apply` writes profile+collection to real OBS dirs behind confirm, `.bak` backups (unit-tested)
- [ ] Live click-path: Apply button in running OBS → switch profile → canonical-structure parity check (post-service)

## Zones / presets / hotkeys / border
- [x] Zone partitioning + assignments as data; seed presets (sermon/worship)
- [x] Preset recall transform (`apply_assignments`, visibility-only) + `apply_preset` action with backup
- [x] Frontend hotkeys registered in shim: F5/F2 presets, Ctrl+1..5 border, Ctrl+6 Off (compile-verified)
- [ ] Runtime hotkey verification in OBS (post-service window)

## EDID (guidance-only in 0.1)
- [x] Generator byte-parity vs CRU/TS (frozen golden test in `edid-core`)
- [x] Helper backend implemented (registry status live-verified; apply/reset elevation-gated)
- [ ] Elevated apply→verify→reset rehearsal (supervised, post-service; v0.2 slice owns the panel)

## Protocol crates (M0 carry-over, not 0.1-gating)
- [x] NovaStar `.scr` codec byte-parity vs TS oracle goldens
- [x] NovaStar frame codec + session layer (fake-transport tested)
- [ ] ATEM oracle capture (switcher reachable, non-service window) → wire freeze
- [ ] NovaStar USB transport + status read (supervised, post-service)
