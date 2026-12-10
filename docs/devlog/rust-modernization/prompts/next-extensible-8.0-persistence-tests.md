# Kickoff: extensible-architecture slice 8.0 (= R2.4 first slice) — compatibility inventory and fixtures

Implement slice 8.0 only. It changes no production code and is safe in parallel with PR #98 and R2.1a.

**Before you start.** Read:

- `docs/devlog/rust-domain-model/persistence-inventory.md`: §1 rule inventory, §2 matrix, §5b gaps G1–G13, §6 slice 8.0 and the
  proposed `docs/legacy.md` rows;
- decisions K10 and K11 in `docs/devlog/extensible-architecture/phase-0-baseline.md`;
- `tests/arch_persistence.rs`, so you do not duplicate it.

**Do:**
- Write `docs/legacy.md` from rows L-01 to L-22, with these columns: id, family, shape, source, rationale, behaviour, test,
  decision. Do not list normal optional fields as legacy (K11).
- Write the missing tests G1–G13 in a new `tests/persistence_policy.rs`, with new fixtures under `tests/fixtures/` (never in
  `tests/data/tx35`). Each fixture gets a README row.
- **G1 in particular:** take one project with `job.air = true` and run it through `putia-gcode` before and after the load
  conversion. Does the initial safe-Z lift differ? Record the result. It decides slice 8.4 (finding F11).
- Assert current behaviour. Mark a surprise with `// characterization:` and add it to the decision list (M9–M14).

**Do not:**
- move or change any loader code, serde attribute or message;
- add a `legacy` feature;
- write a migration reader.

**Tests.**
- The new file passes on unchanged `main`.
- Clippy is clean.
- Run the full gate on the exact final SHA.

**Write.** Add `docs/devlog/extensible-architecture/phase-8-0-legacy-inventory.md`. Open one PR and stop.
