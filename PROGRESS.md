# LED Wall Control — Progress log

Dated evidence log (newest first). Each entry: what was done, how it was verified,
blockers, next action. Secrets never recorded. Design authority: [ARCHITECTURE.md](ARCHITECTURE.md);
slice status: [ROADMAP.md](ROADMAP.md).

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
