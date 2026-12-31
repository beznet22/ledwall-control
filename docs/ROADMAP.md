# LED Wall Control — Roadmap

Delivery is **vertical slices**: every numbered release is a complete, deployable feature,
and each subsequent release updates it until **v1.0**. Windows-first per slice; macOS/Linux
parity completes by v0.8; v1.0 requires all three OSes. Normative design: [ARCHITECTURE.md](ARCHITECTURE.md).
Evidence and dated detail: [PROGRESS.md](PROGRESS.md).

Status legend: ⬜ not started · 🚧 in progress · ✅ done (link = release/tag or evidence entry)

| Ver | Slice | Scope in one line | Status |
|---|---|---|---|
| M0 | Spikes & oracles (internal) | Shim proof dock; ATEM/NovaStar oracle fixtures; protocol crates parity; helper POC; blink latency test; macOS EDID feasibility | 🚧 |
| 0.1 | Wall Builder | Installer + dock shell + catalogue + profile builder + zones/presets/hotkeys/border/projector (EDID guidance-only) | ⬜ |
| 0.2 | EDID | Elevated helper + EDID panel + Sync Check display leg | ⬜ |
| 0.3 | NovaStar Read | Control-link discovery, auto-resolution proposal, status + Plan diff | ⬜ |
| 0.4 | NovaStar Write | Backup-first apply/restore (supervised) | ⬜ |
| 0.5 | ATEM Console | PVW/PGM, transitions, DSK, backgrounds/media, graphics routing | ⬜ |
| 0.6 | Streaming | Generic RTMP(S) presets, credential-store keys, stats/cache warnings | ⬜ |
| 0.7 | Remote Support | Tailscale session, browser desktop, operator API (consent/audit) | ⬜ |
| 0.8 | OS Parity sweep | macOS/Linux backends complete; installer rehearsals ×3 OSes | ⬜ |
| 0.9 | Hardening | Diagnostics bundle, editor polish, regression sweep, rollback rehearsal | ⬜ |
| 1.0 | Release | D1–D22 acceptance on all OSes; fresh-machine rehearsal ×3 | ⬜ |

Per-slice invariants (ARCHITECTURE.md §17): full installer asset + SHA-256 per release ·
in-plugin updater from 0.1 · forward-only settings migration · prior versions stay
downloadable for rollback · scoped parity/supervised-hardware gates per slice.

**Current focus:** v0.1 Wall Builder — offline slices landed (installer, builder, dock, hotkeys,
catalogue, settings); remaining exit items are post-service rehearsals (see [V01-EXIT-GATE.md](V01-EXIT-GATE.md)).
