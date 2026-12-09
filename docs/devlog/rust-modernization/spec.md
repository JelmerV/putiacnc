# Rust modernization program — Design Specification

2026-12-07 · proposed · baseline `0cf87c4de446164f61d2f6f02dd9469cc87f752c` · see the [program specification](../rust-modernization/spec.md) for shared contracts, dependency gates and execution rules.

## 1. Objective

Make PutiaCNC a dependable, native, programmable 2.5D CAD/CAM system whose implementation is idiomatic Rust and whose subsystems can evolve independently. Quality means correctness, understandable ownership, predictable latency, deterministic generation, safe failure, and accessible interfaces—not fewer lines, more traits, or more crates. Do not turn the program into a big-bang rewrite. Feature parity with the historical browser app is not a goal.

## 2. Evidence and existing ownership

The inspected main tree contains 300 non-documentation Rust files (~4.8 MB). Representative implementation hotspots are `gui/src/panels/project.rs::project_panel` (~1,550 lines), `gui/src/canvas/mod.rs::canvas` (~1,080 lines), `src/toolpath/mod.rs::generate_cached_with` (~240 lines), `src/model.rs::OpParams`, `LoopData`, `src/toolpath/strategy/mod.rs::Prepared` (`Arc<dyn Any + Send + Sync>`), `src/toolpath/oppath.rs::GenError` and numeric `Item::Tool::which`, and duplicated stock-origin calculations in the GUI and emitter. The CI already runs warnings-as-errors Clippy, unit/integration/doc tests and native smoke tests; no workspace fmt gate was observed. Existing documentation and implementation may disagree; current code plus tests and maintainer decisions take precedence over old phase status prose.

| Existing specification | Ownership decision |
|---|---|
| `three-step-workflow` | Finish or explicitly rebaseline remaining applicable phases 5–11, including one settings catalogue and Parts/array/selection semantics. Do not recreate `Document`, action registry or expansion. |
| `extensible-architecture` | Remains implementation authority for phases 1–2 journal/writers, 3–6 tool/canvas/import/check registries and dependency generators, 7 typed payloads, 8 persistence, 9 verifier boundary, 10 extension proof. R2/R3 refine contracts and coordinate the work, not duplicate it. |
| `toolpath-architecture-followup` | Owns analytical V-carve tests (0–2), strategy descriptors and restricted context (3–4 shared with other sprints), curve geometry/import/native arc pilot (5–8). R4 adds missing orchestration and reuse contracts, not a second curve/kernel plan. |
| `toolpath-pipeline` | Owns remaining Bore phase 6; existing strategies, dressups, caches and IR are retained. |
| `app-architecture` | Already established background Jobs, Document and app state components; extend those rather than replace them. |
| `vcarve`, depth-aware V-carve feature | Separate machining behavior track. Preserve regression/safety tests; serialize changes to the same V-carve and shared planning files. |
| `post-processors-and-machines` | Owns post package/engine contracts and remaining phases. Do not replace the interpreter or weaken sandbox settings. |
| `rebrand-patiocnc` | Coordinate crate/path rename as its own atomic integration event; no simultaneous mass formatting or shared manifest changes. |

At R0 produce a phase ledger (actual status, SHA, owning PR, dependencies, next action). If an existing phase implements a requirement, link its evidence and mark the new requirement satisfied, not reimplemented. If a design conflict exists, record a decision in both specs or a shared ADR. Never silently start a replacement architecture. Old speculative phase status is not a gate pass.

## 3. Target logical architecture

```
GUI / CLI / future script or MCP adapters
              |
         application API (commands, queries, jobs, diagnostics)
              |
      document transactions + typed domain
          /        |          \
   geometry   CAM strategies   persistence (wire DTOs)
                  |
        prepare -> plan -> OpPath -> Program -> post -> text
                                                   |
                                   independent readback / verification
```

Keep the core and GUI crates initially. Extract a crate only to enforce a proven dependency or distribution boundary. The first proposed hard boundary is the independent reader/verification capability already assigned to extensible-architecture phase 9. Plan dependencies as an acyclic graph; narrow shared records may be neutral but no parser, transform, or machining algorithm is shared with the independent verifier. The application orchestrates verification; the verifier does not call application, CAM or post code. Keep compatibility APIs as thin, temporary adapters with explicit retirement criteria. Use internal modules first, not a workspace of tiny crates.

