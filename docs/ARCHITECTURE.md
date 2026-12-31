# LED Wall Control — Architecture Specification

**Product:** Cross-platform (Windows / Linux / macOS) OBS Studio 33 plugin in Rust
(with a thin C++ Qt shim) providing one tabbed dock GUI for LED-wall management,
CRU-equivalent EDID configuration, NovaStar processor screen configuration, and a
full ATEM console (switching, DSK lower-thirds, graphics, generic RTMP(S)
streaming management).

**Display name:** LED Wall Control · **Repo:** `beznet22/ledwall-control` (separate from the
protocol-catalog repo `beznet22/led-l2-protocols`, which remains the source of truth for
existing behaviour — see Appendix A) · **Status:** planning complete, implementation not started.

This document is the low-level implementation specification derived from
`docs/ledwall-control-obs-plugin-plan.md` (same repo). Where behaviour is unspecified here,
Appendix A files are the specification.

---

## 1. Goals, non-goals, principles

### 1.1 Goals
1. One plugin replaces: the TS setup app (`setup/` in led-l2-protocols), the EDID
   PowerShell helpers + CRU, NovaLCT preview/copy steps for stored-layout handling,
   and daily OBS manual toggles for zones/border/projector.
2. Profile is **plugin-owned and generated** from (a) the NovaStar processor's stored
   cabinet layout (read over the control link) or (b) a catalogue preset the user picks.
3. Full ATEM stream management in-GUI: PVW/PGM, transitions, DSK, backgrounds, graphics
   routing, generic RTMP(S) streaming/recording with live stats.
4. 60p locked end-to-end with a visible Sync Check; latency measured per route, not assumed.
5. Windows/Linux/macOS from one codebase; Windows is the reference platform (all prior
   verification was Windows).

### 1.2 Non-goals (v1)
- NovaStar high-throughput Ethernet frame streaming (control link only; status/plan/apply/restore).
- Packet-capture tooling (blocked Gigabit track in led-l2-protocols; independent).
- YouTube Live API, simulcast/multi-destination, ATEM macros (GUI-only in ATEM software).
- OBS versions other than 33; Qt other than OBS 33's bundled Qt 6.

### 1.3 Principles
- **Rust owns all logic.** C++ exists only to create Qt widgets and call obs-frontend-api.
- **Parity before novelty:** EDID bytes, NovaStar frames, ATEM serialization are proven
  byte/state-identical against fixtures frozen from the existing implementations (App. A).
- **Assignments are data, builds are idempotent:** zones/graphics/presets are settings;
  applying them only flips scene-item visibility or regenerates profile artifacts wholesale.
- **Secrets never touch disk in plaintext or logs:** OS credential store only (§12).
- **Never disturb a live service:** hardware tests only in scheduled non-service windows (§16).

---

## 2. System context

```
                         ┌────────────────── OBS Studio 33 (per OS) ──────────────────┐
                         │                                                            │
  Cameras / other laptop │  ┌──────────────────────────────────────────────────────┐  │
        │                │  │ LED Wall Control plugin (this product)               │  │
        ▼                │  │  Rust core ── C++ Qt shim (docks, .ui layouts)       │  │
   ATEM Mini Pro ────────┼─►│  Live Camera source in generated scenes/zones        │  │
   (program feed)        │  │        │                                             │  │
        ▲                │  │        ▼  projector (Small Wall Test scene)          │  │
        │ OBS graphics   │  └────────┼─────────────────────────────────────────────┘  │
        │ (input feed)   └───────────┼──────────────────────────────────────────────┘
        │                            │ HDMI  screen-res @60p
   Stream/record (RTMP)             ▼
   encoder ◄── plugin             NovaStar CMS130 processor ──► AOWE F500 cabinets
   controls it                       ▲ control link (USB/serial): read stored screen
                                     │ config, plan/apply/restore layouts
   Elevated EDID helper (one-shot) ──► OS display stack (registry/KMS/—)
```

Video topology (live service): `cameras → ATEM program → {USB-C webcam | HDMI→capture} → OBS Live Camera → zones → projector → NovaStar → cabinets`.
Stream topology: `ATEM program → ATEM encoder → RTMP(S)` (plugin-controlled), with OBS graphics routed into an ATEM input.

---

## 3. Workspace layout (plugin repo)

```
ledwall-control/
  # --- typical OBS plugin skeleton (obs-plugintemplate layout, §3.1) ---
  CMakeLists.txt             # MODULE library `ledwall-control` (shim objects + Rust staticlib)
  CMakePresets.json
  buildspec.json             # name/displayName/version/author + pinned deps (OBS 33.0.3, obs-deps, Qt6 ≥6.10) + mac bundleId / windowsApp UUID
  cmake/
    common/                  # bootstrap, buildspec_common, compiler_common, helpers_common, osconfig, ccache, buildnumber
    windows/                 # compilerconfig, defaults, helpers, buildspec + resources/resource.rc.in
    macos/                   # compilerconfig, defaults, helpers, buildspec, xcode + resources/(pkgproj, distribution)
    linux/                   # compilerconfig, defaults, helpers
  src/                       # C++ shim only (§5): plugin-main.cpp (module entry points),
    plugin-support.h         #   generated from plugin-support.h.in (template pattern)
    dock_windows.cpp/.h      #   Qt widgets from forms/*.ui (AUTOMOC/AUTOUIC/AUTORCC on)
    forms/*.ui  resources.qrc
  data/
    locale/en-US.ini         # obs_module_text strings (§D.2); more locales later
  .github/
    workflows/               # push, pr-pull, dispatch, build-project, check-format (template set, adapted: cargo + cmake presets)
    actions/  scripts/       # per-OS build scripts (template pattern)
  LICENSE  .gitignore  .clang-format  .editorconfig
  # --- Rust workspace (all logic) ---
  Cargo.toml                 # workspace root (coexists with CMake root)
  crates/
    protokit/                # shared: logging/redaction, error types (internal)
    atem-protocol/           # §10  ATEM daemon protocol (port of sofie-atem-connection core)
    novastar-protocol/       # §11  NovaStar control-link (clean-room, golden parity)
    edid-core/               # §9.1 EDID block generator (byte-parity with edid_override.ts)
    ledwall-core/            # §6   plugin logic: settings, catalogue, builder, sync, stream mgr
    ledwall-plugin/          # staticlib: libobs module glue (Rust side of §5), linked into the CMake MODULE target
    ledwall-helper/          # §9.2 one-shot elevated EDID helper (per-OS backends)
    ledwall-installer/       # §15  standalone cross-platform installer
    ledwall-testkit/         # dev-only: fake ATEM daemon, fake serial, fixture loaders
  README.md                  # only document kept at repo root
  docs/ARCHITECTURE.md       # this file
  docs/ROADMAP.md  docs/PROGRESS.md  docs/DEV-CLEANUP.md
  docs/ledwall-control-obs-plugin-plan.md
  fixtures/                  # scrubbed golden vectors (App. A captures; no secrets)
    atem/  novastar/  edid/
  xtask/                     # cargo xtask: packaging, checksums (CMake/CI own deps discovery via buildspec)
```

Dependency rule: `ledwall-plugin` (staticlib) → `ledwall-core` → protocol crates; the CMake
MODULE target links the Rust staticlib plus `OBS::libobs`/`OBS::obs-frontend-api`/Qt6
(template options `ENABLE_FRONTEND_API`/`ENABLE_QT` ON); helper/installer depend only on
`edid-core`/shared crates as needed. Protocol crates must never depend on libobs or Qt
(headless-testable).

