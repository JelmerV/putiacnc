# R2 — Typed domain model

Status: R2.0 done on 2026-12-10, together with R3.0 and extensible-architecture phase 0. R2.1a is in progress. The order and the
owners are in the [phase ledger §3](../rust-modernization/phase-ledger.md#3-architecture-roadmap-r2--r3--extensible-after-phase-0).

| Phase | Log | Status |
|---|---|---|
| R2.0 inventory and invariants | [phase-0-inventory.md](phase-0-inventory.md) (model, ids, types, R2.1a plan) · [persistence-inventory.md](persistence-inventory.md) (R2.4 / extensible 8) · [coordinating log](../extensible-architecture/phase-0-baseline.md) | done |
| R2.1a typed `OperationId`/`LayerId` | [kickoff](../rust-modernization/prompts/next-r2.1a-typed-ids.md) · [implementation log](phase-1a-typed-ids.md) | in progress |
| R2.2 geometry vocabulary | [rounding baseline](phase-1a-typed-ids.md) | characterization started; geometry migration follows R2.1b-core |
| R2.3 typed payloads | one assignment with extensible phase 7 ([plan](../extensible-architecture/phase-0-settings-registries.md#2-one-plan-for-r23-and-extensible-phase-7)) | open |
| R2.4 persistence | one assignment with extensible phase 8 (slices 8.0–8.7) | open |

- [Design specification](spec.md)
- [Kickoff prompt](prompts/kickoff.md)
- [Modernization program](../rust-modernization/spec.md)

Add phase logs, PRs and actual gate evidence here as phases land.