## 4. Invariants (all workstreams)

- **G1 — Machining semantics:** structural PRs preserve G-code bytes, notes, source mapping, machine-specific line endings, tool changes, feeds, safe lifts, pass depths, timing semantics and deterministic operation order. No golden regeneration to make a refactor pass. For intentional algorithm changes, isolate a feature PR with approved changed behavior, analytical tests and review of every golden diff. TX-35 references are immutable.
- **G2 — Document:** stable IDs (shared shape/Part/instance space, reserved synthetic ranges), atomic edit/undo scopes, selection, operation membership, locked/hidden vs skipped semantics, one expansion, provenance, winding/starts/tabs, dirty state and export snapshot correctness remain intact. No bypass of Document transactions.
- **G3 — Safety:** preserve independent `verify`/`replay`/`crosscheck`, tool number/rack checks and post sandboxing; fail closed on invalid geometry, unsupported settings, incomplete paths or cancellation. Never present incomplete output as exportable. Independent readback is not a proof of physical collision freedom; do not claim it is.
- **G4 — Format:** preserve supported current project/setup/post files, units and wire encodings (including scalar/array operation IDs). Do not restore obsolete readers against AGENTS.md. Explicitly version any proposed format break and obtain maintainer decision before implementation. Compare semantic round trips as well as bytes where the existing contract requires them. Preserve unknown-field behavior and established air-cut migration.
- **G5 — Performance:** maintain existing cache correctness, parallel preparation, bounded memory, stale marking, compact moves and GUI responsiveness; do not add abstraction or copies in hot paths without evidence. Baseline before setting hard budgets.
- **G6 — UX:** no unintended layout, focus, shortcuts, snapping, modifier behavior, translation, DPI, theme or undo changes. Verify representative screenshots and input sequences. Accessibility and feature improvements belong in named changes.
- **G7 — Engineering:** no new blanket lint suppressions, unbounded allocations/jobs, duplicate registries, unreviewed dependencies or public APIs without a reason. Keep unsafe limited and documented; never add unsafe to optimize without measured need and reviewed invariants.

## 5. Sequencing and parallel lanes

| Sprint | Required predecessors | Parallel work allowed | Merge gate |
|---|---|---|---|
| R0 foundation | Current baseline and phase ledger | metrics/docs/fixture inventory; formatting only when branches quiescent | policy + runnable checks + baseline evidence |
| R1 structural | R0 contracts; formatting boundary if chosen | project cards, canvas render, independent core modules in separate worktrees | behavior identical, screenshot/interaction evidence |
| R2 domain | three-step settings/ID/Parts prerequisites as applicable; R0 | inventory and local wrappers, DTO fixtures; no concurrent edits to model | typed pilot + phased migrations with exact wire contract |
| R3 application | three-step applicable gates; R2 stable interfaces per phase | tests/registry pilots on disjoint paths; journal migration serial | transaction/API/history and extension tests |
| R4 CAM | R0; metadata/context ownership from existing plans; R2 resolved settings per migrated strategy | analytical tests and benchmark fixtures; distinct strategy leaf modules after contract freeze | deterministic generation, safety tests, cached equivalence |
| R5 reliability | R0 baseline; per-subsystem stable interfaces | property/fuzz tests, profiling, independent optimizations | measured improvement + regression budgets |
| R6 automation | stable R2/R3 API and R4 diagnostics/export | consumer prototypes against frozen API, docs/tests | end-to-end equivalence and external contract tests |

R1 need not completely finish before a disjoint R2 pilot; R4 analytical tests may start during R0/R1. R3 journal phases may precede the full R2 migration when existing IDs/contracts are sufficient. Curve work and Bore remain existing feature tracks, not prerequisites for every modernization task. If active V-carve work owns `strategy/vcarve*`, `plan.rs`, `geom.rs` or cache keys, leave those paths alone until its integration checkpoint. Never run two migrations over `model.rs`, `document.rs`, `history.rs`, `opkind.rs`, `toolpath/mod.rs`, or the same GUI root simultaneously. One lead owns shared signatures, branch rebases, integration and decisions.

