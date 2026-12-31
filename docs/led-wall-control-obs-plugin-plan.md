# LED Wall Control — OBS Plugin Plan

**Product:** Cross-platform (Windows / Linux / macOS) OBS Studio plugin, written in Rust with a thin C++ Qt shim, providing one GUI dock for LED-wall management, CRU-equivalent EDID configuration, NovaStar processor screen configuration, ATEM switching/graphics/stream management.

**Name:** LED Wall Control
**Repo:** separate plugin repo (to be created; this plan is authored from `beznet22/led-l2-protocols` context)
**Target:** OBS Studio 33 + its bundled Qt 6, all three desktop OSes.

> Status: planning only. No plugin code exists yet. Implementation later, starting with Phase 0 spikes.

---

## 1. Background — everything worked on so far

### 1.1 OBS LED wall profile & scene collection
- Profile `LED_Wall_2304x512` (2304×512@60 canvas/output) + collection `LED_18x2_2304x512_RGB_v3_Master`.
- 18×2 canvas = 3 zones (Left/Center/Right, 768 px each); scenes MAIN_3_Zone_Mix, ALT_Wide, ALT_Full; border controller nested + locked in every master scene.
- Every zone scene carries all 6 sources as items (extras hidden) — any-source-any-zone via eye toggles. Standard trio recipes: Left/Right camera-led, Center Scripture-over-Branding.
- Hotkeys: F1–F9 per-zone recipes, F10–F12 scene select, Ctrl+1–6 border style (Ctrl+6 = Off). Border styles 1–2: white base + short rotating comet; CSS inset 0 flush, 12 px content padding.
- Media inputs `restart_when_active=true` (ended-while-hidden media stays ended; recovery = scene switch away/back or input reload).
- Projector: Small Wall Test scene → Fullscreen Projector onto NovaStar HDMI at 2304×512@60.
- Fixed manifest (kept in `led-l2-protocols/obs/`) mixes forward-slash and backslash-escaped `local_file` media paths; installers rewrite both.
- agentic-obs MCP v2.0.2 used headlessly for audits/verification; `OBS_VERIFICATION.md` (audit matrix, live rounds), `OPERATOR_GUIDE.md` (operator recipes).

### 1.2 Installer / setup lifecycle (v1.1.x → v1.2.0)
- v1.1.x: bash `led-wall-setup` + bundled PortableGit; install/update/reset/uninstall, grid prompt (18×2 / 9×1 / custom cabinets×128 wide, ×256 tall), NovaLCT stored-layout confirmation, compat checks (OBS found → winget offer; NovaStar HDMI detection; OBS-must-be-closed guard), profile seeding from an existing profile, timestamped backups (`%USERPROFILE%\led-obs-backups\<ts>`), `user.ini` reset on uninstall (Untitled untouched), desktop shortcuts, `--dry-run`, env test overrides.
- v1.2.0: compiled TypeScript setup app in `setup/` (Bun AOT+trim, ~70 MB exe / 25 MB release zip), slim exe-first `install.cmd`, self-update via rename-swap, EDID internalised (subcommands `edid-apply`/`edid-reset`, self-elevation via `Start-Process -Verb RunAs -Wait`).
- Releases published to GitHub (`beznet22/led-l2-protocols`, tags v1.1.3 bash fallback; v1.2.0 TS). GitHub Actions runners were unavailable; releases were built and published locally with gh-cli. **gh-cli has since been uninstalled from the borrowed laptop** (portable dir + keychain login removed, interacts only via re-install/token/SSH if needed again).

### 1.3 EDID configuration (CRU replacement)
- Generator `obs/tools/edid_override.ts`, verified **byte-for-byte against CRU 1.5.3** for the timing descriptors: first custom timing replaces first non-timing/non-name descriptor slot, dummy descriptors normalised 0x11→0x10, extension count incremented, original extensions copied verbatim, one new CTA-861 block (header `02 03 04 00`) with all timings, checksums fixed.
- Timings generated CRU-"Exact" style from the preferred timing's porches; pixel clock = ceil(milliHz × HTotal × VTotal / 10⁷) in 10 kHz units.
- Apply: read original EDID from `HKLM\SYSTEM\CurrentControlSet\Enum\DISPLAY\<NOVE45E instance>\Device Parameters`, generate `EDID_OVERRIDE`, elevated `reg.exe import`, restart display driver (CRU restart64 if present else `pnputil /restart-device`, no CRU needed). Reset deletes the override.
- Shipped timings: 1152×256@60 + 2304×512@60. NovaStar accepts 2304×512@60 but rejects 1152×256@60 — hence NovaLCT SCALE ON for the 9×1 test layout; full wall is SCALE OFF 1:1.

