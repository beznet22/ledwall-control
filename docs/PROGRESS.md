# LED Wall Control — Progress log

Dated evidence log (newest first). Each entry: what was done, how it was verified,
blockers, next action. Secrets never recorded. Design authority: [ARCHITECTURE.md](ARCHITECTURE.md);
slice status: [ROADMAP.md](ROADMAP.md).

## 2026-12-31 — M0: VS Build Tools complete; full workspace tests green (32 passed)
- **VS Build Tools:** first pass landed only the installer shell (no MSVC toolset); modify pass
  (`VCTools` + recommended) completed exit 0 — `link.exe` (MSVC 14.44.35207) + Windows SDK
  10.0.26100 present. CMake 4.5.2 + Rust 1.101.0 already verified.
- **`cargo test --workspace`: exit 0 — 32 passed, 0 failed** (protokit 3+1, edid-core 5 incl.
  **golden parity vs TS oracle PASS**, core 11, novastar-protocol 4, atem-protocol 3, plugin 2,
  helper 1, installer 1, testkit 1). Two bugs found+fixed along the way, each its own commit:
  EDID golden hex transcription (127/107-byte literals → regenerated programmatically from the
  TS oracle, now 128/128 and parity-exact) and RTMP redactor missing the `/app/<key>` segment form.
- **Still pending:** obs-deps/Qt ≥6.10 download + shim build (OBS load test post-service only);
  ATEM oracle capture (9990 silent at audit — needs switcher powered/on-segment); NovaStar `.scr`
  codec byte freeze (geometry done, bytes pending); EDID helper Windows backend (v0.2 slice);
  blink latency measurement (post-service, hardware).
- **Follow-up sub-slice:** builder plan layer (`build_plan`: canvas/zones/assignments/wide/border
  pure logic) — core tests now 12 passed. OBS collection-JSON generation itself awaits the
  post-service OBS load spike (canonical manifest audited: uuids/prev_ver/per-source hotkeys —
  no blind generation).
- **Collection builder sub-slice:** template-transform generation (`generate_collection` in
  `core::builder`): canonical fixture copied to `fixtures/templates/` (own-repo file), zone
  scenes cloned/renamed with deterministic uuids for arbitrary zone counts, Main Service items
  rebuilt at plan x positions, Wide assignment (incl. inserting Scripture/Camera items),
  Border Frame style visibility, collection rename. Tested against the real canonical manifest
  (18×2 visibility/bounds + 1152×256 two-zone + border-off cases) — **core tests 14 passed**.
  OBS load-validation of generated output remains the post-service spike gate.
- **OBS deps:** obs-deps release **2026-10-23** identified as the OBS 33.0.x-series prebuilt
  (Qt ≥6.10); `windows-deps` + `windows-qt6` x64 zips + obs-studio 33.0.3 source downloading
  (background, %TEMP%\opencode\obsdeps) for the libobs/frontend-api build + shim compile.
  Installed OBS ships DLLs only (core lib is `obs.dll`) — no usable headers/import libs locally.
- **Next:** finish deps download → build libobs + obs-frontend-api (VS2022 generator, toolset
  v143/14.44 matches preset) → compile shim MODULE → post-service OBS load test. Continue
  offline sub-slices meanwhile, each committed + pushed, tests green before commit.

## 2026-12-31 — M0 toolchain installs + workspace scaffold (per-sub-slice commits)
- **Toolchain:** Rust 1.101.0 (rustup, user-local) ✅ · CMake 4.5.2 (portable, `%LOCALAPPDATA%\Programs\CMake`) ✅ ·
  PATH (user) updated with cargo + cmake. VS Build Tools: first pass exit 0 but only the 1.3 GB shell
  landed (no MSVC toolset); modify pass (`VCTools` + recommended) running since 17:02 — `link.exe`
  (MSVC 14.44) and Windows SDK 10.0.26100 have landed, `dbghelp.lib` pending → `cargo test` linking
  blocked until setup completes. All installs tracked in DEV-CLEANUP.md §2.
