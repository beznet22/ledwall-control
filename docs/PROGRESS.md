# LED Wall Control — Progress log

Dated evidence log (newest first). Each entry: what was done, how it was verified,
blockers, next action. Secrets never recorded. Design authority: [ARCHITECTURE.md](ARCHITECTURE.md);
slice status: [ROADMAP.md](ROADMAP.md).

## 2026-12-31 — v0.1 exit-gate checklist written (`docs/V01-EXIT-GATE.md`)
- Every ARCH §17 v0.1 scope item mapped to evidence or an explicit post-service verification owed
  (fresh-machine rehearsal, live Apply click-path, hotkey runtime check, EDID elevated rehearsal).
  ROADMAP current-focus updated. No code change in this entry.

## 2026-12-31 — Catalogue preset picker on Wall tab ✅ (compile-verified)
- **Plugin action `catalogue_list`:** seed presets with resolved screen sizes + verified/favourite
  flags (18x2=2304x512, 9x1=1152x256, ...). Plugin tests 11 passed.
- **Shim:** Wall tab gains a preset combo ("Manual size (below)" + catalogue entries, unverified
  models labelled); choosing a preset fills width/height spins; defaults to 18x2. Populated from
  core at post-load. Market-size models have no presets yet (seed presets cover the verified model).
- Load verification still deferred to the next OBS-closed window (live service running).
- **Next:** v0.1 exit-gate checklist; post-service queue (load checks, USB status read, ATEM capture).

## 2027-01-01 — NovaStar USB transport (nusb, compile-verified) ✅
- **`novastar-protocol::usb`:** VID/PID 0483:5720 discovery, vendor-interface selection
  (FF/06/50 preferred, 0x01/0x81 fallback, alt 0), claim, USBC 31-byte command block +
  frame + ZLP-on-exact-multiple sends, non-blocking IN poll via pending-transfer/wait-zero.
  Impl of the session `Transport` trait. Nothing opens a device except explicit
  `open_first()` from supervised session code — NOT exercised yet (live service; first use is
  the post-service supervised status read). Tests: command-block shape + IDs.
- **Workspace 117 passed.** Session paused here by user; resume from the post-service queue in
  `docs/V01-EXIT-GATE.md` (OBS load checks of recent tabs, USB status read, ATEM oracle).

## 2027-01-01 — Update-check evaluation logic ✅
- **Core:** `core::update` semver-ish parse/compare (v-prefix, missing components, suffixes
  ignored). **Plugin:** `update_evaluate {latest}` returns current/latest/available + the
  Advanced-gated `enabled` flag from settings. No network fetch yet (TLS dep decision deferred
  to the updater slice; manual apply after OBS restart per ARCH §15).
- Tests: core update + plugin action; **workspace 115 passed**.

## 2027-01-01 — ATEM lock commands + still-upload init ✅
- **New:** `LOCK` serialize, `LKST`/`LKOB` deserialize (media-pool lock protocol preceding FTSD
  uploads), `still_upload_init` (store 0, mode 1 per upstream still upload). ATEM crate 31 passed;
  **workspace 113 passed**. OBS service instance still running on this laptop — untouched.

## 2026-12-31 — Sync Check (canvas/fps/EDID vs wall size) ✅
- **Core:** `core::sync::evaluate_sync` pure logic (canvas mismatch, fps != 60/1, EDID off/unknown
  reported as issues). **Plugin:** `sync_check` action (wall size falls back to settings layout).
- **Shim:** EDID-tab Sync check button reads profile config (`BaseCX/BaseCY/FPS*` via
  `config_get_int`), EDID override flag from helper status, evaluates via core, lists issues or OK.
- Tests: core sync 3, plugin action; **workspace 112 passed**; shim compiles.

## 2026-12-31 — Packaging regression after tab additions ✅
- `scripts/package.ps1` full build green again (installer + payload incl. helper beside DLL);
  zip SHA256SUMS regenerated; `dumpbin /exports` still exactly the 8 OBS module entry points.
- All ARCH dock tabs now exist: Setup, Wall, EDID, ATEM (incl. streaming controls), NovaStar,
  Settings, Remote Support (shell). Runtime verification of the new tabs remains post-service.

## 2026-12-31 — Remote Support tab shell (consent + session + audit state) ✅
- **Plugin:** `RemoteState` on the handle (inactive/no-consent defaults, 100-entry redacted audit
  ring); actions `remote_status`, `remote_set_consent`, `remote_session_start/stop`, `remote_log`.
  Audit entries pass through protokit redaction. Plugin tests 16 passed.