### 1.4 NovaStar screen configuration & protocol catalog (`led-l2-protocols`)
- Target identity: **NovaStar Nova ProHD** controller, **CMS130** sender, **AOWE F500** receiving cards (`devices/aowe/f500/`).
- TypeScript protocol engine in `core/` + `devices/aowe/f500/test_topology.ts` (status/plan/apply/restore of test layouts), topology backup `backups/aowe_f500.oscfg` (restores stored 18×2 after the user saved a 9×1 layout in NovaLCT).
- Package deps: `@novastar/native`, `@novastar/screen`, `@novastar/serial`, `@novastar/usb`.
- Blueprint guardrails: native Windows + Bun (zero Python), `-c` packet limits on live `tshark`, no raw hex/`-V`/`-T json` to stdout, never touch the Wi-Fi adapter.
- **Blocked:** packet capture needs a laptop with built-in Gigabit Ethernet (loop-out is Gigabit-only; FE dongle never links). Hand-off documented in `single_cabinet.md`; mirror-switch route explicitly not to be bought/used unless revisited.

### 1.5 ATEM (Flow A only) & live sources
- Flow A only: cameras → ATEM Mini Pro → ATEM encoder streams/records. LED path stays laptop → NovaStar direct for the *projector* leg, but in live service the ATEM program feed **is** an OBS source ("Live Camera") via (a) ATEM USB-C webcam output or (b) ATEM HDMI program out → USB3.0 HD Video Capture card (1280×720/1920×1080@60 MJPEG negotiated earlier as 1080p60). Other-laptop OBS projector → capture card is the alternate camera chain used during bring-up.
- Headless control via `guycochran/atem-mcp-server` (Bun runtime, registered as MCP `atem`): switching/transitions/DSK/media-still upload verified with screenshots; macros require GUI (out of scope headlessly).
- Streaming: key set headlessly (never printed; stored on switcher + local file), 60 s YouTube test error-free ~6.03 Mbps but cacheUsed climbed 3%→54% on Starlink at High preset `[6000000,9000000]`; preset switched headlessly to Medium `[4500000,7000000]`, verified by readback.
- Scripture = FreeShow web output as OBS `browser_source` (key scrubbed from repo manifest to `CHANGE_ME`; exact key only in the live on-disk collection).

---

## 2. Locked decisions

