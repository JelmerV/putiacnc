# Kickoff: R2.1a — typed `OperationId` and `LayerId`

Implement R2.1a. That means only this slice.

**Before you start.** Verify that `main` still contains the phase 0 work: `tests/arch_*.rs`, `tests/history_memory.rs` and
`docs/devlog/extensible-architecture/phase-0-baseline.md`. Read:

- `AGENTS.md`, `docs/engineering/*.md`;
- the plan in `docs/devlog/rust-domain-model/phase-0-inventory.md` §7–§8 (types, allocator, file list, tests, exclusions);
- decisions K1 and K3 in `phase-0-baseline.md` §5.

Check whether PR #98 has merged. It also edits `src/model.rs` (`Machine::hold`/`Limits`, around line 504). If it has merged, start
from it. If not, start from `main` and expect to rebase that hunk.

**Do:**
- Add `OperationId(i64)` and `LayerId(i64)`. Both use `#[serde(transparent)]` and derive `Copy, Eq, Ord, Hash`. Give them no
  `From<i64>`, no `Deref` and no `PartialEq<i64>`. Provide `from_wire`/`get`. `LayerId::FIRST` is 0 and is a real layer.
- Wire 0 = "no operation" is mapped only in the serde adapters: `LoopData.op` scalar or array, `act` as `Option<OperationId>`,
  still written as `0`.
- Add one allocator, `ProjectData::new_operation_id()`, with today's formula `max(oid, max id) + 1`. It replaces the 4 copies.
- Type the model fields and the core functions listed in §8.3. The GUI changes are mechanical type plumbing only.
- **Before** changing any type, add a test that pins the `history::part_fingerprints` and `toolpath::op_key` values of one
  fixture. It must still pass afterwards.

**Do not:**
- normalize or refuse operation ids on load (M5);
- change `oid` undo behaviour (M3);
- repair `p.layers` (M3);
- touch `ObjectId`, `ToolRole`, the enums, `src/toolpath/**`, `stale.rs` or `cache.rs` internals beyond what the compiler forces
  (the R4 owner reviews any such hunk);
- change any golden or fixture.

**Tests.**
- Every `tests/arch_*.rs` test passes unchanged. The `characterization:` tests for F4, F5 and F7 still pass, because behaviour has
  not changed.
- Add wire tests: `op` 0, n, `[a,b]`, `[2,0,1,2]`, the `ops` alias, `act` 0, and `active_layer` omitted when it is `FIRST`. Saved
  bytes must be identical.
- Run the full gate on the exact final SHA:
  - `cargo clippy --locked --workspace --all-targets -- -D warnings`
  - `cargo test --locked --workspace --lib --bins`
  - `cargo test --locked --workspace --test '*'`
  - `cargo test --locked --workspace --doc`
- CLI: `putia-gcode` on every `tests/data/*.project.json` and `examples/projects/*`, byte-identical to the base.

**Write.** Add `docs/devlog/rust-domain-model/phase-1a-typed-ids.md` and update the R2 README and the ledger §3.1. Open one PR and
stop.