- **Shim:** Remote Support tab — plain-language help, consent checkbox (default off), start/stop
  session, live status + audit tail; refreshed at post-load. No network/capture/input yet (0.7
  transport slice owns that). Workspace 108 passed; shim compiles.

## 2026-12-31 — Settings tab (mode/update-check/ATEM address, persisted) ✅
- **Plugin:** `settings_update` action (mode validated simple|advanced, update_check, atem_address)
  mutating core settings; enriched `setup_status` now carries mode/update_check/atem_address for
  the shim. Plugin tests 15 passed; workspace 107.
- **Shim:** Settings tab populated from core at post-load; Save persists via
  `ledwall_save_settings()` to the module-config `settings.json`. Compiles clean.

## 2026-12-31 — NovaStar tab (template status + offline plan, no USB) ✅
- **Plugin:** `novastar_status` decodes the embedded real-wall `.scr` (36 regions, 18x2);
  `novastar_plan` builds a layout for the Wall size via the frozen codec and roundtrip-verifies
  its own bytes before reporting. Plugin tests 14 passed; workspace 106.
- **Shim:** NovaStar tab with status/plan buttons (plan follows Wall-tab spins); help text states
  live USB read is a later update. No USB touched (live service). Shim compiles clean.

## 2026-12-31 — OS credential store + stream_configure ✅
- **`protokit::credstore`:** `CredentialStore` trait; Windows impl via Credential Manager
  (`keyring` crate, service `ledwall-control`), reference-name validation, empty-secret refusal;
  memory impl for tests; non-Windows honestly `NotImplemented` pending parity slices.
- **Plugin:** `stream_set_key` stores by reference (key never logged/persisted in settings —
  test asserts absence from `settings_json` output); `stream_configure` checks connection first,
  looks up the key, sends CRSS (flag url|key|bitrates [+name]) — replacing the previous refusal.
- **Shim:** stream URL + password-echo key fields on the ATEM tab with Save-key/Configure buttons;
  key field clears after save. Workspace 105 passed; shim compiles. OS-store roundtrip on this
  laptop deliberately NOT exercised in tests (no borrowed-machine artifacts); first real use is
  the supervised post-service streaming test.

## 2026-12-31 — Streaming start/stop + redacted service state ✅ (key-safe)
- **Commands:** `CRSS` serialize (1100B) ported write-only; `SRSU` decode **redacts the key at
  parse time** (presence boolean only, secret bytes never copied into state) — test asserts the
  secret appears nowhere in the redacted struct. `SwitcherState.streaming_service` holds
  name/url/has_key/bitrates.
