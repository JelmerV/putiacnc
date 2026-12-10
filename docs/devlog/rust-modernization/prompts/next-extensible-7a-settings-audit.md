# Kickoff: extensible-architecture phase 7a (= R2.3 first slice) — operation settings audit as tests

Implement slice 7a only. It is safe while PR #98 is open: it touches no `src/toolpath/**` file.

**Before you start.** Read:

- `docs/devlog/extensible-architecture/phase-0-settings-registries.md` §1 (the 52-field matrix) and §2 (the merged plan; K4–K6 in
  `phase-0-baseline.md`);
- `src/opkind.rs`, `src/multiop.rs`, `src/changes.rs`, `tests/opkind_cards.rs`, `tests/arch_settings.rs`.

**Do:**
- Add `Setting::fields() -> &'static [&'static str]`, the serde wire keys of each row.
- Add `Setting::spec() -> FieldSpec { key, wire, label, help, kind: FieldKind, group }`. `range`, `default`, `shows`, `why_off`
  and `on_change` stay as functions; do not copy them.
- Classify every `OpParams` key as exactly one of:
  - owned by one Setting;
  - `project_owned`: `surf`, `tab_pts`, `piece`, `pause`, `preset`, `layers`;
  - `derived`: `d_man`.
- First add tests that pin today's disagreements between `opkind::Setting`, `multiop::Field::applies`, `changes::SETTINGS`
  (15 keys missing) and the strategy literals, such as the corner-slow range (finding F16). Then derive the `changes::SETTINGS`
  labels and the `multiop::Field::applies` rule from the table. Do this only where the result is identical; where it differs, keep
  the pinned test and list the difference for the maintainer.

**Do not:**
- add `ResolvedOp`;
- change any strategy;
- change the cache key;
- change any card's appearance.

**Tests.**
- A schema test: every `OpParams` serde key is covered exactly once (compare with
  `serde_json::to_value(OpParams::default())` plus the optional keys).
- `tests/data/op_card_rows.json` stays unchanged, and the goldens stay byte-identical.
- Run the full gate on the exact final SHA.

**Write.** Add `docs/devlog/extensible-architecture/phase-7a-settings-audit.md`. Open one PR and stop. Slice 7b (Draw pilot) waits
for #98.