| # | Decision |
|---|---|
| D1 | One OBS plugin, **Rust core** + thin **C++ Qt shim** (Qt Designer `.ui` layouts), OBS 33 + its bundled Qt 6 only |
| D2 | Separate plugin repo; display name **LED Wall Control** |
| D3 | **Cross-platform: Windows, Linux, macOS** (see §7 for per-OS deltas) |
| D4 | Plugin **owns its profile**: built from detected processor screen config + user-selected layout; no dependence on the old hand-made `LED_Wall_2304x512` profile |
| D5 | Screen resolution = **physical cabinet layout stored in the NovaStar processor**, not HDMI. Read via CMS130 control protocol; manual catalogue entry is the fallback |
| D6 | Full presets catalogue: seeded with verified 128×256 AOWE-class cabinet **plus common market cabinet sizes flagged "unverified — confirm against your cabinet/NovaLCT"**; generated grids + pinned favourites (1×1, 9×1, 18×1, 9×2, 18×2); new cabinet sizes by manual entry in the catalogue editor; processor-reported values override the catalogue |
| D7 | EDID via **small elevated helper**, one-shot CLI (`apply`/`reset`/`status`), UAC per operation, fixed validated command surface (double-validated timings, hard-coded monitor match, helper-created temp files) |
| D8 | ATEM: **port the `atem-connection` core to Rust** (not the MCP layer); include media-pool upload from the start; console covers PVW/PGM, transitions, DSK, backgrounds/graphics |
| D9 | NovaStar: **clean-room reimplementation** of the relevant TS `@novastar/*` behaviour with golden-byte parity; **serial/USB control transports only** in v1; scope = status/plan/apply/restore |
| D10 | Graphics/lower-thirds are **OBS-side sources** (fed to ATEM as an input), not ATEM media-pool assets — media pool is for backgrounds/stills |
| D11 | Streaming: **generic RTMP(S) + presets**, core only (start/stop stream + record, masked key, live stats). No YouTube Live API, no simulcast in v1 |
| D12 | Stream keys stored in OS credential store (**DPAPI / Keychain / Secret Service** per platform), never in settings JSON/logs/fixtures; sent to ATEM only when applying a destination |
| D13 | GUI: **one dock with tabs** (Setup / Wall / ATEM / Stream / NovaStar / EDID / Settings); Setup tab prompts on first load until profile built; **Simple/Advanced toggle**; **service-readiness header strip** with clickable status chips + Sync Check line |
| D14 | **60p locked end-to-end** (OBS, ATEM format, capture, projector, processor input); mismatches flagged, not silently converted |
| D15 | Zone/Wide **source assignments as data** + named presets (zones + wide + border style), hotkey-bindable; current F1–F9 recipes seed the defaults; builder guarantees every scene contains every source item so reassignment is visibility-only |
| D16 | Latency: ATEM is in the wall path (Live Camera source); route (USB-C webcam vs HDMI→capture) chosen by **measured** blink test in Phase 0; uncompressed capture preferred where bandwidth allows |
| D17 | Oracle testing: real ATEM scripted sessions (non-service windows), real YouTube test streams (unlisted, short, key scrubbed + rotated after), supervised live NovaStar apply/restore with cabinets present, fixtures committed **scrubbed** |
| D18 | Distribution: **standalone Rust installer** (per-OS builds of one installer crate), unsigned + published SHA-256, SmartScreen/Gatekeeper walkthrough in installer; in-plugin update check (GitHub latest) with manual apply after OBS restart |

---

## 3. Architecture

```
┌────────────────────────────── OBS Studio 33 ──────────────────────────────┐
│  Rust plugin core (logic, protocols, state, settings)                      │
│        ▲  C ABI callbacks (validated, no Qt types cross the boundary)      │
│  C++ Qt shim (.ui layouts) ── registers docks via obs_frontend_add_dock    │
└──────┬───────────────┬───────────────┬──────────────────┬──────────────────┘
       │               │               │                  │
  atem-protocol   novastar-protocol  edid helper      OS credential store
  (Rust crate)    (Rust crate)       (one-shot CLI,   (DPAPI/Keychain/
       │          serial/USB          elevated)        Secret Service)
       ▼               ▼               ▼
   ATEM Mini Pro   CMS130 control   Registry (Win) /
   (LAN/USB-C)     link             drm (Linux) / —
```

- **Rust core:** all logic, networking, protocols, settings persistence (plugin-owned store), profile/collection builder, hotkey registration, projector control.
- **C++ shim:** dock windows from `.ui` files, widget↔Rust signal bridging only. No business logic in C++.
- **atem-protocol crate:** port of `atem-connection` core (see §5.1).
- **novastar-protocol crate:** clean-room reimplementation (see §5.2).
- **EDID helper:** per-OS one-shot elevated CLI (see §7).
- **Installer:** standalone Rust installer crate, per-OS artifacts (§8).

---

## 4. User journey & lifecycle (target product)

### 4.1 First run (Setup tab, prompts until built)
1. **Connect processor** — plugin queries CMS130 over control link, reads stored screen config (cabinet arrangement + cabinet size) → calculates screen resolution; unreachable → user picks cabinet model + arrangement from catalogue (manual fallback). Wizard always shows the computed resolution for confirmation.
2. **Sources** — camera device enumerated (incl. ATEM Live Camera routes), Scripture URL, media; anything undetected is asked.
3. **Build** — plugin generates its profile (canvas = calculated screen resolution) + collection (zones proportional to layout, every source item in every scene, border overlay, hotkey map, projector scene).
4. **EDID** — helper applies timings matching the calculated resolution (flicker warning; verify checklist against Windows/macOS/Linux display settings).