- **Workspace scaffold (each sub-slice committed + pushed):** `protokit` (error + secret redaction, tests) ·
  `edid-core` (function-for-function port of `edid_override.ts`; golden parity test frozen from TS oracle
  run on synthetic EDID: 2 blocks for 1152×256@60 + 2304×512@60 — execution pending linker) ·
  `core` (catalogue seed incl. verified 128×256 + flagged market sizes, zone partitioning, settings
  schema v1 + seed presets, preset apply, `basic.ini` renderer) · `novastar-protocol` (grid/cabinet model,
  chain + offset-x/offset-y offline plans; live ops honestly `NotImplemented` pending codec freeze) ·
  `atem-protocol` (skeleton + state model: tally buses, DSK, streaming surface; wire ops pending oracle) ·
  `plugin` (C ABI stubs `lw_create/lw_destroy/lw_shim_version`) · `helper` (CLI contract + timing validation) ·
  `installer` (stub `--version`/`--dry-run`) · `testkit` (fixture loaders) · C++ shim skeleton
  (CMake MODULE target, `plugin-main.cpp`, dock stub, `forms/main.ui`, locale — **unbuilt** pending Qt/OBS deps).
- **Checks:** `cargo check` passes for protokit/edid-core/novastar-protocol/atem-protocol/testkit/helper/installer
  (exit 0). `core`/`plugin` check + all test execution await VS linker/SDK completion.
- **Renames:** crate folders/packages drop the `ledwall-` prefix (`core`, `plugin`, `helper`, `installer`,
  `testkit`); GitHub repo renamed `beznet22/ledwall-control` (display name LED Wall Control unchanged);
  all docs moved into `docs/` (README only at root); `DEV-CLEANUP.md` added for this borrowed laptop.
- **Next:** VS completion → `cargo test --workspace` (fix + record here) → download OBS 33.0.3 obs-deps/Qt ≥6.10
  per buildspec → shim spike build (post-service OBS load test only). ATEM oracle still blocked (9990 silent).

## 2026-12-31 — M0 environment audit (this laptop) + first NovaStar oracle capture
- **Toolchain: absent** — no cargo/rustc, no CMake, no Visual Studio (vswhere absent), no Qt6.
  Shim spike (ARCH §5/§3.1) is blocked until installed; installs are user-local but multi-GB
  on this borrowed laptop — recorded as the immediate decision point, not silently installed.
- **Present:** OBS Studio 33.0.3 (`C:\Program Files\obs-studio\bin\64bit\obs64.exe`) ✅;
  OpenCode `atem` MCP configuration present (3 mentions, contents not inspected for secrets).
- **Absent/unreachable:** Tailscale CLI not installed (expected; §14A spike will cover);
  ATEM Mini Pro daemon port 9990 at 192.168.1.37 **not answering** (TcpTestSucceeded=False —
  switcher likely off or not on this network segment; ATEM oracle capture needs it powered).
- **NovaStar oracle (offline, safe):** `bun run devices/aowe/f500/test_topology.ts plan --layout chain --n 1`
  in led-l2-protocols works with no USB: built `test_layouts/p0_chain_n1.scr`
  (587 bytes, SHA-256 `D13452CA…03D262F`; source wall `aowe_f500_screen.scr` SHA-256 `43C2CFCF…5DBD9733B8A8410C6DF7F0A451F49`).
  First golden-vector candidate frozen (hash recorded; file itself stays in led-l2-protocols).
- **Next:** decide toolchain installs (rustup + VS Build Tools + obs-deps/Qt 6.10+ prebuilt per
  buildspec) vs deferring shim spike; power/network check for ATEM oracle session.

## 2026-12-31 — Planning complete; slice-train adopted; M0 starting
- **Done (prior context, `led-l2-protocols` repo):** TS setup app v1.2.0 shipped & verified
  (real install incl. EDID, live state restored); protocol catalog, EDID generator
  (byte-parity vs CRU), ATEM Flow-A tests, OBS profile/collection + hotkeys/border verified live.
- **Done:** `ARCHITECTURE.md` rewritten to low-level spec (workspace, shim ABI, data models,
  EDID/NovaStar/ATEM subsystems, latency/Sync Check, security, packaging, testing),
  fact-checked against OBS 33.0.3 headers (App. D), upstream trees (App. A/E), Tailscale
  OpenAPI spec, Blackmagic official specs. Plan pushed to both repos.
- **Decided:** delivery as deployable slices 0.1 → 1.0 (Windows-first, parity by 1.0);
  v0.1 = Wall Builder only; Remote Support (§14A, D19–D22) after Streaming; this log + ROADMAP adopted.
- **Next:** M0 environment audit (toolchain: cargo/cmake/Qt6/OBS 33.0.3 deps; ATEM reachability;
  NovaStar TS oracle dry-runs) → spike results recorded here per spike.
- **Blockers:** none known yet (audit will confirm).
