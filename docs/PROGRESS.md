# LED Wall Control — Progress log

Dated evidence log (newest first). Each entry: what was done, how it was verified,
blockers, next action. Secrets never recorded. Design authority: [ARCHITECTURE.md](ARCHITECTURE.md);
slice status: [ROADMAP.md](ROADMAP.md).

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