### 4.2 Daily operation (Wall / ATEM / Stream tabs)
- Readiness header: processor, projector, ATEM, stream preset, EDID timing, **Sync Check** (OBS fps / capture negotiated format / ATEM format / projector mode / processor input — all must agree at 60p; mismatch names the culprit).
- Zones: per-zone source dropdowns + eye toggles; Wide/Full scene assignment likewise (e.g. Wide ← Scripture persists across restarts); preset recall by button or hotkey.
- ATEM: PVW/PGM grid, Cut/Auto + rate, DSK lower-thirds (OBS graphics source selected), background/media-pool picker.
- Stream: preset + destination, masked key, Start/Stop stream & record, live stats (bitrate, cache %, uptime, dropped) with cache-climb warning → one-click lower preset.

### 4.3 Change & lifecycle
- **Layout change:** NovaStar tab shows stored vs selected layout diff (Plan) → Apply (backup-first confirm) / Restore from list → profile rebuild + EDID re-apply offered.
- **Reset:** plugin settings reset (EDID reset offered); profile/collection regenerated.
- **Update:** in-plugin check against GitHub latest → checksum verify → download → restart OBS to swap DLL.
- **Uninstall:** installer removes plugin + helper; EDID reset offered; credential-store entries deleted.

---

## 5. Porting workstreams (Phase 0/1, before GUI depth)

### 5.1 `atem-protocol` — port of `atem-connection` core
- Port: daemon-protocol serializer/deserializer, switcher state model, command sets for PVW/PGM, transitions, DSK keyers, **media-pool frame upload**, Mini Pro streaming control + stats polling. Drop the MCP/JSON-RPC layer entirely.
- Oracle: existing Node stack (atem-mcp-server + atem-connection) driving the real ATEM Mini Pro (LAN `192.168.1.37`, USB gadget `172.30.214.29`) in scripted, non-service sessions. Capture raw command bytes + state snapshots per action; port atem-connection's own unit vectors too.
- Parity gate: `cargo test` byte/state-identical against scrubbed committed fixtures (no stream keys in fixtures, ever).
- Streaming oracle tests use real YouTube test streams: unlisted broadcast, short duration, key from env only, scrubbed from fixtures, **rotate key after test campaign** (it has been pasted in chat historically).

### 5.2 `novastar-protocol` — clean-room reimplementation
- Freeze golden vectors from the TS `@novastar/*` paths first (offline): screen-config read/write encodings, layout apply/restore frames, topology plan/apply frames used by `test_topology.ts`.
- Reimplement in Rust to match bytes exactly (EDID-grade parity discipline). Transports: **serial/USB control link only**; Ethernet/native streaming deferred post-v1.
- Live verification supervised with cabinets present, backup-first, restore verified (existing discipline from `test_topology`).
- Packet-capture work (Gigabit laptop handoff, `single_cabinet.md`) remains a separate blocked track, not a v1 dependency for the control-link scope.

---

## 6. Latency & synchronisation (60p lock)

**Chain (live service):** cameras → ATEM (input frame-sync per input, program) → Live Camera source via **(a)** ATEM USB-C webcam out or **(b)** ATEM HDMI out → USB3 capture card → OBS zones → fullscreen projector → NovaStar CMS130 (SCALE OFF, native input) → AOWE F500 cabinets. The ATEM encoder path (direct streaming) is separate and adds encoder buffering on the *stream* only.

Rules baked into the plugin:
- One format everywhere: **1920×1080@60p** into ATEM; ATEM standard = 1080p60; OBS capture explicitly 1080p60 (never "Any"); OBS canvas/projector 2304×512@60 (or calculated screen res); Windows display scaling 100%; processor input native progressive, SCALE OFF on full wall.
- Route (a) vs (b) decided by **Phase 0 blink measurement** (slo-mo phone film of wall vs test toggle): count frames per route; check whether USB-C webcam negotiates 60p on the target firmware (a 30p lock breaks D14 → HDMI route default + Sync Check flags it). Prefer uncompressed YUY2 on the capture card (~250 MB/s @1080p60, fits USB 3.0) over MJPEG encode/decode.
- Budget expectation: ATEM 1–2 + USB/capture 1–2 + OBS/projector 1–2 + processor 1–2 frames (~70–130 ms @60p), to be measured, not assumed.
- OBS-side graphics fed into ATEM inputs add one OBS-render→capture hop (stream-side only; acceptable for titles, noted in Sync panel).
- Sync Check (header) reports *negotiated* formats (capture lock, ATEM format, display mode, processor input) — mismatch = red chip naming the component.

---

## 7. Cross-platform design (Windows / Linux / macOS)

One Rust workspace; OBS plugin + shim built per OS against OBS 33's Qt 6 for that OS. Deltas:

