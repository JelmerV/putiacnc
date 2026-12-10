# Phase 4b: computational input hardening

[Index](README.md) · previous: [Phase 4](phase-4-restricted-context.md) · next: phase 5 (open)

The follow-up to phase 4 (PR #87). `OpInput` no longer holds any broad model reference. Shapes reach a strategy as `Contour`, the
relief model as `HeightMap`, tools as owned copies held to the machine's limits without their library notes, and the advice tools as
`ToolChoice`. `OpInput` derives `Serialize`, and the key is a hash of that serialization, so the key comes straight from these types.
Holding tools to the machine's limits moved into the resolver, so the generator no longer clones the project to do it. `cut_part`
left `stale.rs`, and the cache no longer depends on the stale-preview module. Locale stays in the key, for the reason given below.
Gate: as phase 4 (cached = uncached, goldens unchanged, byte-identical CLI output, no new GUI or post dependency, timing within noise),
plus a cached-versus-uncached regression for every resolved input.

## What changed

| Before | After |
|---|---|
| `shapes: Vec<&LoopData>` (id, name, layer, group, eye, lock, ops… all readable) | `shapes: Vec<Contour>`: borrowed, with only `pts`, `path`, `closed`, `is_point`, `is_circle`, `bbox`, `start_point`. It serializes as `(c, pts, circle?, point?, start)`, exactly what those accessors read. `stale::cut_part` (which also hashed `rc` and `el`, never read) is gone |
| `relief: Option<&Relief>` | `Option<HeightMap>`: `size`, `x`, `y`, `height`, `field`, `tones`; serializes everything but `name` |
| `tools: OpTools<'a>` borrowing the library (held by a project clone in the generator, or again inside the key) | `OpTools` of owned `Tool`s, made by `input::cut_tool`: held to `Limits`, `notes`, `color` and `sys` cleared (none of them reaches the program, the posts or the setup sheet) |
| `alternatives: Vec<&Tool>` | `Vec<ToolChoice { name, dia }>` |
| `params` with `preset` and `tab_pts` cleared | also `layers` cleared: `expand::cutting` has already turned layer membership into the operation's shapes |
| `key_of` hand-picked fields, holding tools itself | `key_of` = hash of `(language, OpInput)` serialized; `#[derive(Serialize)]` on `OpInput` |
| `resolve_job` cloned the expanded project whenever the machine had a limit, holding every tool and wording the notes | `resolve_job` keeps the expansion borrowed; `input::held_tool_notes` words the notes (same text, same order); `input::resolve` holds each operation's tools |
| `machines::normalize` repeated in `generate_cached`, the pipeline and `stale_ops` | `input::machine_of` |

The architecture check now also refuses `LoopData`, `model::Relief` and `crate::stale` in strategies, dressups and planning helpers.

## Locale is still in the key

The scope asked to drop the language from the key once typed diagnostics exist. They do not exist yet. Strategies write about 130
notes as translated `String`s at prepare and plan time (`tr_f`), and the cache stores those strings in `Prepared.notes` and
`Planned.notes`. Some arguments are translated themselves, for example the tool kind label (`tr_dyn(shape.label())`). With the
language out of the key, switching language would serve cached notes in the old language. So the language stays, and the `key_of`
doc says when it can leave: once phase 3's typed notes (spec R5) keep a message id and arguments in the cache and translate them when
the `Output` is assembled. That is a separate piece of work: it touches every note site, the CLI text and the golden `.notes.txt`
files.

## Tests added

- `tests/cache.rs::cached_matches_uncached_when_each_resolved_input_changes`: the cache is warmed on a project with a V-carve (flat
  clearing tool), a pocket whose tool is too wide (so the advice runs) and an outside profile with manual tabs and a start point. Then,
  for each of 23 edits, generation with that warm cache is compared byte for byte with generation without a cache: G-code, notes, moves,
  tab marks, times, or the same error. The edits cover V-bit angle, a shared tool's diameter, tool notes and unit system, flat depth,
  clearing pass and stock, wall stock, both custom feed sets, shape moved, start point, tab moved, manual tabs with none placed, evenly
  spaced tabs, shape renamed, locked and moved to another layer, shape ids renumbered with their tabs, safe height, air, stock
  thickness, machine feed and spindle limits, machine rapid and size, a library flat end mill added (and named by the advice) and
  one renamed.
- `tests/cache.rs::cached_matches_uncached_when_the_relief_model_changes`: model scale, placement, height and name, depth typed in,
  stock thickness.
- `cache::tests::values_no_strategy_reads_keep_the_key`, extended: a shape's id, layer, group and eye; a used tool's notes and unit
  system. `the_relief_model_is_keyed_only_for_relief_operations`, extended: the model's name.
- Checked by marking `OpInput::env` `#[serde(skip)]`: the cached-versus-uncached test fails at "safe height" (G-code lines differ).

## The gate and what was run

- `cargo test --locked --workspace --no-fail-fast`: 1412 passed, 0 failed, 15 ignored.
- `cargo clippy --locked --workspace --all-targets -- -D warnings`: clean.
- `git diff --stat -- tests/data tests/golden`: empty.
- Release `putia-gcode` on the 17 projects in `tests/data/` and `examples/projects/`: G-code, notes and exit codes byte-identical to
  `0cf87c4`. That includes the machines with limits, whose "held to the machine's limits" notes now come from `held_tool_notes`.
- `gen_time` medians, same run: relief 0.107 s (base 0.108 s), `BUSY=60` 2.682 s (base 2.682 s).
- UI not screenshotted: no window changed (`toolpath::relief_depth` keeps its signature).

## Traps for the next phase

- `Contour`'s `Serialize` must list exactly what its accessors read. Adding an accessor without serializing its field brings back a
  hidden dependency, so keep the two side by side.
- `cut_tool` clears `notes`, `color` and `sys`. If a post or the setup sheet ever reads one of them from the program's tools, it has
  to come back into the computational tool (and so into the key).
