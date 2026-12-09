# R1 — Structural modernization

Status: **phases R1.0–R1.5 implemented** on branch `modernization/r1-structural` (stacked on `modernization/r0-foundation`).

- [Design specification](spec.md)
- [Kickoff prompt](prompts/kickoff.md)
- [Modernization program](../rust-modernization/spec.md)
- [Program phase ledger](../rust-modernization/phase-ledger.md)

## Phase records

| Phase | Status | Commit / Evidence |
|---|---|---|
| R1.0 Contract freeze & characterization | Done | `df42a84` — [phase-0-to-4-structural.md](phase-0-to-4-structural.md) |
| R1.1 Project panel split (Lane A) | Done | `a329dea` — `gui/src/panels/project/{mod,placement,imports,operations,cards/*}.rs` |
| R1.2 Canvas frame-phase split (Lane B) | Done | `075d439` — `gui/src/canvas/{mod,interact,render}.rs` |
| R1.3 Core module boundaries (Lane C) | Done | `b2b984e` — `src/shapes/*`, `src/machines/*` |
| R1.4 Shared helper audit | Done | `b728bac` — `Stock::work_zero_xy` / `Stock::top_z` across GUI + core (verifier independent) |
| R1.5 Docs & full integration gate | Done | Updated [`ARCHITECTURE.md`](../../../ARCHITECTURE.md), [`docs/testing.md`](../../testing.md), and phase ledger; full workspace gate run on branch tip |
