# Handoff — LED Wall Control (2027-01-01)

For the next agent/engineer picking this up. Read `docs/PROGRESS.md` (newest first)
and `docs/V01-EXIT-GATE.md` for the full evidence trail; this is the short version.

## State
- Repo: `beznet22/ledwall-control`, local clone `C:\Users\Public\led-wall-control`,
  branch `main`, HEAD `009280e` (USB transport). Working tree clean, all pushed.
- Workspace: **117 `cargo test` pass**. Shim compiles + packages
  (`scripts/package.ps1` → `dist/ledwall-control-0.1.0-windows-x64.zip`).
- Sister repo (catalogue/protocol oracle): `C:\Users\Public\led-l2-protocols`
  (OBS canonical manifest, TS oracle in `node_modules/@novastar/*`,
  NovaStar backups in `devices/aowe/f500/backups/` — never mutate backups).

## Hard constraints (check before acting)
- **A live OBS service instance may be running on this laptop** (pid 49544 at handoff,
  profile `LED_Wall_2304x512`). Never launch a second OBS, never kill/restart it,
  no hardware traffic (ATEM UDP hello, CMS130 USB claim, EDID driver restart)
  until the user confirms the service has ended.
- Never print/store stream keys or FreeShow keys. Stream keys: credential store only
  (`protokit::credstore`), SRSU decode redacts at parse time. Recommend rotating the
  church YouTube key (was pasted in chat during early bring-up).
- Borrowed laptop: dev artifacts tracked in `docs/DEV-CLEANUP.md` — keep it current.
- Commit + push after every sub-slice; update `docs/PROGRESS.md` in the same commit.
- gh token: portable gh at `%LOCALAPPDATA%\Programs\gh\gh.exe` (login may expire —
  if push auth fails, `gh auth refresh` / re-login as `beznet22`).

## Resume queue (in order, post-service OBS-closed window)
1. **OBS load verification** of compile-verified slices (Setup tab, catalogue picker,
   hotkeys F2/F5 + Ctrl+1–6, Settings tab, Remote tab shell, EDID tab, ATEM tab,
   NovaStar tab): stage DLL **plus `helper.exe`** beside it under
   `%TEMP%\opencode\obs-test\userplugins\ledwall-control\`, launch with
   `OBS_PLUGINS_PATH=<that userplugins dir>`, cwd `C:\Program Files\obs-studio\bin\64bit`,
   `--profile LED_Wall_2304x512 --collection LED_18x2_2304x512_RGB_v3_Master`.
   Snapshot `user.ini` SHA-256 before, restore after (procedure in PROGRESS shim-spike entry).
2. **Live Apply click-path**: Wall tab → Apply to OBS behind confirm → switch profile →
   canonical-structure parity (visual + scene checks).
3. **Installer real-install rehearsal** with OBS closed (ProgramData path needs admin;
   guard already proven against running OBS).
4. **NovaStar USB status read** (supervised): `novastar-protocol::usb::open_first()` +
   `Session::read_register` — NovaLCT must be closed (exclusive USB). Compare against
   embedded template (`novastar_status` action).
5. **ATEM oracle capture**: switcher powered/on-segment; UDP 9990 (NOT TCP);
   hello → state dump → scripted preview/program/transition/DSK/streaming sessions;
   scrub via testkit loaders before committing fixtures.
6. **EDID elevated rehearsal**: `dist/helper.exe apply/reset` elevated; verify timing
   offered in Windows Display Settings; then reset if needed.

## Build recipes (Windows, this laptop)
- Rust tests: `~\.cargo\bin\cargo.exe test --workspace` (from repo root).
- Shim configure (forward slashes!) needs libobs build tree at
  `%TEMP%\opencode\obsdeps\build_x64` — exact `-D` flags in PROGRESS shim-spike entry.
- Shim build: `cmake --build build --config Release` (PATH needs cargo + CMake dirs).
- Package: `powershell -ExecutionPolicy Bypass -File scripts\package.ps1`.
- Protocol/framework facts already frozen in code + ARCHITECTURE Appendix E:
  NovaStar `.scr` + frame codecs (golden parity), ATEM framing/session/commands/upload
  (upstream-exact layouts, oracle confirmation pending).
