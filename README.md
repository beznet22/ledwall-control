# LED Wall Control

Cross-platform (Windows / Linux / macOS) OBS Studio 33 plugin in Rust
(with a thin C++ Qt shim): LED wall zones and profile building from the
NovaStar processor's stored cabinet layout, CRU-equivalent EDID
configuration via a small elevated helper, NovaStar screen
status/plan/apply/restore, and a full ATEM console (switching, DSK
lower-thirds, graphics, generic RTMP(S) streaming management) — 60p
locked end-to-end.

Status: **planning complete, implementation not started (M0 spikes next).**
Delivery is deployable slices 0.1 → 1.0 — see [ROADMAP.md](docs/ROADMAP.md); evidence log in
[PROGRESS.md](docs/PROGRESS.md). Borrowed-laptop hygiene: [DEV-CLEANUP.md](docs/DEV-CLEANUP.md).
See [ARCHITECTURE.md](docs/ARCHITECTURE.md) for the low-level specification, and
[the plan](docs/led-wall-control-obs-plugin-plan.md) — feature
inventory, user journeys, architecture, Rust port workstreams
(ATEM tem-connection core port, clean-room NovaStar reimplementation
with golden-byte parity), testing/oracle strategy, distribution and
phased roadmap (Phase 0 spikes first).