## 6. Implementation workflow and evidence

1. Start from verified latest main or explicitly assigned integration SHA. Read AGENTS.md, ARCHITECTURE.md, docs/testing.md and the relevant existing specs. Record status and known failing baseline tests, then assign phase/paths. No destructive changes to branches or force pushes. No direct main pushes.
2. Use separate worktrees/branches for disjoint work; separate build directories if concurrent builds would lock each other. Reuse dependency caches where safe. Agree on shared interfaces before leaf migrations. Small reviewable commits; only merge phases in dependency order. A coordinator may complete several phases in one session, provided their gates are actually satisfied.
3. Run focused `cargo test --locked ... <filter>` and package-level `cargo check`/Clippy while iterating. Start expensive tests once per integration candidate; while running, work on independent tasks, review diffs, inspect screenshots, prepare the next isolated worktree. Do not mutate the tested SHA and then claim its green result covers newer code. Avoid repeatedly triggering superseded CI runs. Do not wait idly if genuinely independent work exists.
4. Full integration gate on exact candidate: `cargo fmt --all -- --check` (after R0 enforcement); `cargo clippy --locked --workspace --all-targets -- -D warnings`; `cargo test --locked --workspace --lib --bins --no-fail-fast`; `cargo test --locked --workspace --test '*' --no-fail-fast`; `cargo test --locked --workspace --doc`; native CI smoke on applicable platforms; macOS manual run when appropriate (current policy is nonblocking, do not claim coverage if unavailable). Read `.github/ci/README.md` for diagnostics, screenshots and extended fuzz. Inspect real CLI output for representative projects and GUI captures for GUI changes. Check goldens and immutable fixtures using git diff against integration base. Do not make full tests optional just because they take time.
5. A phase is landed only after required gates pass, reviews are addressed and merge is confirmed. Pending/unavailable checks are `blocked` or `pending`, not successful. Write one `phase-<n>-<name>.md` per actual landed phase per repo conventions: SHA/PR, changed contracts/files, decisions, commands, results, times, skipped checks, regression evidence and next dependencies. Update sprint README and devlog index. Preserve actual prior history.

## 7. Program-level completion

- All R0–R6 phase requirements have evidence or a documented maintainer-approved deferral. No old/new parallel APIs remain without an identified consumer and retirement plan.
- GUI and CLI share domain actions; core remains headless. New operation, drawing tool and importer pilots require only appropriate modules and explicit registration, not unrelated switches or duplicate state.
- Strong typed model and validated CAM inputs have tests; reference files open and produce equivalent output under refactors. Independent verifier dependency is enforced at the crate or reviewed compile-boundary level.
- Benchmark baseline and repeatable regression reports exist. Quality gates run on supported platforms; all intentional behavior changes are separate, auditable and verified.
- ARCHITECTURE.md describes what actually shipped; engineering rules are reflected in AGENTS.md and CI. A clean checkout builds and tests with locked dependencies and documented native requirements.

## 8. Sources and limitations

Baseline tree and files: [main revision](https://github.com/JelmerV/putiacnc/tree/0cf87c4de446164f61d2f6f02dd9469cc87f752c); [ARCHITECTURE.md](https://github.com/JelmerV/putiacnc/blob/main/ARCHITECTURE.md); [AGENTS.md](https://github.com/JelmerV/putiacnc/blob/main/AGENTS.md); [devlog index](https://github.com/JelmerV/putiacnc/blob/main/docs/devlog/README.md); [extensible architecture](https://github.com/JelmerV/putiacnc/blob/main/docs/devlog/extensible-architecture/spec.md); [toolpath follow-up](https://github.com/JelmerV/putiacnc/blob/main/docs/devlog/toolpath-architecture-followup/spec.md); [three-step](https://github.com/JelmerV/putiacnc/blob/main/docs/devlog/three-step-workflow/spec.md); [CI guide](https://github.com/JelmerV/putiacnc/blob/main/.github/ci/README.md). Static source review only; benchmark values and exact phase status not validated by execution. Proposed contracts may be refined at R0 with evidence. No external API or new dependency is mandated.