- **Plugin:** `stream_start`/`stream_stop` (StrR) actions + summary service fields;
  `stream_configure` refuses until the credential-store backend exists (never accepts keys inline,
  never risks clearing the switcher's configured key). Shim gains Start/Stop stream buttons.
- **Tests:** workspace 103 passed; shim compiles. Live key rotation still recommended (key was
  pasted in chat during early bring-up — recorded in led-l2-protocols docs, not repeated here).

## 2026-12-31 — ATEM Auto/Cut/DSK actions + buttons ✅ (compile-verified)
- **Plugin:** `atem_auto`/`atem_cut` (DAut/DCut mix-effect 0) and `atem_dsk` (CDsL) actions over the
  session-backed connection (`send_raw` added to `AtemConnection`); no-connection paths unit-tested.
- **Shim:** Auto transition, Cut, and DSK1-on buttons on the ATEM tab. Workspace 102 passed.

## 2026-12-31 — ATEM tab wired to plugin core (v0.5 start, compile-verified)
- **Plugin:** handle owns `AtemConnection`; actions `atem_connect` (settings address), `atem_poll`,
  `atem_status`, `atem_preview`, `atem_program` return a JSON state summary (buses, video mode/60p,
  streaming stats, inputs — no secrets). No-connection paths error locally; tests touch no network.
  Plugin tests 12 passed.
- **Shim:** ATEM tab (Connect/Refresh, input spin, Send to Preview/Program, one-line state summary)
  calling those actions. Compiles clean; runtime verification waits for a non-service window with
  the switcher reachable (UDP hello would be the first live traffic).
- **Workspace 102 passed.**

## 2026-12-31 — ATEM upload driver (FTCD→FTFD+chunks→FTDC) ✅
- **`atem-protocol::upload`:** `UploadDriver` state machine (Ready→Transferring→Finished) ported
  from upstream `DataTransferUploadBuffer` chunk logic: description first on initial FTCD,
  chunk size floored to multiple of 8, tail shortening, RLE-header boundary avoidance
  (`0xFEFE…` checks at −8/−16), FTDC completion, FTDE Retry (restart via init) / NotFound abort,
  min-chunk rejection. `run_upload` drives it over a session with a poll budget.
- **Tests:** driver unit tests (description+chunk order, flooring/tail, RLE boundary, retry,
  complete, errors). ATEM crate 29 passed; **workspace 101 passed**. Lock/queue layer and RLE
  encoding remain session-slice work; oracle confirmation post-service.

## 2026-12-31 — ATEM media/DataTransfer commands ported ✅
- **New:** `FTSD` upload request, `FTFD` file description (212B, raw 16-byte hash instead of
  upstream base64 string), `FTDa` data chunk ser/de, `FTUA` ack, `FTCD` upload-continue parse,
  `SMPC` set-clip, `CSTL` clear-still, `Capt` capture-still — layouts per upstream definitions.
- **Tests:** ATEM crate 25 passed; **workspace 97 passed**. Upload *flow* (lock → FTSD → chunks →
  FTUA/FTCD handshake loop) is the next session-level slice; oracle confirmation post-service.

## 2026-12-31 — EDID tab in dock (v0.2 start, compile-verified)
- **Shim:** third dock tab — read-only Status (direct helper run, JSON summarized), Apply (wall
  timing from Wall-tab spins) and Reset behind confirms, elevated via PowerShell
  `Start-Process -Verb RunAs -Wait -PassThru` with stdout redirected to a temp file and the
  helper's own exit code propagated. Helper located beside the module DLL
  (`obs_get_module_binary_path` + sibling `helper[.exe]`).
- **Dev-staging note:** post-service load test must stage `helper.exe` beside the DLL in
  `OBS_PLUGINS_PATH` staging (production payload already includes it).
- Workspace tests unchanged (96 passed); shim compiles clean. Runtime verification post-service.

## 2026-12-31 — ATEM UDP transport + connection rewired ✅
- **`udp::UdpTransport`** (std-only, non-blocking; WouldBlock → empty poll) with loopback roundtrip
  test. **`AtemConnection`** now owns session+state: `connect()` (hello), `poll()` applying inbound
  commands via dispatcher (`VidM/PrvI/PrgI/TlSr/InPr/DskS/SRSS/StRS/SRST`, unknown ignored),
  `set_preview/set_program`, `streaming_stats()` from applied state. No traffic until `connect()`;
  the live switcher was **not** contacted during the service (loopback tests only).
- **Tests:** ATEM crate 24 passed; **workspace 96 passed**.

## 2026-12-31 — ATEM transitions/DSK/streaming commands ported ✅
- **New:** `DAut`/`DCut` transition serializes, `CDsL` DSK on-air, `DskS` state (V8 layout) with
  state fields added to `DskState`, `StrR` streaming toggle, `SRSS` stats, `StRS` status with
  upstream's exact bitfield loop (Stopping overrides Streaming; Idle bit breaks first), `SRST`
  duration. `StreamingStats` gains typed state/error.
- **Tests:** ATEM crate 22 passed; **workspace 94 passed**.

## 2026-12-31 — ATEM command subset ported (VidM, buses, TlSr, InPr) ✅
- **`atem-protocol::commands`:** `CVdM`/`VidM` (wire values 27=1080p60 etc. added to `VideoMode`),
  `CPvI`/`PrvI` + `CPgI`/`PrgI` bus commands, `TlSr` tally-by-source, `InPr` deserialize +
  `CInL` serialize — byte layouts per upstream definitions. State application wired
  (`apply_to_state`); bus fields widened to `u16` (protocol source ids are 16-bit).
- **Tests:** 4 new command tests; ATEM crate 20 passed; **workspace 92 passed**.
- Oracle confirmation against the real Mini Pro still owed (non-service window); layouts are
  upstream-exact until then.

## 2026-12-31 — ATEM session state machine ✅ (fake-datagram tested)
- **`atem-protocol::session`:** hello handshake (SynSent→Established on NewSessionId, session id
  adopted, ack sent), send gating on Established, 15-bit packet-id allocation with wrap, ack-window
  clearing via upstream `covered_by_ack` semantics, in-order command delivery with bounded
  out-of-order buffering (gap-fill drains in sequence), ack generation. Poll-driven over a
  `DatagramTransport` trait; retransmit timers belong to the real UDP transport slice.
- **Tests:** handshake wire bytes, pre-establish send rejection, send→ack clears in-flight,
  in-order inbound + ack, out-of-order buffering/drain, ack wrap coverage. ATEM crate 16 passed;
  **workspace 88 passed**.

## 2026-12-31 — ATEM framing ported + TCP→UDP correction ✅
- **Upstream sources read** (sofie-atem-connection, MIT): `packetBuilder.ts`, `atemSocket.ts`,
  `atemSocketChild.ts`. **Correction: the daemon protocol is UDP 9990, not TCP** — earlier
  "TCP 9990 silent" probes were inconclusive. ARCH §10.2 and crate docs corrected.
- **Implemented `atem-protocol::frame`:** 12-byte BE packet header (flags<<11 | 11-bit length,
  session/ack/retransmit-from/reserved/packet-id words), `HELLO_PACKET` constant, packet
  build/split with exact-length enforcement, command framing (u16BE len + reserved + 4-char name +
  payload), command walker, and upstream-faithful packet packing (greedy fit, oversize-alone,
  protocol-max rejection). Tests 10 passed; **workspace 82 passed**.
- Per-command serialization still freezes at the Phase 0 oracle capture (non-service window);
  typed ops remain honestly `NotImplemented`. Upstream `.data` session fixtures exist as future
  oracle material (screen for secrets before any commit — testkit gate ready).

## 2026-12-31 — Testkit ATEM fixture scaffolding (scrub + JSONL session loader) ✅
- **`crates/testkit`:** `scrub_text` (protokit choke point), `find_secret_labels`/`assert_no_secrets`
  gate (a capture with secret-like labels is refused, never committed raw), hex decoding, and a
  JSONL ATEM session loader (`{"dir":"in"|"out","hex":"..."}` lines + note lines) ready for the
  Phase 0 oracle capture. Tests 4 passed; **workspace 75 passed**.
- **Next (offline until service ends):** v0.1 exit-gate checklist doc; post-service queue already
  recorded (OBS load checks, USB transport status read, ATEM capture).

## 2026-12-31 — Full packaging regression after hotkeys/settings/session slices ✅
- `scripts/package.ps1` (full build) green: shim + installer rebuild, payload staging, zip with
  SHA256SUMS; extracted-zip installer `--dry-run` finds payload beside it and prints the 3-file plan.
- `dumpbin /exports` on the packaged DLL: exactly the 8 OBS module exports
  (`obs_module_load/post_load/unload/ver/set_pointer/set_locale/get_string/free_locale`);
  Rust `lw_*` symbols are statically internal, as designed.
- No code changes in this entry — regression evidence only. Live service still running; OBS untouched.

## 2026-12-31 — NovaStar session layer over transport trait ✅ (fake-transport tested)
- **`novastar-protocol::session`:** `Transport` trait (send_frame/recv_chunk poll) + `Session` with
  wrapping serno counter (first = 1, oracle parity), serno-matched response wait with pending queue,
  ack-error surfacing, empty-poll timeout, and 256-byte chunked register read/write.
- **Tests:** scripted fake transport — single read, split-frame delivery, wrong-serno skip, ack=3
  error, timeout, 600-byte chunked read (256/256/88 addressing), chunked write. Novastar-protocol
  21 passed; **workspace 72 passed**. Real USB/serial transports land post-service (supervised).
- **Next (offline until service ends):** ATEM session scaffolding in testkit (scrubbed-fixture replay
  shape), v0.1 exit-gate checklist; post-service: USB transport + status read, hotkey load check.

## 2026-12-31 — NovaStar control-link frame codec frozen (offline, oracle sources) ✅
- **Derived from `@novastar/codec` sources** (sourcemap extraction, led-l2-protocols node_modules):
  20-byte overhead packet (head/ack/serno/src/dst/devtype/port/rcv/io/reserved/address/length/data),
  CRC = byte-sum from offset 2 with init 0x5555. Golden frames generated offline with Bun
  (`Packet.crc(pkt,true)` then `Packet.raw`) into `fixtures/novastar/frame-{read256,write4,response4}.bin`.
  Subtlety caught by test: read *requests* carry no payload (length = requested count), so decode
  sizes the frame by head+io, not by length alone.
- **Implemented `novastar-protocol::frame`:** Packet encode/decode (constructor parity with goldens),
  Ack/DeviceType/Io enums, streaming `Decoder` (preamble scan, split-frame assembly incl. split
  header byte, CRC rejection + resync, computer-address filtering, multi-frame chunks).
  USB transport facts also captured from `@novastar/usb` sources for the session slice
  (VID 0x0483/PID 0x5720, FF/06/50 vendor interface, `USBC` 31-byte command block, SEND_PACKET 0xA2)
  — recorded in ARCH App. E follow-up, not yet implemented.
- **Tests:** novastar-protocol 15 passed; **workspace 66 passed**. No hardware/USB touched (live service).
- **Next (post-service):** NovaStar session over USB (status read → plan diff) supervised; hotkey/Setup
  load verification; ATEM oracle when switcher reachable in a non-service window.

## 2026-12-31 — Frontend hotkeys registered in shim (compile-verified, load deferred: live service)
- **Core/plugin:** `preset_plan` action (preset → live-recall JSON: zone scene → source item,
  Wide item, border style) + `border_plan` action (validated 0..=5). Tests: core 20, plugin 10.
- **Shim (`src/hotkeys.cpp`):** registers frontend hotkeys — F5 Sermon / F2 Worship presets and
  Ctrl+1..5 border styles + Ctrl+6 Off — executing plans live via `obs_get_scene_by_name` +
  `obs_scene_enum_items` + `obs_sceneitem_set_visible` (border by item index). Compiles clean
  (483 KB module family). Registered in post-load after settings load.
- **Live service resumed 2026-12-31 evening** (user confirmed): OBS instance on this laptop is the
  service — no launches, no load tests, no hardware touched. Hotkey runtime verification rides the
  next post-service window together with the Setup-tab/settings load checks.
- **Next (offline until service ends):** ATEM oracle prep (scrubbed session scaffolding in testkit),
  NovaStar read-only session design, v0.1 exit-gate checklist.

## 2026-12-31 — Preset recall transform (hotkey recipes as data) ✅
- **Core:** `builder::apply_assignments` flips zone/Wide/Border item visibility in an existing
  collection JSON (geometry untouched, validated vs canonical fixture; bad border/unknown zone/invalid
  JSON rejected). **Plugin:** `apply_preset` action resolves settings presets then seed recipes,
  backs up the collection to `.bak`, writes the flipped file, and updates in-memory settings.
- **Tests:** core 19, plugin 9, **workspace 59 passed**.
- **Deferred to OBS-closed window:** shim frontend-hotkey registration (F1-F9 recipes, Ctrl+1-6
  border, F10-F12 scenes) calling `apply_preset`, plus live load re-verification of the last two
  compile-verified slices. User's OBS instance still running — untouched.
- **Next:** ATEM oracle when reachable; NovaStar live session design (read-only status first);
  v0.1 exit-gate rehearsal (fresh install path).

## 2026-12-31 — Settings persistence via module config path ✅ (compile-verified)
- **Rust:** `lw_apply_settings_json` export (forward-migrating `Settings::from_json`; invalid input
  leaves state untouched, returns 0) + `settings_json` action. ABI roundtrip test incl. no-secrets
  assertion. Plugin tests 8; **workspace 56 passed**.
- **Shim:** loads `<module-config>/settings.json` (`obs_module_config_path`) at post-load; after a
  successful `wall_apply` it records the layout (`setup_complete`), saves settings, and refreshes the
  Setup tab — so first-run clears permanently after the first apply.
- **Load test still deferred:** user's OBS instance remains running on this laptop; DLL compiles
  clean. Next OBS-closed window re-verifies load + this persistence path (settings file should
  appear under the plugin config dir after first apply).
- **Next:** hotkeys for generated collections (F1-F9 recipes, border Ctrl+1-6 per canonical spec);
  ATEM oracle when reachable; v0.1 exit-gate rehearsal.

## 2026-12-31 — Release zip assembly (`scripts/package.ps1`) ✅
- **Script:** builds shim+installer (Release), stages payload via CMake install, lays out
  `ledwall-installer.exe` + `ledwall-control/{dll,helper.exe,data/locale/}` + `SHA256SUMS.txt`,
  zips with System32 tar (bsdtar), prints zip SHA-256 for release notes. Run with
  `powershell -ExecutionPolicy Bypass -File scripts\package.ps1 [-SkipBuild]`.
- **Verified:** zip extracted to a clean temp dir; the extracted `ledwall-installer.exe --dry-run`
  finds the payload beside it by default and prints the exact 3-file plan. (Real install still
  gated on OBS being closed — user's OBS instance currently running, untouched.)
- **Next:** settings persistence (module config path); hotkeys for generated collections; ATEM
  oracle when reachable; v0.1 exit-gate rehearsal on a fresh-machine path (installer → OBS load).

## 2026-12-31 — Setup tab + first-load prompt wired ✅ (compile-verified)
- **Core:** `Settings::needs_first_run_setup()` (no layout chosen) + test. **Plugin:** handle now
  owns in-memory `Settings`; `setup_status` action returns JSON state, `setup_complete` records a
  manual layout choice (cols/rows derived from 128x256 modules unless given) and clears the prompt.
  Plugin tests 7, core 17, **workspace 55 passed**.
- **Shim:** Setup tab is now first in the dock (welcome text + "Go to Wall tab" button);
  `refresh_setup_status()` runs after `lw_create` in post-load, updates the label from core state
  and selects the Setup tab on first run. New locale keys.
- **Load test deferred:** an OBS instance is currently running on this laptop (user's, live
  profile) — no second instance launched. DLL compiles clean (483 KB); load re-verification rides
  the next OBS-closed window (procedure unchanged, `OBS_PLUGINS_PATH` staging).
- **Next:** release zip assembly; ATEM oracle when reachable; settings persistence via module
  config path; hotkey registration for generated collections.

## 2026-12-31 — Payload assembly wired (CMake install staging) ✅
- **CMake:** helper crate now builds as part of the shim build (custom command + target dep, same
  source-glob tracking); install rules stage `dist/{ledwall-control.dll, helper.exe,
  data/locale/en-US.ini}` via `cmake --install build --config Release --prefix dist`.
- **Verified end-to-end:** installer `--dry-run --payload dist` prints the exact 3-file SHA-256 plan
  and writes nothing; payload `helper.exe status` runs and matches the live NovaStar display.
  Release packaging renames `dist/` → `ledwall-control/` beside `ledwall-installer.exe` in the zip.
- **Next:** Setup tab + first-load prompt; release zip assembly script; ATEM oracle when reachable.

## 2026-12-31 — Standalone installer crate implemented (ARCH §15) ✅
- **`crates/installer`:** OBS 33 plugin-dir resolution per OS (Windows: `OBS_PLUGINS_PATH` else
  `%ProgramData%\obs-studio\plugins`; Linux: XDG/`~/.local/share`; macOS: Library/Application
  Support), payload = `ledwall-control/` folder beside the exe (module binary required,
  DLL-name==folder-name), OBS-closed guard (tasklist/pgrep), recursive copy with per-file SHA-256
  verification, `--dry-run`, `--payload/--dest` overrides, SmartScreen/Gatekeeper notes,
  exit codes 0/2/3/4.
- **Tests:** 6 passed (per-OS dirs, copy+verify, dry-run writes nothing, OBS guard, missing payload).
  **Live smoke:** `--dry-run` against the real built DLL prints the exact plan and writes nothing;
  a real install attempt was correctly **blocked (exit 3)** because an OBS instance is currently
  running on this laptop (started 21:31, live profile — not ours to close; left untouched).
- **Next:** Setup tab + first-load prompt in the dock; package payload assembly (CMake install
  rule → `ledwall-control/` folder + helper); ATEM oracle when reachable.

## 2026-12-31 (post-service) — Wall tab adopts profile builder (`wall_apply` behind confirm) ✅
- **Rust (`wall_apply` action):** renders profile `basic.ini` from an existing profile template
  (`render_basic_ini`, BOM-safe), creates `<config>/basic/profiles/LED_Wall_<W>x<H>/`, writes
  generated collection to `<config>/basic/scenes/`, backs up overwritten files to `.bak`.
  Fails cleanly when no template profile exists. Tested end-to-end against a seeded fake OBS
  config dir incl. backup-on-second-apply. **plugin tests 6 passed; workspace 47 passed.**
- **Shim:** Build button → "Apply to OBS" with `QMessageBox` confirm naming profile + config dir.
  Config dir derived from `obs_frontend_get_current_profile_path()` (two levels up) — no hard-coded
  paths. New locale keys (`ConfirmTitle`, `ConfirmApply`).
- **OBS load test PASS:** rebuilt DLL (456 KB) loads in OBS 33.0.3, dock registers, clean unload,
  0 leaks (log `2026-12-31 21-30-45.txt`). Click-path itself not automated here (the core action is
  unit-tested; the manual click test is a supervised operator check). Live `user.ini` byte-identical.
- **Next:** ATEM oracle capture when switcher reachable; installer crate (per-OS artifacts);
  Setup tab + first-load prompt; generated-collection hotkey registration in plugin.

## 2026-12-31 — EDID helper Windows backend implemented (status live-verified) ✅
- **`crates/helper` backend:** winreg enumeration of `Enum\DISPLAY` instances, EDID read via raw
  registry value, match pattern `--match` (default `NOVE45E`, mirroring proven setup-app selection).
  `apply`: `edid-core::emit_reg` → temp `.reg` (CRLF) → `reg.exe delete` stale key → `reg.exe import`
  → display-driver restart via the proven `Get-PnpDevice` + `pnputil /restart-device` snippet.
  `reset`: delete `EDID_OVERRIDE` (idempotent when absent) + restart. `status`: read-only JSON.
  Exit codes per §9.2 contract (0/2/3/4); non-Windows honestly `not_implemented`.
- **Live verification (this laptop):** `status` finds `NOVE45E` (EDID 512 B, override already on from
  the TS setup) among 9 DISPLAY instances. Non-elevated `apply`/`reset` correctly fail at the
  elevation boundary (exit 4, "must run elevated") and the existing override is verifiably intact
  afterwards. Elevated apply/reset remains a supervised test (identical steps to the proven TS path).
- **Tests:** helper 2 passed; **workspace 46 passed, 0 failed**.
- **Next:** profile-builder adoption in the plugin (write profile+collection to real OBS dirs behind
  confirm); ATEM oracle capture when switcher reachable (still silent at 2026-12-31 19:xx probe).

## 2026-12-31 (post-service) — Profile builder validated in OBS + BOM bug fixed ✅
- **Bug found by real-template diff:** live `basic.ini` carries a UTF-8 BOM; `render_basic_ini` missed
  the `[General]` header and duplicated it. Fixed (strip BOM) + regression test. Re-diff vs the live
  template is now exactly `Name` + 4 video keys. Core tests 15 passed.
- **OBS validation PASS:** rendered `LED_Test_1152x256` profile + generated 1152×256 collection →
  log `2026-12-31 19-13-40.txt`: base/output 1152x256, fps 60/1, `Switched to scene 'Main Service'`.
- New dev tool `crates/core/examples/gen_profile.rs` (same pattern as `gen_collection.rs`).
- **Cleanup:** test profile + staged collection removed; live `user.ini` byte-identical (SHA match);
  profiles/scenes dirs back to pre-test contents.
- **Next:** EDID helper Windows backend (v0.2 slice start) or ATEM oracle capture; profile-builder
  adoption into the plugin Wall tab (write profile+collection to real OBS dirs behind confirm).

## 2026-12-31 — NovaStar `.scr` codec FROZEN (byte parity vs TS oracle) ✅
- **Format derived + implemented** (`crates/novastar-protocol/src/scr.rs`, clean-room from the DSCI
  wire format): 54-byte DSCI header (byte-sum checksums — the "CRC" is a plain byte sum), DVI/screen/
  adjust sections, screen length table @133, count @132, v1006 DVI-extension @28 (preserved verbatim),
  Type-1 standard records (10-byte header + 17-byte regions; 16-byte form for other versions),
  opaque records/sections preserved. Encode recomputes lengths + both checksums.
- **Golden parity (fixtures in `fixtures/novastar/`, regenerated deterministically via the TS oracle):**
  real 18×2 wall `.scr` round-trips **byte-identical**; chain n=1/2/3 and offset-x/y layouts encode to
  the exact oracle bytes. Subtlety found: encoded XInPort/YInPort bytes carry *grid indices*
  (Col/RowIndexInScreen), so offset probes keep indices 0 with displacement only in X/Y.
- **`plan_with_scr`** added to `GridLayout` (template-region relayout + encode, `scr_bytes_frozen=true`);
  offset probes are not grid-expressible and are covered at codec level via explicit regions.
- **Tests:** novastar-protocol 10 passed; **workspace 44 passed, 0 failed**.
- **Next:** profile/`basic.ini` builder OBS-validation; EDID helper Windows backend (v0.2);
  ATEM oracle capture when the switcher is reachable; NovaStar live session (supervised, post-freeze).

## 2026-12-31 (post-service) — Dock wired to Rust core (Wall tab + build action) ✅
- **Rust (`crates/plugin`):** callback table stored in handle; `lw_create` fires `on_ready` with a
  core-generated status line; new `lw_on_action`/`lw_free_string` exports implement
  `wall_summary` (plan text) and `wall_build` (generates collection via embedded canonical template,
  writes to caller-chosen `out` path, returns status). **plugin tests 5 passed** (ready callback,
  summary, build-to-file roundtrip) + core 14.
- **Shim:** real Wall tab (width/height spins, wide-source + border combos, Build button, status
  label). Post-load order swapped (dock first, then `lw_create`) so `on_ready` lands in a live
  label. Locale keys added. Build writes to `%TEMP%\ledwall-control-collection.json` for now —
  real destination (OBS scenes dir) comes with the profile/installer slice.
- **Build fixes:** CMake custom command now DEPENDS on Rust sources (stale staticlib was picked up
  silently); Windows link needs `Ws2_32 ntdll kernel32 synchronization` for Rust std sys imports
  (WakeByAddress*/WaitOnAddress live in `synchronization.lib` in SDK 10.0.26100).
- **OBS load test PASS:** rebuilt DLL (397 KB) loads in OBS 33.0.3, dock registers, clean
  `[ledwall-control] unloaded`. Live `user.ini` restored byte-identical after.
- **Next:** NovaStar `.scr` codec freeze (golden vectors vs TS oracle); ATEM oracle capture;
  profile/`basic.ini` builder wiring (build_plan already renders it — verify in OBS); EDID helper.

## 2026-12-31 (post-service) — Generated-collection OBS load-validation PASS ✅
- **Dev generator:** new `crates/core/examples/gen_collection.rs` (cargo example; template path +
  size/wide/border args) so builder output can be produced on demand for OBS validation.
- **2304×512 (3 zones, wide=Scripture, border=3):** staged `LED_2304x512_Wall.json`, launched OBS
  33.0.3 — log `2026-12-31 19-00-03.txt`: `Switched to scene 'Main Service'`, zone/border sources
  resolved, Scripture browser source created (tried its URL; FreeShow server offline at test time),
  clean shutdown 0 leaks. No source/scene load errors (only pre-existing env noise: AJA/DeckLink/
  CUDA absent).
- **1152×256 (2 zones, wide=Blank, border=0):** same procedure — Main Service with Left+Center
  Zone sources resolved, 0 leaks, clean shutdown.
- **Cleanup:** staged collections (+ OBS `.bak`) removed; `user.ini` restored byte-identical
  (SHA-256 `A402CAB4…`); scenes dir back to the 2 pre-existing collections.
- **Next:** wire dock UI to Rust callbacks (first real tab), Wall Builder UI; NovaStar `.scr`
  freeze; ATEM oracle capture.

## 2026-12-31 (post-service) — M0 shim spike COMPLETE: compiled + loaded in OBS 33.0.3 ✅
- **libobs built from source:** obs-studio 33.0.3 + obs-deps/Qt6 2026-10-23 (SHA-256 verified vs
  OBS preset). Configure recipe that works: VS2022 generator, `-DENABLE_CORE_MODULES=OFF`
  (source zip lacks obs-browser/obs-websocket/libdshowcapture submodules — core modules not needed),
  `-DENABLE_BROWSER=OFF -DENABLE_SCRIPTING=OFF -DENABLE_HEVC=OFF`. Targets `libobs` +
  `obs-frontend-api` built clean (Release).
- **Shim compiled:** `ledwall-control.dll` (24.5 KB) via repo CMake against the build-tree configs.
  Fixes along the way: CMake version range vs CMake 4.5.2; Rust staticlib name on MSVC
  (`plugin.lib` only — was also linking a phantom `libplugin.a`); removed include of non-existent
  `dock_windows.h`; forward-slash paths for `-D*_DIR` (CMake 4.5 TryCompile escape bug);
  `w32-pthreads_DIR` + OBS `cmake/finders` on `CMAKE_MODULE_PATH` (SIMDe) for libobsConfig.
- **OBS load test PASS (2026-12-31 18:37, log `2026-12-31 18-37-55.txt`):**
  `[ledwall-control] loading (abi ledwall-abi-v1)` → module listed → `[ledwall-control] dock
  registration ok`; clean unload (`unloaded`, 0 memory leaks).
  Key finding (OBS 33 `PluginModuleLoader_Windows.cpp`): Windows user plugin path comes from env
  var **`OBS_PLUGINS_PATH`** (plural) — binary `<var>/<Plugin>/<Plugin>.dll`, data
  `<var>/<Plugin>/data`; otherwise only `C:\ProgramData\obs-studio\plugins\` is scanned (the %APPDATA%
  path is NOT searched in 33 non-portable). Installed OBS is exactly 33.0.3, Qt 6.11.1 runtime.
- **Live state protected:** test ran with throwaway staging; afterwards the unused %APPDATA% staging
  copy was removed and `user.ini`/`global.ini`/`basic/` restored from the pre-test snapshot —
  `user.ini` SHA-256 byte-identical (`A402CAB4…`). Two earlier test launches hung on shutdown inside
  bundled plugins (obs-websocket unload) and were force-killed; final run shut down cleanly.
- **Next:** wire dock UI to Rust callbacks (first real tab), then Wall Builder UI on top of the
  tested `generate_collection`; generated-collection OBS load-validation; NovaStar `.scr` freeze;
  ATEM oracle capture when switcher reachable.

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