### 3.1 Typical OBS plugin structure today vs. ours (fact-checked)
Audited against `obsproject/obs-plugintemplate` (master) and `obsproject/obs-websocket`
(master) — the reference implementations a reviewer would compare against:

| Typical structure (template/obs-websocket) | Ours | Deviation & why |
|---|---|---|
| Root `CMakeLists.txt` + `CMakePresets.json` + `buildspec.json`; `cmake/common` + per-OS `cmake/{windows,macos,linux}` helpers/resources | **Adopted as-is** (tree above) | Template is CMake-first; ours adds the Cargo workspace beside it, not instead of it. |
| `buildspec.json` pins obs-studio/prebuilt/qt6 versions+hashes per platform — **template master still pins OBS 31.1.1** | Pin **OBS 33.0.3** obs-deps + Qt ≥6.10 hashes in Phase 0 (do not copy template master's stale pins) | Target is OBS 33 only (§5.2). |
| `src/plugin-main.c` owns module macros; `plugin-support.h` generated from `.in`; `src/forms/*.ui` + `resources.qrc` (obs-websocket pattern); `AUTOMOC/AUTOUIC/AUTORCC` | Adopted: `src/plugin-main.cpp` shim owns entry points, `.ui` layouts (§5.2) | Rust logic behind the §5.3 C ABI instead of C++ logic. |
| Single `add_library(... MODULE)`, `OUTPUT_NAME` = plugin name; install layout `<plugin>/<plugin>.dll`+`data/` (OBS 33 new layout, §15) | Adopted: one MODULE target `ledwall-control` = shim objects + Rust staticlib | Single loadable artifact, name matches folder (OBS 33 loader requirement). |
| `data/locale/<locale>.ini` localisation tables | Adopted (`en-US.ini` first) | `obs_module_text` (§D.2). |
| `.github/workflows/{push,pr-pull,dispatch,build-project,check-format}` + `.github/{actions,scripts}`; CI artifacts = simple archives; semver tag → draft release with generated installers (template) | Adopted workflow set, adapted: build-project runs `cargo build` (staticlib) **then** CMake presets per OS | Deviation: standalone Rust installer (§15, D18) ships as the release installer instead of template-generated CPack/Packages installers; template's macOS pkgproj/signing machinery is reused only if notarization is adopted. |
| Format tooling (`.clang-format`, cmake-format/gersemi, editorconfig) | Adopted for `src/`+`cmake/`; `rustfmt`/`clippy` for crates | Two toolchains, two formatters — checked in CI `check-format` equivalent. |

---

## 4. Threading & OBS affinity model

- **OBS UI/main thread:** all libobs scene/source manipulation, hotkey registration effects,
  dock widget creation (shim), projector control. Rust core never touches OBS objects from
  worker threads; commands are marshalled to the UI thread (frontend event callback queue /
  `obs_queue_task` equivalent — exact mechanism confirmed in Phase 0 spike).
- **Worker threads (Rust std threads + `mpsc`, no async runtime in plugin core):**
  one per ATEM connection, one per NovaStar control link, one stats/update poller.
  Workers emit immutable state snapshots (coalesced, latest-wins) to the core; core pushes
  diffs to the shim → widgets.
- **Helper/installer:** separate processes (§9.2, §15); plugin spawns and awaits, parsing JSON stdout.

---

## 5. OBS plugin integration & C++ shim ABI

### 5.1 Module lifecycle
- The shim's `src/plugin-main.cpp` (typical template layout, §3.1) owns the module entry
  points (`obs_module_load` / `obs_module_post_load` / `obs_module_unload` with
  `OBS_DECLARE_MODULE` + plugin-support macros) and forwards into Rust (`lw_create` /
  `lw_destroy`, §5.3) — the single MODULE library is shim objects + Rust staticlib (§3);
  Rust registers: frontend event callback, dock (via shim), frontend hotkeys (§8), settings load.
  Full verified API surface (OBS 33.0.3 headers) and the reuse map: **Appendix D** — if an
  equivalent exists there, it is used; nothing in D.3 is reimplemented.
- `obs_module_unload` stops workers, closes links, removes hotkeys. No work may outlive unload.

### 5.2 Shim responsibilities (C++ only)
- Built with OBS's plugin-template toolchain per OS (MSVC/Win, clang/mac, gcc/Linux) against
  OBS 33's bundled Qt. Fact-checked: **OBS 33.0 removed Qt 6.4–6.9 support — Qt ≥ 6.10 is
  required** (33.0 release notes); pin buildspec deps to the OBS 33.0.3 obs-deps Qt6 prebuilt
  and record its exact version. Shim checks runtime `qVersion()` ≥ 6.10 and equality with the
  build-time minor at load; mismatch = log + refuse dock creation, never crash.
- Creates dock widgets from Qt Designer `.ui` files (`QUiLoader`), registers each with
  `obs_frontend_add_dock_by_id`-equivalent frontend API, forwards Qt signals to Rust.
- No business logic, no networking, no file I/O beyond `.ui` loading in C++.

### 5.3 C ABI between shim and Rust (normative surface)
Rust exports a staticlib; the shim `extern "C"`-links it. Callback struct (function pointers
set by Rust at init, all called on UI thread):

```c
typedef struct lw_callbacks {
  void (*on_ready)(void *ud);
  void (*on_action)(void *ud, const char *action_id, const char *payload_json);
  void (*on_text_changed)(void *ud, const char *field_id, const char *utf8);
  void (*on_selection_changed)(void *ud, const char *field_id, int index);
  void (*on_tab_changed)(void *ud, const char *tab_id);
  void *ud;
} lw_callbacks;

lw_handle   lw_create(const lw_callbacks *cb);          // core init (UI thread)
void        lw_destroy(lw_handle);                       // stop workers, free state
void        lw_set_ui_state(lw_handle, const char *ui_state_json); // core → widgets diff
const char *lw_shim_version(void);                       // ABI version string, must match
```

Rules: strings are UTF-8, borrowed only for call duration; JSON payloads are the *only*
structured channel shim↔core; widget object names in `.ui` files are the `field_id`/`action_id`
contract. State pushed core→shim is a coalesced diff; shim never queries core synchronously
from a signal handler beyond enqueueing the action.

### 5.4 Profile & settings ownership
- Plugin settings live in the plugin's own config dir (libobs module config path), JSON,
  schema-versioned (`settings_schema: 1`), **excluding secrets** (§12).
- Generated OBS artifacts (profile dir, collection JSON) are written by the builder (§8.2)
  into the active OBS profile area; rebuilds are whole-file and idempotent (deterministic
  ordering, stable names). The plugin never edits the user's non-plugin profiles/collections.

---

## 6. `ledwall-core` — plugin logic modules

| Module | Responsibility |
|---|---|
| `settings` | Load/save/migrate plugin settings (§7); Simple/Advanced mode flag |
| `catalogue` | Cabinet models + layout presets (§7.2); processor-read merge/override rules |
| `discovery` | NovaStar screen-config read (via `novastar-protocol`), display enumeration per OS, capture-device enumeration (via OBS sources at builder time; OS-level list for wizard) |
| `builder` | Profile + collection generation from layout (§8.2); zone partitioning; hotkey map; border overlay generation |
| `zones` | Assignment model + presets (§8.1); apply = visibility flips only |
| `sync` | Sync Check: collect negotiated formats (OBS capture readback, ATEM format, display mode, processor input), produce per-component chips (§10.4/§13) |
| `atem` | Session/state ownership over `atem-protocol`; PVW/PGM/transition/DSK/media/background intents |
| `streaming` | Stream/record state machine, presets (no keys), stats polling, cache-warning policy (§10.5) |
| `novastar` | Panel state over `novastar-protocol`: stored vs selected diff (Plan), Apply (backup-first), Restore list |
| `edid` | Timing calculation from layout resolution; helper invocation + result parsing (§9) |
| `secrets` | Credential-store abstraction (§12) |
| `update` | GitHub latest-release check, SHA-256 verify, download, OBS-restart prompt (§15) |
| `diag` | Redacted logging sink (§13) |

---

## 7. Data models

### 7.1 Plugin settings (JSON, schema v1 — illustrative fields)
```jsonc
{
  "settings_schema": 1,
  "mode": "simple" | "advanced",
  "layout": { "preset_id": "aowe128-18x2", "cabinet_model_id": "aowe-f500-128x256",
              "cols": 18, "rows": 2, "screen_width": 2304, "screen_height": 512,
              "source": "processor" | "catalogue" | "manual" },
  "sources": {
    "live_camera": { "kind": "atem-usb-c" | "capture-card" | "other-laptop", "device": "USB3.0 HD Video Capture", "format": "1920x1080@60" },
    "scripture_url": "http://… (non-secret part; key lives in credential store)",
    "media": ["backdrop", "branding"]
  },
  "zones": [ { "id": "left", "source": "live_camera" }, … ],
  "wide_source": "scripture",
  "border_style": 3,
  "presets": [ { "id": "sermon", "zones": {"left":"live_camera",…}, "wide": "scripture", "border": 3, "hotkey": "F5" } ],
  "atem": { "address": "192.168.1.37", "graphics_input": 2 },
  "stream": { "preset_id": "youtube-medium", "url": "rtmps://…/live", "credential_ref": "ledwall.stream.youtube.key" },
  "fps_standard": 60,
  "update_check": false
}
```

### 7.2 Catalogue
```jsonc
{ "cabinet_models": [ { "id":"aowe-f500-128x256", "name":"AOWE F500 class (128x256)",
    "width_px":128, "height_px":256, "verified":true, "source":"led-l2-protocols setup custom-grid formula" },
  { "id":"market-128x128", "name":"Market 128x128 (unverified)", "width_px":128, "height_px":128,
    "verified":false, "source":"common market size — confirm against cabinet/NovaLCT" } ],
  "presets": [ { "id":"aowe128-18x2", "cabinet_model_id":"aowe-f500-128x256", "cols":18, "rows":2, "favourite":true } ] }
```
Rules: screen size is always *computed* (`cols×width_px` × `rows×height_px`) and shown for
confirmation; unverified models carry the flag into every wizard/builder surface; a
processor-reported arrangement+size overrides catalogue values and is offered as a new
/editable entry (manual entry in the editor is the source of truth — D6).

### 7.3 Zone partitioning (builder algorithm)
- Zones tile the screen width in ~768 px columns: `zone_count = max(1, round(width/768))`,
  edges snapped so zones are equal where divisible (2304→3×768 exactly; other widths get
  the nearest equal split, remainder to the last zone — recorded in settings for diffing).
- Each zone sub-scene contains **every registered source** as an item (hidden except the
  assigned one); Wide scene contains every source scaled to full canvas; Full = Wide at 1:1
  centre crop behaviour matching the existing ALT scenes.
- Border overlay scene (nested, locked) + media items (`restart_when_active=true`) generated
  exactly as the canonical fixed manifest does (App. A §12.1).

---

## 8. Zone assignment, presets, hotkeys

### 8.1 Assignment model
- `SourceKind`: `LiveCamera | Scripture | Graphics(id) | Branding | Backdrop | AtemProgram | Media(id) | Blank`.
  Any zone and the Wide scene holds exactly one assignment; duplicates across zones allowed.
- Apply = `obs_sceneitem_set_visible` flips only (stable item identity; never add/remove at runtime).
- Persistence: assignments+presets in plugin settings *and* baked into the generated collection
  (visibility state), so OBS without the plugin still shows the last applied state.

### 8.2 Builder outputs
Profile `basic.ini` (canvas/output = screen res @60 fps, seeded defaults mirroring the TS app's
seeding rules), collection JSON (scenes/zones/border/hotkeys), projector scene. Deterministic
generation; rebuild diffs are shown before overwrite when a profile already exists.
Projector control uses the frontend API's `obs_frontend_open_projector(type, name, monitor,
geometry)` (verified in the OBS 33 frontend API docs; type `Scene`/`Source`, monitor index or
-1 windowed) with the monitor resolved by bounds/name at call time (display renumbering after
driver restarts — see `OBS_VERIFICATION.md` gotchas).

### 8.3 Hotkeys
Registered as OBS frontend hotkeys (persisted by OBS in the profile): zone-preset recall,
scene select, border styles — seeded with today's map (F1–F9 recipes, F10–F12 scenes,
Ctrl+1–6 border) and rebindable in Advanced settings. Synthetic-key caveat from verification
notes (OBS must be focused) is documented in the GUI help text.

---

## 9. EDID subsystem

### 9.1 `edid-core` generator ( normative port)
Port `obs/tools/edid_override.ts` function-for-function; parity gate: identical output blocks
for (1152×256@60), (2304×512@60), the pair, and custom grids. Algorithm (from the TS source):
porches unpacked from preferred descriptor 0 (`vBack` derived from its vBlank, polarities
forced +/+), pixel clock `ceil(milliHz·Htot·Vtot/10⁷)` in 10 kHz units, first timing placed in
first non-timing/non-name descriptor slot, dummy `0x11→0x10` normalisation, extension count
incremented, original extensions verbatim, new CTA block `02 03 04 00` carrying all timings as
18-byte descriptors from offset 4, per-block checksums. Timings input = calculated screen
resolution(s) from the layout (D5/D6), always including the full-screen native timing.

### 9.2 Helper CLI (one-shot, elevated)
`ledwall-helper <apply|reset|status> [--timings w:h:Hz,…] [--json]`; exit 0 ok, 2 validation,
3 not-found (monitor/processor display), 4 elevated-operation failure; stdout = single JSON line.
Fixed surface (D7): monitor matcher hard-coded per platform backend; timings re-validated in
helper (width/height 64–16384, Hz 24–240, ≤4 timings, total EDID ≤ 4 blocks + CTA headroom);
temp files helper-created (random names in `%TEMP%`/OS temp); no path/registry arguments accepted.

| Backend | Apply | Reset | Driver/display effect |
|---|---|---|---|
| Windows | Read EDID via registry (`Enum\DISPLAY\*<match>\Device Parameters`), import generated `EDID_OVERRIDE` via `reg.exe`, delete prior override first | Delete `EDID_OVERRIDE` value | Display-adapter restart (`pnputil /restart-device` first Display-class device; restart64 if bundled later) — screen flickers; UI warns |
| Linux | Runtime: write generated EDID to debugfs `edid_override` for the connector + trigger hotplug (fails under Secure Boot lockdown — reported, not fatal). Persistent: install file to `/usr/lib/firmware/edid/`, embed in initramfs, set `drm.edid_firmware=<connector>:edid/<file>` via detected distro tool (grubby/GRUB/systemd-boot); `pkexec` elevation | Runtime: debugfs reset (`echo -n reset > …/edid_override`). Persistent: remove cmdline entry + firmware file | Runtime takes effect on re-detect/hotplug; persistent route is reboot-class — UI states which path was used, never silent |
| macOS | Apple Silicon macOS 13+: runtime virtual EDID via private `IOAVServiceSetVirtualEDIDMode` (feature-detected at runtime; fail-soft if absent/broken), reapplied on display reconnect by the plugin. Intel: guided/verify-only (display-override plists unreliable on Sequoia+) | Clear virtual EDID / guided removal | Non-persistent by design on Apple Silicon (dropped on unplug/sleep/reboot); UI states this |

Status subcommand returns currently-offered modes for the target display (Sync Check input).

---

## 10. ATEM subsystem (`atem-protocol` + console/streaming)

### 10.1 Port scope (from `sofie-atem-connection`, MIT — App. A §12.5)
Transport framing/parser, command serializer/deserializer, `SwitcherState` model subset:
video format, inputs (tally PVW/PGM), transition (cut/auto + rate), keyers/DSK 1–2,
media pool (frame-store upload incl. chunking, still selection), streaming module
(start/stop, preset/bitrate, stats: bitrate, cacheUsed, uptime, resolution/fps).
Excluded: macros (GUI-only upstream too), DVE internals beyond what Mini Pro exposes.
Verified against the upstream tree (`src/commands/`): `Streaming/` (StreamingService/Stats/
Status/Duration/AudioBitrates commands), `DataTransfer/` (UploadRequest/Continue/Data/
FileDescription/Ack/Complete/Error + lock obtained/state — the media-upload chunk protocol),
`Media/` (MediaPool set/clear/capture stills), `DownstreamKey/` (full DSK command set), and
`MixEffects/Transition/` (Mix/Dip/DVE/Wipe/Stinger/Auto) all exist — the port scope above is
covered by upstream command families, ported module-for-module.

### 10.2 Session behaviour
UDP daemon connection (port 9990; 12-byte BE packet header, 11-bit length, hello/ack/retransmit
semantics per upstream `atemSocketChild`), reconnect with backoff, state resync on
connect, command queue with ack/timeout; all mutations are intents from `ledwall-core::atem`,
never direct socket writes from GUI code. Connection params (address) in settings; connection
chip in readiness header.

### 10.3 Console mapping (GUI → protocol intents)
PVW/PGM buttons → preview/program source commands; Cut/Auto+rate → transition commands;
DSK enable/source/fade → keyer commands with source restricted to the configured graphics
input (D10: graphics are OBS sources fed to ATEM — the panel selects/toggles the *OBS*
graphics source and the ATEM input it arrives on; background picker writes media-pool stills).

### 10.4 Sync inputs from ATEM
Video standard (format/fps) read back into Sync Check; mismatch vs 60p lock = red chip naming ATEM.

### 10.5 Streaming manager (core only, D11)
- Destination: preset catalogue (YouTube Medium/High etc. bitrate pairs) or custom RTMP(S) URL
  (validated scheme/host/path). Key: credential-store ref (§12), applied to switcher on
  destination change, never logged, never in settings/fixtures.
- State machine: `idle → starting → streaming → stopping → idle`, `error` with reason; record
  start/stop independent. Stats poll ≥1 Hz while streaming.
- Cache policy (learned live): warn at cacheUsed ≥70% ("suggest one preset lower"), critical
  ≥85% — the 3%→54%-in-60 s Starlink climb is the reference incident in `OBS_VERIFICATION.md`.

---

## 11. NovaStar subsystem (`novastar-protocol`)

### 11.1 Scope (D9)
Serial/USB control link only: read stored screen config (arrangement, cabinet size,
resolution), layout status vs selected, plan (diff), apply (backup-first), restore from
backup list. Clean-room reimplementation with golden-byte parity against vectors frozen
from the TS `@novastar/*` paths (App. A §12.4). Ethernet/native streaming deferred.

### 11.2 Behavioural spec (derived from TS artefacts)
- `test_topology.ts` status/plan/apply/restore semantics, incl. active-only safety and
  the `.oscfg`/`.scr`/`rcfgx` backup format under `devices/aowe/f500/backups/` (36 per-cabinet
  `.rcfgx` files; restore parses/verifies before touching the processor).
- Screen-config read feeds discovery (§6): arrangement + cabinet pixel size → calculated
  resolution → catalogue override (D5/D6). Failure/unreachable ⇒ manual fallback path, never blocking.
- Apply flow: backup current → plan diff shown → confirm → apply → readback verify → restore
  offered on any mismatch. All live operations supervised-only, never during services (§16).

### 11.3 Transports (crate-internal)
Serial (per-device defaults captured from TS `serial` package in Phase 0 — baud/framing
recorded into fixtures, not assumed) and USB (from `@novastar/usb`). Platform device
enumeration: COM / `/dev/ttyUSB*` (+udev note) / `/dev/cu.*`. Upstream monorepo packages
verified present at `sarakusha/novastar`: `codec`, `native`, `net`, `screen`, `serial`,
`taurus`, `usb` — v1 ports `screen` + `serial` + `usb` (+ the `codec` encoding parts they
need); `net` (Ethernet) and `taurus` are out of v1 scope.

---

## 12. Security model

- **Credential store abstraction** (`secrets` trait): Windows DPAPI Credential Manager,
  macOS Keychain, Linux Secret Service. Keys: stream keys per streaming preset (+ Scripture
  URL secret component). Stored values referenced by name only in settings (`credential_ref`).
- **Redaction:** single logging macro wraps `obs_log` + optional file sink; redactor strips
  RTMP URLs' key segments, credential values, tokens. Fixture scrubber is a required CI step
  for any captured session (grep gate for key patterns before commit).
- **Helper:** §9.2 fixed surface; UAC/admin prompt is the consent boundary; helper is not a
  service and holds no listening socket.
- **Updates:** HTTPS GitHub latest only; SHA-256 of downloaded zip verified against the
  release-published digest before any swap prompt (§15); no silent installs.
- **IPC:** shim↔core is in-process (no socket). ATEM/NovaStar links are LAN/USB to trusted
  local devices; addresses come from settings, never from network discovery responses.

---

## 13. Diagnostics & logging
- `obs_log` levels: error/warn/info/debug; Advanced mode exposes a log view (redacted).
- Sync/diagnostic readouts: capture-declared vs negotiated format, dropped frames per source
  (OBS stats), ATEM stats, helper last-result JSON. No telemetry/phone-home anywhere.

---

## 14. Latency engineering (60p lock implementation)

Sync Check data sources, collected at 1 Hz while the dock is visible:
OBS profile fps (settings), Live Camera source negotiated format (source properties readback),
ATEM video standard (protocol state), Windows/Linux/macOS active display mode for the
projector screen, processor input format (NovaStar read where available).
Mismatch matrix: any component ≠ 60p progressive ⇒ its chip red with expected-vs-actual text.
Phase 0 blink measurement (slo-mo phone against wall, toggle a test source) over
route (a) USB-C webcam vs route (b) HDMI→capture decides the wizard's recommended
Live Camera wiring and the capture-format default (YUY2 uncompressed preferred at 1080p60
where the dongle allows).
Fact-checked hardware notes: ATEM Mini Pro's official specs list **Video Input Re-Sync and
Frame Rate/Format Converters on all 4 HDMI inputs** (mixed-rate inputs are converted in
hardware — still buffered per input, hence the 60p lock). Its USB-C webcam output is
**MJPEG-compressed program** (compressed and delayed vs the uncompressed HDMI program out;
current manual supports 1080p60 — the negotiated format is nevertheless verified live by
Sync Check, never assumed). DVE PiP exists on Mini Pro; guidance remains: straight program
path for the wall feed unless PiP is intended.

---

## 14A. Remote support — Tailscale session, browser desktop, operator API (Advanced mode)

A technician joins the operator's laptop for a timed, consented support session and can work
at two levels: **full desktop control from a browser** (nothing installed technician-side beyond
a browser) and the **operator API** (plugin actions callable remotely, no desktop needed).
Transport/identity is the system **Tailscale** client (never embedded, never a hosted relay —
see Appendix E for the audited Tailscale API surface).

### 14A.1 Session lifecycle & join model (D19, D22)
State machine: `off → joining → active → expiring → off`.
1. **Prerequisites (checked, never silently installed):** Tailscale client + daemon present per OS
   (CLI `tailscale status --json` via the `support` module's typed CLI wrapper; direct LocalAPI
   over the daemon socket is a Phase 0 alternative — CLI wrapper is v1 baseline). Installer offers
   the official download link; it does not bundle Tailscale.
2. **Start:** operator pastes a **single-use, tagged auth key** the technician generated in the
   support tailnet's admin console (masked field; memory-only — treated exactly like a stream key
   under §12: never stored, logged, or fixtured; cleared on session end). Duration preset
   30/60/120 min (default 60). Plugin runs the local equivalent of
   `tailscale up --authkey=… --hostname=ledwall-<site>-<rand4> --accept-dns=false`
   (`--accept-dns=false` = no disruption to the church network's DNS; technician connects by the
   MagicDNS name / 100.x address displayed in-tab with a copy button).
3. **Consent screen (session start, explicit checkboxes):** ☐ remote desktop viewing/control
   (default on — the point of the session), ☐ operator-API actions (default **off**, §14A.3).
   A persistent banner + readiness-header chip show *"Technician connected until HH:MM"* with a
   one-click **Disconnect now** (immediate local logout) available at all times.
4. **End:** T-10 min warning in header/tab; at expiry the plugin runs local logout
   (`tailscale logout`/`down`), stops both servers (§14A.2/§14A.3), burns the session token,
   wipes the auth key from memory. The technician expires/deletes the device on their side
   (Tailscale control API `POST /device/{deviceId}/expire` or console — their token, their
   machine; **no API token is stored on this laptop in v1**, D22). A redacted local audit entry
   (start/end, duration, device hostname, device id if known) is retained.

### 14A.2 Browser desktop (all three OSes in v1, D20)
- **Server:** session-only HTTP + WebSocket server in the `support` module, bound to the
  Tailscale interface address only (or exposed via `tailscale serve` for MagicDNS HTTPS +
  viewer-identity headers). Never bound to LAN/WAN interfaces; **Funnel is never used**.
  Zero threads when no session is active.
- **Viewer:** static HTML/JS served by the plugin (canvas + toolbar: countdown, quality/fps
  controls, Disconnect). Frames are **binary** WebSocket messages (JPEG), input is JSON events.
- **Capture/input trait** (one backend per OS, all ship in v1; Phase 0 spikes each):
  | OS | Capture | Input injection | Notes |
  |---|---|---|---|
  | Windows | DXGI Desktop Duplication | `SendInput` | Reference platform; no legacy `mouse_event`/`keybd_event` |
  | macOS | ScreenCaptureKit | `CGEventPost` (Accessibility permission, explained in-session) | Apple Silicon + Intel |
  | Linux | X11 (XCB/XShm) direct; PipeWire portal fallback on Wayland (OS permission prompt) | XTest (X11) / libei-remote (Wayland) | Wayland is the weak spot: portal-denied = guidance state, never silent failure |
- **Pacing (clean-room techniques, Appendix E.1):** capture runs **only while a viewer is
  connected** (on-demand start/stop), drift-compensated timer (`sleep = interval − elapsed`),
  operator-adjustable fps/quality knobs with low defaults (troubleshooting needs ~15 fps legible
  text, not 60). No OS-capture loop exists outside a session.
- **Desktop readiness checks** (surface + guide, never silently enable): Windows RDP state is
  *informational only* here (the viewer above is the desktop path; RDP remains an alternative
  for the technician's own client); macOS Accessibility grant state; Linux portal grant state.

### 14A.3 Operator API — full plugin actions (D21)
- **Parity by construction:** GUI (§5.3 shim actions) and API both dispatch into the same
  `ledwall-core` action set (zones/presets/border/projector, ATEM switching/DSK/backgrounds/
  graphics, stream/record control, NovaStar status/plan, diagnostics export). No duplicate logic.
- **Surface:** `GET /api/v1/status|sync|logs|diagnostics.zip` (always available in-session);
  action endpoints mirroring the §5.3 action IDs, grouped by domain. Auth = short-lived
  per-session token (shown to operator, given to technician out-of-band) **or** Tailscale Serve
  identity headers when Serve is the transport — Phase 0 picks one primary, both are session-scoped.
- **Consent & guardrails:** writes require the §14A.1 API-actions consent (default off).
  Destructive actions (NovaStar apply/restore, EDID apply/reset, stream-key/destination change)
  additionally require an operator confirm prompt **in the plugin**, deny-by-default after 30 s.
  The EDID helper's OS elevation prompt (UAC/pkexec) is an invariant no API call can bypass.
- **Audit:** every API call and desktop connect/disconnect is appended to the live activity
  feed in the tab + redacted local log (timestamp, endpoint/action, result — never secrets,
  never typed input *content*).

### 14A.4 Placement
Advanced-mode tab **Remote Support**; readiness header gains a support chip
(`off` / `active mm:ss` / red <10 min). Phase **6.5** (after streaming, §17); Phase 0 spikes:
per-OS capture+input proof, `tailscale up/logout` cycle, Serve-vs-bind decision.

---

## 15. Packaging, installer, updates

- **Artifacts per OS:** plugin binary (`.dll`/`.so`/`.dylib`) + shim .ui data + helper binary,
  zipped per release with published SHA-256. Unsigned (D18): SmartScreen/Gatekeeper walkthrough
  in installer; macOS interim ad-hoc sign + quarantine instructions (notarization revisited only if friction demands).
- **Installer (`ledwall-installer`, Rust):** OBS-closed guard (process check, block with instructions),
  copy payload using the **OBS 33 new layout** (fact-checked against OBS 33.0.3 behaviour):
  Windows installed `C:\ProgramData\obs-studio\plugins\<name>\<name>.dll` + `data\` beside it
  (admin; DLL filename must equal folder name; legacy `Program Files\obs-plugins\64bit` loads in
  33 marked Legacy but is dropped in 34.0 — never target it; `%APPDATA%\obs-studio\plugins` is not
  searched on Windows), portable OBS `<obs>\plugins\` same layout; Linux `~/.local/share/obs-studio/plugins`;
  macOS `~/Library/Application Support/obs-studio/plugins`. Linux udev-rules note file,
  first-run hint that OBS will open on the Setup tab. Console UI in
  the same plain-language style as the v1.2.0 setup app.
- **Updates:** in-plugin check (Advanced-gated, off by default) → GitHub latest → checksum →
  download → "restart OBS to apply" (running plugin DLL is locked). Installer re-run is the manual path.
- **Versioning:** plugin semver = repo tag; `settings_schema` migrations are explicit and tested.

---

## 16. Testing strategy
- **Golden parity (offline, `cargo test`):** EDID block bytes (§9.1); NovaStar frame bytes
  (App. A §12.4 vectors); ATEM serialization/state fixtures (§10.1); profile-builder snapshots
  vs `LED_18x2_2304x512_RGB_v3_fixed.json` structure for 18×2/9×1.
- **Ported scenarios:** `setup/setup.test.ts` flows (install→inject→fresh→uninstall equivalents
  for the builder/wizard), `tests/core.test.ts` / `tests/topology.test.ts` scenarios.
- **Fakes:** scrubbed ATEM daemon sessions replayed by `ledwall-testkit`; virtual serial/USB
  loopback from NovaStar vectors. No hardware in CI-style runs (and no GH runner assumed — local `cargo test` is the gate, as with v1.1.3/v1.2.0).
- **Hardware (supervised, non-service windows only):** ATEM scripted sessions incl. real
  YouTube test streams (unlisted, short, rotate key after); NovaStar live read + apply→restore
  round-trip with cabinets present; blink latency measurement; EDID apply→verify→reset on Windows.
- **Secret gate:** fixture-diff grep for key/token patterns in CI/local pre-commit step.

---

## 17. Delivery slices — every release is a complete, deployable update (0.1 → 1.0)

Work is delivered as **vertical slices**, not horizontal layers: each numbered release is a
complete feature users can install and run (full installer asset + in-plugin update path from
v0.1 onward), and each subsequent release is an update on top of it until **v1.0** (all
D1–D22 acceptance criteria met on all three OSes). Status lives in `ROADMAP.md`; dated
evidence lives in `PROGRESS.md`.

**Rollout rule:** Windows-first per slice (reference platform), macOS/Linux parity completed
in follow-up updates and swept clean by v0.8; v1.0 requires full parity + fresh-machine
rehearsal on Windows, macOS, and Linux. D20 ("all OSes") therefore reads: *all OSes by 1.0*.

| Ver | Slice | Scope (in) | Exit gate |
|---|---|---|---|
| **M0** *(internal milestone, not a release)* | Spikes & oracles | Shim proof-of-life dock (Win + 1 other OS); ATEM capture harness + oracle fixtures; NovaStar vector freeze + control-link read; helper IPC POC; blink latency measurement (USB-C vs HDMI capture routes); macOS EDID feasibility; `atem-protocol` + `novastar-protocol` + `edid-core` parity-green headless | Each spike answers go/no-go with measured results recorded in `PROGRESS.md` |
| **0.1** | **Wall Builder** | Installer (Win; other OSes if no extra cost) + plugin shell (Setup/Wall/Settings tabs, readiness header); catalogue (manual entry + seeded presets, §7.2); profile/collection builder (§8.2) generalised from the canonical fixed manifest; zone assignments + presets + hotkeys (§8); border; projector (App. D `obs_frontend_open_projector`); EDID shown as *guidance only* (required timings computed, no apply yet) | Fresh-machine install → built profile matches canonical 18×2 structure (snapshot parity, App. A §12.1); service-usable without the TS setup app; settings schema v1 |
| **0.2** | **EDID** | `ledwall-helper` Windows backend + EDID panel (§9.2: apply/reset/status), Sync Check display leg (§14); Linux/macOS paths guided/virtual per §9.2, completed in 0.8 | Windows override byte-identical to `edid_override` (§9.1); apply→verify→reset round-trip supervised |
| **0.3** | **NovaStar Read** | Control-link discovery (§11): processor stored-layout read → auto-resolution proposal in wizard; NovaStar panel read-only (status + Plan diff) | Live read against CMS130 (supervised); manual fallback exercised with processor absent |
| **0.4** | **NovaStar Write** | Backup-first apply/restore + restore list (§11.2) | Supervised apply→restore round-trip on the real wall; backup verified restorable |
| **0.5** | **ATEM Console** | PVW/PGM, transitions, DSK, media-pool backgrounds, OBS-graphics routing (§10.3) | Scripted switching/DSK session vs real Mini Pro (non-service window); fixture parity holds |
| **0.6** | **Streaming** | Generic RTMP(S) presets + credential-store keys, stream/record control, live stats + cache warnings (§10.5) | Real YouTube test stream started/stopped from GUI (unlisted, key scrubbed/rotated) |
| **0.7** | **Remote Support** | §14A in full on Windows: Tailscale session lifecycle, browser desktop (DXGI backend), operator API (full actions, consent/audit) | End-to-end session: join → browser desktop → API action → timed auto-logout, supervised |
| **0.8** | **OS Parity sweep** | macOS/Linux completions: capture/input backends (ScreenCaptureKit, X11/PipeWire), EDID mac/linux paths (§9.2), credential stores, installer rehearsals | Feature checklist green on all 3 OSes; fresh-machine rehearsal ×3 |
| **0.9** | **Hardening** | Diagnostics bundle export, catalogue-editor polish, update-check grace UX, locale `en-US` completeness, regression sweep (all parity suites + prior slices) | No open P1 defects; rollback (prior-version reinstall) rehearsed |
| **1.0** | **Release** | Freeze: D1–D22 acceptance verified; signed checksums published; docs (operator guide successor) final | All slice gates green on Win/macOS/Linux; fresh-machine rehearsal ×3 OSes |

**Per-slice invariants:** full installer release asset (SHA-256 published) · in-plugin updater
works from 0.1 onward · settings migrate **forward-only** (older settings open with defaults for
new fields; schema version bumps are tested) · previous release assets stay downloadable
(rollback = reinstall prior version; settings newer than the binary warn, never corrupt silently) ·
parity/supervised-hardware gates scoped to the slice; live-service safety (§16) always applies.

## 18. Risks (normative mitigations in §§ above)
Qt/ABI mismatch (shim version check, Phase 0 spike) · ATEM protocol port size (fixture gate before GUI) ·
undocumented NovaStar control protocol (golden vectors first, manual fallback always) ·
macOS EDID limits (Apple-Silicon virtual-EDID non-persistence + private-API breakage risk, §9.2) · unsigned binaries (fixed helper surface,
checksums, walkthroughs) · live-service safety (hardware tests scheduled, backups first) ·
remote-support surface (session-only servers bound to the tailnet interface, consent toggles,
confirm-gated destructive API actions, full audit feed — §14A; per-OS capture/input is the long pole, spiked in Phase 0).

---

## Appendix A — Source references in `led-l2-protocols` and upstream

Base: <https://github.com/beznet22/led-l2-protocols/blob/main> (pin: `ffc3afb6322ec0a25aadcdcb324f2d14baf4d420`;
re-pin at fixture capture and record the hash with fixtures). Full mapping with hyperlinks:
`docs/ledwall-control-obs-plugin-plan.md` §12 in this repo. Headlines:

- **Collection/profile:** `obs/LED_18x2_2304x512_RGB_v3_fixed.json`,
  `obs/profile_LED_Wall_2304x512_basic.ini`, `obs/manifests/legacy/LED_18x2_2304x512_RGB_v3*.json`,
  `obs/tools/legacy/fix_manifest.ts`, `obs/tools/legacy/apply_hotkeys.ts`,
  `obs/OPERATOR_GUIDE.md`, `obs/OBS_VERIFICATION.md`.
- **Setup app (superseded UX spec):** `setup/main.ts`, `setup/paths.ts`, `setup/prompts.ts`,
  `setup/edid.ts`, `setup/setup.test.ts`, `setup/README.md`; legacy `led-wall-setup`, `install.cmd`.
- **EDID:** `obs/tools/edid_override.ts` (generator), `obs/tools/apply_edid_timings.ps1`,
  `obs/tools/reset_edid_override.ps1`, `obs/tools/setup_led_laptop.ps1`, `obs/tools/cleanup_led_laptop.ps1`.
- **NovaStar (ours):** `devices/aowe/f500/test_topology.ts`, `devices/aowe/f500/single_cabinet.md`,
  `devices/aowe/f500/backups/*` (`.oscfg`, `.scr`, `rcfgx/`), `core/stream_engine.ts`,
  `core/device_codec.ts`, `core/mock_codec.ts`, `core/ether.ts`, `core/query_pcap.ts`,
  `tests/core.test.ts`, `tests/topology.test.ts`, `docs/BLUEPRINT.md`.
- **NovaStar (upstream, MIT):** <https://github.com/sarakusha/novastar> — `@novastar/screen` ^3.5.0,
  `@novastar/serial` ^3.5.0, `@novastar/native` ^3.4.0, `@novastar/usb` ^0.1.0; docs <https://sarakusha.github.io/novastar/>.
  Clean-room reimplementation with golden parity (D9).
- **ATEM (upstream, MIT):** <https://github.com/Sofie-Automation/sofie-atem-connection>
  (`atem-connection`, port source §10) and <https://github.com/guycochran/atem-mcp-server>
  (MCP oracle driver; mapping inventoried, transport discarded).
  In-repo ATEM artefacts: `obs/tools/atem_media_stills.ts`, `obs/tools/atem_stream_test.ts`,
  ATEM sections of `obs/OBS_VERIFICATION.md`.
- **Release precedents:** `obs/tools/package_release.sh`, `.github/workflows/release.yml`,
  `.github/workflows/ci.yml`, `VERSION`.

## Appendix B — Decision log
D1–D18 as recorded in the plan (§11 there). Cross-platform (D3) and the corrected live
topology (ATEM inside the wall path, §2/§14) are normative over earlier working notes that
described the ATEM USB path as abandoned or the wall path as ATEM-free.
**D19** Remote support joins the **support tailnet via pasted single-use auth key**, 60-min
timed auto-logout, **no stored API token in v1** (§14A.1). **D20** Browser desktop (full
remote control from a browser over the tailnet) ships on **all 3 OSes in v1** behind a
per-OS capture/input trait (§14A.2). **D21** Operator API exposes **full plugin-action
parity** behind session consent (default off), confirm-gates and a live audit feed (§14A.3).
**D22** RemoteDesk (E1) and Tailscale (E2) references are **audited, clean-room/API-only**
— concepts reimplemented, no code reused (Appendix E).

## Appendix C — Glossary
**CMS130** NovaStar sending processor (control link + HDMI input). **AOWE F500** receiving
cards/cabinets downstream. **Live Camera** OBS source carrying ATEM program into OBS zones.
**SCALE ON/OFF** NovaStar processor scaling mode (ON for 9×1 test with 2304-wide input;
OFF = 1:1 for full wall). **Sync Check** readiness-header format agreement display (§14).
**Golden vector** frozen input/output byte+state pair from the reference implementation.

---

## Appendix D — OBS API inventory (fact-checked against OBS 33.0.3 headers)

Source of truth: `obs-studio` tag **33.0.3** headers — `frontend/api/obs-frontend-api.h`,
`libobs/obs.h`, `libobs/obs-hotkey.h`, `libobs/obs-module.h`, `libobs/obs-data.h`,
`libobs/obs-properties.h`, `libobs/obs-source.h`, `libobs/obs-scene.h`, `libobs/obs-config.h`.
**Rule: if the capability below exists, the plugin uses it — no hand-rolled equivalents**
(no private profile polling, no custom hotkey capture, no hand-written JSON scene files
where libobs scene APIs + OBS save suffice; the Phase 0 builder spike picks between
programmatic scene construction and file generation, both OBS-native paths).

### D.1 Frontend API (`obs_frontend_*`, ~110 functions) — reuse map
| Plugin need | Existing API (verified) | Notes |
|---|---|---|
| Dock windows in OBS UI | `obs_frontend_add_dock_by_id`, `obs_frontend_add_custom_qdock`, `obs_frontend_remove_dock` | Shim (§5.2) registers the tabbed dock; OBS provides the Docks-menu toggle. Custom (non-toggle) dock also available. |
| React to OBS state changes | `obs_frontend_add_event_callback` + `obs_frontend_event` enum (44 events: `SCENE_CHANGED`, `SCENE_LIST_CHANGED`, `PROFILE_CHANGED(_LIST)`, `SCENE_COLLECTION_CHANGED(_LIST)`, `STREAMING_*`, `RECORDING_*` incl. paused, `TRANSITION_*`, `PREVIEW_SCENE_CHANGED`, `STUDIO_MODE_*`, `VIRTUALCAM_*`, `SCREENSHOT_TAKEN`, `CANVAS_ADDED/REMOVED`, `THEME_CHANGED`, `EXIT`, …) | Replaces all polling for scene/profile/collection/stream state in the readiness header (§6). |
| Save sequencing | `obs_frontend_add_save_callback` / `add_preload_callback` (+remove) | Plugin/settings flush hooks around OBS's own save. |
| Profiles | `obs_frontend_get_profiles`, `get_current_profile(_path)`, `set_current_profile`, `create_profile`, `duplicate_profile`, `delete_profile`, `get_profile_config` (returns `config_t*`) | Builder creates/selects its profile through OBS (`create_profile` + `config_t` writes for Video fps/resolution) instead of hand-typing `basic.ini` where the API reaches. |
| Scene collections & scenes | `get_scene_collections`, `get_current_scene_collection`, `set_current_scene_collection`, `add_scene_collection`(?) — verified: `obs_frontend_add_scene_collection` present in header list; `get_scenes`, `get_current_scene`, `set_current_scene`, `get_current_preview_scene`, `set_current_preview_scene`, `set_preview_program_mode`, `preview_program_trigger_transition` | Collection/scene switching + Studio Mode handled by OBS; plugin never edits the live collection behind OBS's back without save deferral (`obs_frontend_defer_save_begin/end` verified). |
| Projector (wall output) | `obs_frontend_open_projector(type, name, monitor, geometry)` — type `Scene`/`Source`/`StudioProgram`/`Multiview` (case-insensitive), monitor index or -1 windowed w/ Qt geometry | §8.2 projector control; monitor resolved by bounds/name at call time. |
| OBS-native dialogs | `obs_frontend_open_source_properties`, `open_source_filters`, `open_source_interaction`, `open_sceneitem_edit_transform` | Scripture URL / camera-device editing reuses OBS's own properties UI instead of shim-duplicated forms where feasible (§4.1 step 2). |
| Transitions | `get_transitions`, `get/set_current_transition`, `get/set_transition_duration`, `get_tbar_position`/`set_tbar_position`/`release_tbar` | OBS-side transition state for Wall tab readouts (ATEM transitions remain protocol-side, §10). |
| Streaming/record (OBS outputs) | `streaming_start/stop/active`, `recording_start/stop/pause/paused/split_file/add_chapter`, `replay_buffer_*`, `get_streaming_output`, `get_recording_output` | Available primitives; v1 streaming is ATEM-encoder-side (D11) — these exist if an OBS-output mode is ever added, no reinvention needed. |
| Streaming service/key handling by OBS | `get_streaming_service`, `set_streaming_service`, `save_streaming_service` (returns `obs_service_t*` w/ `obs_data` settings) | Documented alternative to D12: OBS persists service settings (incl. key) in profile config. **Not** adopted for ATEM keys (DPAPI/store decision stands); noted so the trade-off is explicit. |
| Virtual camera | `start_virtualcam/stop_virtualcam/virtualcam_active`, `get_virtualcam_output` | Available for the OBS-graphics→ATEM-input route (§10.3): VirtualCam appears as a webcam to other software on the same machine; hardware ATEM ingest still needs a capture hop into it — plugin documents, doesn't fake. |
| Screenshots/verification | `take_screenshot`, `take_source_screenshot`, `get_last_screenshot/recording/replay` | Diagnostics (Advanced) reuse these instead of custom capture code. |
| Safety/misc | `is_safe_mode_enabled`, `is_theme_dark`, `get_locale_string` + `push/pop_ui_translation`, `reset_video`, `save`, `add_undo_redo_action`, sceneitem copy/paste (`copy/paste_sceneitem`, `can_paste_sceneitem`), canvas mgmt (`add_canvas`, `get_canvases`, `remove_canvas` — new in 33) | Canvas API is a Phase-0-evaluate alternative to projector; projector remains default (proven manual workflow). Undo/redo action available for builder mutations. |

### D.2 libobs module / hotkey / data / properties APIs
| Need | Existing API (verified) |
|---|---|
| Module lifecycle | `obs_module_load` / `obs_module_post_load` / `obs_module_unload` (module entry points), `obs_module_name/author/description/ver`, `obs_module_get_config_path` (per-plugin config dir — **settings home**, §5.4: use this + `obs_data`, no hand-rolled path logic), `obs_module_text`/`get_string` (localisation tables in `data/locale`), `OBS_MODULE_USE_DEFAULT_LOCALE` pattern from the template. |
| Source/scene/output/service registration | `obs_register_source/output/encoder/service` — **not needed** (plugin registers no new source types; generated collections reuse built-in sources: capture devices, browser, media, scenes). Stated to prevent scope creep. |
| Frontend hotkeys | `obs_hotkey_register_frontend`, `obs_hotkey_pair_register_frontend`, `obs_hotkey_unregister`, `obs_hotkey_save/load(_bindings)`, `obs_hotkey_set_name/description`, `obs_hotkey_inject_event`. §8.3 presets register here; OBS persists bindings in the profile for free. |
| Scene construction/manipulation | `obs_scene_create(_private)`, `obs_scene_add`, `obs_scene_find_source(_recursive)`, `obs_scene_enum_items`, `obs_scene_duplicate`, groups (`obs_scene_add_group(2)`, `obs_sceneitem_group_*`), `obs_sceneitem_set_visible/visible`, `set_locked`, `set_pos/rot/scale`, `set_bounds(_type/_crop/_alignment)`, `set_order_position`, `set_info2`, `get_id/set_id`, `obs_sceneitem_save`, transitions per item (`set_transition`, `do_transition`). Zone builder (§8.2) is built from these primitives. |
| Sources | `obs_source_create(_private)`, `get_settings`/`update` (`obs_data` in/out), `get_properties`/`update_properties`, `get_width/height/id/type/name`, `show_preloaded_video`. Media-source control: `obs_source_media_play_pause/restart/set_time/get_time/get_duration/get_state/ended/started/stop/next/previous` — zone media buttons reuse these, not bespoke players. |
| Settings persistence | `obs_data_*` full JSON data API (`create`, `create_from_json(_file)(_safe)`, `save_json(_safe)`, typed getters/setters, arrays/objects, defaults/autoselect) — plugin settings IO (§7.1) goes through `obs_data` in the module config dir, gaining atomic-safe saves OBS already hardened. |
| Custom property UIs (only if plugin ever registers a source) | `obs_properties_create/add_*` (bool/button/color/list/path/text/font/frame_rate/group…), `obs_property_list_*`, modified callbacks — inventoried so nobody hand-rolls Qt property forms; not used in v1 (no custom source types). |
| Global/profile config | `obs_frontend_get_profile_config` / `get_global_config` / `get_user_config` (`config_t` via obs-config/util), `obs_frontend_get_app_config`; video levels/locale/theme setters in `obs.h`. Builder writes profile Video section through these where reachable (Phase 0 spike confirms reach). |

### D.3 Explicit non-reinventions (decisions locked by this audit)
1. No custom hotkey capture/keyboard hooks — `obs_hotkey_register_frontend` only.
2. No polling loops for scene/profile/stream state — frontend events only.
3. No hand-rolled projector window — `obs_frontend_open_projector` only.
4. No hand-rolled properties forms for built-in sources — native dialogs (`open_source_properties`).
5. No private JSON settings writer — `obs_data` + `obs_module_get_config_path`.
6. No custom screenshot/record/stream plumbing for OBS-side outputs — frontend APIs above.
7. Builder writes scenes via libobs APIs and lets OBS persist (`obs_frontend_save`, save callbacks, defer-save) — file-level collection JSON generation (current TS approach) is fallback only if the Phase 0 spike proves programmatic building can't reproduce the canonical collection structure.

---

## Appendix E — Audited references & clean-room register

Every external reference this architecture relies on, with how it was audited and its
disposition. **Rule: nothing is copied from a reference whose licence doesn't permit it;
"clean-room" means behaviours/techniques are reimplemented in Rust from our own
behavioural description below, with parity tests where a protocol demands byte equality.**

| # | Reference | Licence (verified) | Audit performed | Disposition |
|---|---|---|---|---|
| E1 | [pfurpass/RemoteDesk](https://github.com/pfurpass/RemoteDesk) @ `179d6e7769ffac3af9c5c7485c32a72780993e0d` (C#/.NET 8, WinForms client + ASP.NET/SignalR relay) | **None found** — GitHub API `license: null`, `/license` 404 → all rights reserved | README + `Client/Form1.cs` (311 lines: GDI `CopyFromScreen`, JPEG quality/interval knobs, drift-compensated timer, Base64 frames over SignalR, `mouse_event`/`keybd_event` input, JWT relay, hard-coded users) | **CLEAN-ROOM, concepts only.** Adopted behaviours (reimplemented in Rust, §14A.2): on-demand capture start/stop, drift-compensated pacing, fps+quality knobs with low defaults, status-colour/reconnect UX. Prohibited: any code copy/translation, the ASP.NET/SignalR/JWT relay design, Base64 framing, legacy input APIs. No network/capture code from this repo enters the plugin. |
| E2 | [Tailscale API v2](https://tailscale.com/api-docs) — OpenAPI spec at `api.tailscale.com/api/v2?spec` (60 paths, audited live) + device-sharing docs | API use under Tailscale's terms; client is open source (BSD-3-Clause, `tailscale/tailscale`) — **not linked or copied** | Full path inventory parsed from the spec: `/tailnet/{t}/keys`, `/device/{id}/expire`, `/device/{id}/attributes`, `/device/{id}/device-invites`, device list/delete; verified constraint that device invites cannot be created with OAuth-client tokens | **API USE ONLY.** Plugin drives the locally installed `tailscale` client/daemon (CLI wrapper, §14A.1); technician-side expiry via their own API/console token. No Tailscale code is vendored or reimplemented. |
| E3 | [Sofie-Automation/sofie-atem-connection](https://github.com/Sofie-Automation/sofie-atem-connection) (npm `atem-connection`) | MIT | Tree audit: `src/commands/{Streaming,DataTransfer,Media,DownstreamKey,MixEffects/Transition}`, `src/state`, test fixtures present | **PORT (module-for-module)** per D8, parity vs oracle fixtures; MIT notice retained in the `atem-protocol` crate (§10.1). |
| E4 | [sarakusha/novastar](https://github.com/sarakusha/novastar) (`@novastar/*` monorepo: codec/native/net/screen/serial/taurus/usb) | MIT | npm registry metadata (versions/licence) + repo tree audit | **CLEAN-ROOM reimplementation** (stricter than MIT requires, D9): golden bytes frozen from TS behaviour (§12.4/App. A), Rust written to match. MIT notice retained for reference-derived fixtures. |
| E5 | OBS Studio / libobs / obs-frontend-api headers + docs (tag 33.0.3) | GPLv2 | Header-level audit (Appendix D) | **Link/use as designed.** Plugin licence must be GPLv2-compatible because it links libobs (same posture as obs-websocket) — Phase 0/Legal check recorded here; no libobs code is copied into Rust crates. |
| E6 | `obsproject/obs-plugintemplate`, `obsproject/obs-websocket` | GPLv2 (template/plugins) | Tree/CMake/workflow audit (§3.1) | **Structure adopted** (skeleton, buildspec, workflows); no code copied beyond template boilerplate macros under its own terms. |