| Concern | Windows | Linux | macOS |
|---|---|---|---|
| EDID helper | `requireAdministrator` one-shot exe; `reg.exe` import; `pnputil` driver restart | One-shot helper via `pkexec`; runtime debugfs `edid_override` (blocked under Secure Boot lockdown) or persistent `drm.edid_firmware=<connector>:edid/<file>` + initramfs — **reboot-class change**, documented as such | Apple Silicon macOS 13+: private `IOAVServiceSetVirtualEDIDMode` instant virtual EDID, **non-persistent** (reapplied on reconnect), feature-detected fail-soft; Intel guided/verify only (full detail in ARCHITECTURE.md §9.2) |
| Credential store | DPAPI Credential Manager | Secret Service (libsecret) via `keyring` crate | Keychain via `keyring` crate |
| NovaStar serial/USB | COM ports | `/dev/ttyUSB*`, installer notes on udev rules | `/dev/cu.*` USB-serial |
| Display enumeration | Registry EDID + EnumDisplayModes | DRM/KMS modes (`/sys/class/drm`, modelines) | CGDisplay modes |
| Plugin install dir | **OBS 33 new layout:** `C:\ProgramData\obs-studio\plugins\<name>\<name>.dll` + `data\` (admin; legacy Program Files path loads in 33 marked Legacy, dropped in 34.0 — never target; `%APPDATA%\obs-studio\plugins` not searched) | `~/.local/share/obs-studio/plugins` | `~/Library/Application Support/obs-studio/plugins` |
| Signing friction | Unsigned → SmartScreen walkthrough + SHA-256 | Unsigned binaries generally accepted; checksums published | Unsigned → Gatekeeper; interim ad-hoc sign + `xattr` instructions; evaluate notarization cost in Phase 0 (decision D18 assumed Windows-centric friction) |

The EDID panel must present honestly per platform (Apply / Guided / Verify-only) rather than pretend parity. Windows remains the reference platform (all prior verification was Windows).

---

## 8. Distribution, signing, updates
- **Installer:** standalone Rust installer crate (per-OS artifacts: Windows exe, macOS dmg/pkg, Linux installer/AppImage-class) — installs plugin DLL/lib + data + helper, OBS-closed guard, per-OS plugin-dir resolution.
- **Signing:** unsigned; SHA-256 checksums published in release notes; installer includes SmartScreen (Win) / Gatekeeper (mac) walkthroughs. Revisit OV cert / notarization only if deployment friction demands it.
- **Releases:** GitHub Releases from the separate plugin repo; local-publish fallback (`gh`/token/API) when runners unavailable, as done for v1.1.3/v1.2.0.
- **Updates:** in-plugin check (GitHub latest, Advanced-gated), checksum verify, download, prompt OBS restart to swap DLL (running plugin is locked). Manual fallback: re-run installer.

---

## 9. Phases

| Phase | Deliverable | Exit criteria |
|---|---|---|
| **0 — Spikes & oracles** | Rust↔libobs/Qt-shim proof (one-button dock, OBS 33, Win + one other OS); CMS130 screen-config read over control link; ATEM protocol capture harness; EDID-helper IPC POC; blink latency measurement USB-C vs HDMI route; macOS EDID feasibility note; licence audit note for oracle *reference* materials (clean-room for NovaStar regardless) | Each spike answers go/no-go with a measured result |
| **1 — Protocol crates** | `atem-protocol` (incl. media upload) + `novastar-protocol` (serial/USB, screen read, plan/apply/restore encode) parity-green vs scrubbed fixtures | `cargo test` byte/state parity; supervised live read tests pass |
| **2 — Plugin skeleton** | Dock (tabs, readiness header, Simple/Advanced), settings store, credential-store integration | Dock loads in OBS 33 on all 3 OSes; settings persist |
| **3 — Catalogue + profile builder** | Preset catalogue (seeded + editor), processor discovery, profile/collection generation, zone assignments + presets + hotkeys | Built profile matches v1.2.0 setup-app outcomes for 18×2/9×1 (parity check) |
| **4 — EDID helper + panel** | One-shot helper per OS (Windows full; Linux/macOS per §7), Sync Check line | Windows: override byte-identical to `edid_override`; reset verified |
| **5 — NovaStar panel** | Status/plan/apply/restore, backups | Supervised live apply→restore round-trip on CMS130 wall |
| **6 — ATEM console + streaming** | PVW/PGM, transitions, DSK, backgrounds/media pool, OBS graphics routing, generic RTMP(S) stream/record + stats | Real YouTube test stream from GUI; cache-warning path exercised |
| **7 — Packaging** | Rust installer per OS, checksums, update check | Fresh-machine install rehearsal on Windows + one other OS |

---

## 10. Risks & open research items
- **Qt shim toolchain:** exact Qt 6 version/ABI match with OBS 33's bundled Qt per OS; MSVC (Win) / clang (mac) / gcc (Linux) + CMake↔cargo build integration. Mitigated by Phase 0 one-button spike.
- **ATEM protocol port size:** daemon protocol is large; scope is the subset in §5.1, proven by oracle fixtures before GUI work depends on it.
- **NovaStar control protocol undocumented:** golden-vector capture from TS paths first; live reads supervised. Ethernet capture remains blocked on the Gigabit-laptop handoff (independent track).
- **macOS EDID:** likely guidance-only (SIP). Do not over-promise; Windows/Linux carry the feature.
- **Unsigned binaries:** SmartScreen/Gatekeeper friction + AV suspicion around the elevated helper; fixed command surface + checksums + walkthroughs are the mitigation.
- **Live-service safety:** no switching/streaming/layout hardware tests during services; all oracle/live tests in scheduled non-service windows with backups taken first.

---

## 11. Decision log (summary)
D1 Rust core + C++ Qt shim (.ui), OBS 33/Qt6 only · D2 separate repo, name *LED Wall Control* · D3 cross-platform Win/Linux/macOS · D4 plugin-owned profile built from layout · D5 resolution from processor-stored cabinet layout (control protocol + manual fallback) · D6 full catalogue (verified seed + flagged market sizes, generated grids + favourites, manual size entry) · D7 one-shot elevated EDID helper, fixed validated commands · D8 ATEM = port `atem-connection` core incl. media upload · D9 NovaStar = clean-room reimplementation, serial/USB only, status/plan/apply/restore · D10 graphics are OBS-side sources · D11 generic RTMP(S) core streaming · D12 OS credential store for keys · D13 one tabbed dock, Setup-first, Simple/Advanced, readiness header · D14 60p lock + Sync Check · D15 zone/wide assignments + presets + hotkeys · D16 latency measured per route · D17 real-hardware oracle fixtures, scrubbed · D18 standalone Rust installer, unsigned + SHA-256, in-plugin update check.

*Next step when implementation is authorised: create the plugin repo, commit this plan, and start Phase 0 spikes.*

---

## 12. Source references — `led-l2-protocols` (read these before implementing)

The plugin is a ground-up Rust reimplementation of systems that already exist,
working, in [`beznet22/led-l2-protocols`](https://github.com/beznet22/led-l2-protocols)
(reference commit `ffc3afb6322ec0a25aadcdcb324f2d14baf4d420`, branch `main` — re-pin to
the then-current HEAD when fixture capture starts, and record the pinned hash in the
plugin repo alongside the fixtures). **Every implementation phase must start from the
files below; golden vectors, parity checks and operator behaviour are derived from them,
not reinvented.** Paths are repo-relative; URLs point at `blob/main`.

### 12.1 OBS profile, collection, zones, hotkeys, border (→ Phases 2–3, §4, §6)
Base: <https://github.com/beznet22/led-l2-protocols/blob/main>

| File | What to take from it |
|---|---|
| `obs/LED_18x2_2304x512_RGB_v3_fixed.json` | Canonical fixed collection: 18×2 canvas, 3 zones, MAIN/ALT scenes, every zone scene carrying all 6 sources hidden-by-default, nested zone items at native scale, border controller, wired hotkeys, mixed slash-form media paths, border HTML styles 1–5. The profile builder's output must match this structure (generalised from 18×2 to any catalogue layout). |
| `obs/profile_LED_Wall_2304x512_basic.ini` | Profile template: 2304×512@60 base/output, hotkey defaults seeded from Untitled pattern. |
| `obs/manifests/legacy/LED_18x2_2304x512_RGB_v3.json` | Original as-shipped v3 manifest (baseline geometry/audit start; hotkeys empty, nested geometry broken — see `OBS_VERIFICATION.md`). |
| `obs/manifests/legacy/LED_18x2_2304x512_RGB_v3_stage1.json` | Stage-1 geometry-fixed intermediate. |
| `obs/tools/legacy/fix_manifest.ts` | Stage-1 fixer: geometry correction rules (MAIN zone items native nesting, `bounds_type 0`, scale 1, x=0/768/1536). |
| `obs/tools/legacy/apply_hotkeys.ts` | Hotkey wiring: `OBSBasic.SelectScene` F10–F12, per-zone `libobs.show/hide_scene_item.<id>` F1–F9, border Ctrl+1–6 (Ctrl+6 = Off). |
| `obs/OPERATOR_GUIDE.md` | Operator recipes the GUI must encode: daily checklist, any-source manual section, capture-chain troubleshooting, setup-button semantics. |
| `obs/OBS_VERIFICATION.md` | Audit matrix + live-test evidence + gotchas (media ended-while-hidden/`restart_when_active`, synthetic-key focus caveat, crash-dialog/Normal-Mode recovery, display renumbering after driver restart). Read fully before designing the builder. |

### 12.2 Setup app behaviour to match/supersede (→ Phases 2, 4, 7)
| File | What to take from it |
|---|---|
| `setup/main.ts` | v1.2.0 TS setup app: install/update/reset/uninstall flows, compat checks, grid prompt (18×2/9×1/custom, cabinets×128 × ×256), NovaLCT stored-layout confirmation, timestamped backups, profile seeding, manifest path rewrite (both slash forms + the backslash-escape bugfix), `user.ini` reset, shortcuts, self-update rename-swap. The plugin wizard (§4.1) must reproduce this operator contract. |
| `setup/paths.ts` | Path resolution + `LED_*` test env overrides to mirror in Rust tests. |
| `setup/prompts.ts` | Prompt semantics (ask/askYn defaults) the wizard mirrors. |
| `setup/setup.test.ts` | Parity test scenarios (temp-tree install → inject → fresh wipes+backs up → uninstall resets `user.ini`; dry-run changes nothing) — port these scenarios to Rust integration tests. |
| `setup/edid.ts` | TS EDID apply/reset orchestration (self-elevation, registry read, `reg.exe` import, `pnputil` restart) — the Windows helper's behaviour spec. |
| `setup/README.md` | Module map of the TS app being superseded. |
| `led-wall-setup` | Legacy bash installer (v1.1.x): same flows in shell form; fallback reference only. |
| `install.cmd` | Bootstrap UX (bundled exe → payload → download) that the standalone Rust installer (§8) replaces per-OS. |

### 12.3 EDID (→ Phase 4, §7)
| File | What to take from it |
|---|---|
| `obs/tools/edid_override.ts` | **The generator.** Verified byte-identical vs CRU 1.5.3. Port its exact block layout (§1.3) to Rust; parity gate = identical `.reg` output for the shipped timing pairs and custom grids. |
| `obs/tools/apply_edid_timings.ps1` | Windows apply procedure: monitor-instance discovery (`NOVE45E`), EDID read, elevation, compiled-generator preference, pnputil/restart64 fallback, `-NoPause` behaviour. |
| `obs/tools/reset_edid_override.ps1` | Reset procedure (delete `EDID_OVERRIDE`, driver restart). |
| `obs/tools/setup_led_laptop.ps1`, `obs/tools/cleanup_led_laptop.ps1` | Earlier PowerShell setup/cleanup helpers (rollback reference). |

### 12.4 NovaStar protocol & topology (→ Phase 1 `novastar-protocol`, Phase 5, §5.2)
Golden vectors are frozen from these TS paths (clean-room reimplementation, D9):
| File | What to take from it |
|---|---|
| `devices/aowe/f500/test_topology.ts` | status/plan/apply/restore behaviour + frame encoding for test layouts (18×2 ↔ 9×1); the v1 panel's behaviour spec. |
| `core/stream_engine.ts` | Stream engine entry (`--list-devices` etc.); v1 ports screen/topology parts only, high-throughput streaming deferred. |
| `core/device_codec.ts`, `core/mock_codec.ts`, `core/ether.ts` | Codec/frame structures to characterise with golden vectors. |
| `core/serial*` / `@novastar/serial`, `@novastar/usb`, `@novastar/screen`, `@novastar/native` (npm deps in `package.json`) | Transports + screen-config model to reimplement (serial/USB only in v1). Pin versions from `package.json` at fixture-capture time. |
| `devices/aowe/f500/backups/aowe_f500.oscfg`, `aowe_f500_screen.scr`, `backup_manifest.json`, `nic_bindings.json`, `rcfgx/*.rcfgx` (36 files) | Real stored-layout backups: restore format, per-cabinet config files, screen descriptor. Fixtures for restore parsing; never mutate in tests. |
| `devices/aowe/f500/single_cabinet.md` | Loop-out single-cabinet capture runbook (Gigabit-only constraint; documents the blocked capture track). |
| `tests/core.test.ts`, `tests/topology.test.ts` | Existing TS test suites (29 tests) — port scenarios to Rust parity tests. |
| `docs/BLUEPRINT.md` | Repo blueprint + guardrails this work inherited (native-only, capture limits, no raw hex to stdout). |

### 12.5 Upstream repos — NovaStar & ATEM (the code being ported lives here)
| Repo | Role in this plan |
|---|---|
| <https://github.com/sarakusha/novastar> (**the NovaStar repo**, MIT) | Monorepo for all `@novastar/*` packages consumed by `led-l2-protocols` (`package.json` pins: `@novastar/screen` ^3.5.0, `@novastar/serial` ^3.5.0, `@novastar/native` ^3.4.0, `@novastar/usb` ^0.1.0). `screen` = NovaStar API wrapper (screen config/layout model), `serial`/`usb` = control transports, `native` = structures/APIs generated from decompiled NovaStar .NET libraries, plus the shared codec. Docs: <https://sarakusha.github.io/novastar/>. §5.2 reimplements the screen + serial/USB slice clean-room with golden-byte parity (MIT would permit direct translation; the locked decision is reimplementation, D9). `led-l2-protocols` §12.4 files are where our TS usage/oracle vectors come from. |
| <https://github.com/Sofie-Automation/sofie-atem-connection> (MIT, npm `atem-connection`; latest 3.11.1 at plan time) | **The ATEM protocol library to port** (§5.1): daemon-protocol serializer/deserializer, switcher state model, switching/transition/DSK/media/streaming commands. Its test suite vectors are parity fixtures too. |
| <https://github.com/guycochran/atem-mcp-server> (MIT) | **The ATEM MCP server** used headlessly today (Bun runtime, registered in OpenCode as `atem`). Only its command/semantics mapping (tool → protocol action) is inventoried in Phase 0; the MCP transport itself is discarded. It is the oracle driver for fixture capture (§12.5 below), not ported code. |

### 12.6 ATEM oracle artefacts (in `led-l2-protocols`)
The Node oracle stack lives outside that repo (table above). Phase 0 must pin the exact
installed versions from the dev machine, drive the real ATEM Mini Pro (LAN `192.168.1.37`) through
scripted sessions, and freeze scrubbed fixtures. Related in-repo artefacts:
| File | What to take from it |
|---|---|
| `obs/tools/atem_media_stills.ts` | Media-still upload behaviour (the port's media-pool oracle for backgrounds). |
| `obs/tools/atem_stream_test.ts` | Guarded (NODE_ENV) stream-test tooling; note bare `bun test` breakage fix pattern. |
| `obs/OBS_VERIFICATION.md` (ATEM sections) | Headless switching/DSK/stream results, preset values (Medium `[4500000,7000000]`), cache-climb lesson behind the Stream-tab warning. |

Stream keys, FreeShow keys and tokens appear **nowhere** in fixtures: scrub at capture time, keys via env only (D12/D17).

### 12.7 Release & distribution precedents (→ Phase 7)
| File | What to take from it |
|---|---|
| `obs/tools/package_release.sh` | Release-zip builder (now `bun compile --trim` AOT for the TS app; PortableGit extraction fix history on `main` pre-v1.2.0). |
| `.github/workflows/release.yml`, `.github/workflows/ci.yml` | Tag-triggered release + check/test CI shape to mirror (runners permitting; local-publish fallback proven by v1.1.3/v1.2.0). |
| `VERSION` | Version source of truth pattern (currently `1.2.0`). |

*Implementation rule: if a behaviour in §§4–8 is unspecified, the files above are the specification — in particular `setup/main.ts` for setup UX, `obs/tools/edid_override.ts` for EDID bytes, `devices/aowe/f500/test_topology.ts` + `core/*` for NovaStar frames, and `obs/OPERATOR_GUIDE.md` for operator language.*
