# Kickoff: extensible-architecture phase 1a (= R3.1, first part) — edit vocabulary and atomic apply

Implement phase 1a only.

**Before you start.** Prerequisites: R2.1a and R2.1b-core must be merged; verify `OperationId`, `LayerId` and `ObjectId` exist in
`src/ids.rs`. Read:

- the extensible spec §4.1 and phase 1;
- the contract in `docs/devlog/rust-application-architecture/phase-0-inventory.md` §5.1–§5.5;
- decisions K2, K8 and K9 in `docs/devlog/extensible-architecture/phase-0-baseline.md` §5. K2 overrides §5.1's type aliases: use
  the newtypes.

**Do:**
- Turn `src/document.rs` into `src/document/mod.rs` (a move only), and add `src/document/edit.rs`.
- Define `Change`, with a variant for every persisted collection of `ProjectData`. The mapping to `history::parts` halves must be
  exhaustive, so a new field does not compile until it is placed.
  - Clamps and tools change as whole collections.
  - `RaiseShapeCounter` is never inverted.
  - `SetOpCounter` keeps today's semantics until M3 is decided.
- Define `Edit`, `EditError`, `EntityKey` and `Footprint`.
- Add `apply(&mut ProjectData, &Edit) -> Result<Inverse, EditError>`:
  - validate;
  - stage each change with its inverse;
  - run `ids::normalize` and `shapes::repair_refs` as **typed changes** appended to the edit;
  - validate the final state;
  - on error, roll back in reverse order.

  It is `pub(crate)` or test-visible, but not wired into `Document` or `History` in production yet.
- Ids are allocated only by inserts, through `ids::fresh`. Rejected reservations may leave gaps; document them and never reuse them.

**Do not:**
- change production `History`, `Document::edit` or any GUI file;
- add a public `&mut ProjectData` path (`tests/document_lint.rs` must stay green; update its path for the move only);
- add a dependency.

**Tests.** Add a new `tests/edit_engine.rs` or unit tests:
- H1: every change applied and then inverted gives back the identical `ProjectData`;
- duplicate, invalid and reserved ids; bad positions; dangling references;
- rollback of a compound edit that fails at its last change;
- no-op detection; deterministic order;
- repairs included in the inverse: delete a shape that carries a manual tab and an operation link, then invert, and the tab comes
  back.

All `tests/arch_history.rs` and `tests/history_memory.rs` tests must pass unchanged. Run the full gate on the exact final SHA.

**Write.** Add `docs/devlog/extensible-architecture/phase-1a-edit-engine.md` and update the extensible README phase table and the
ledger §3.1. Open one PR and stop. Phase 1b (journal, footprints, scoped-undo refusal) needs decision M1 first.
