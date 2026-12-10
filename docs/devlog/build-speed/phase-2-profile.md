# Phase 2: the build profile in `Cargo.toml`

[Index](README.md) · previous: [Phase 1](phase-1-one-test-binary.md) · next: [Phase 3](phase-3-linker.md)

CI set line-table debug info for everything and opt-level 1 for the Linux jobs as `CARGO_PROFILE_*` environment variables, so an
agent's build differed from CI's and could not reuse a CI-shaped `target/`. `[profile.dev]` in `Cargo.toml` now has `opt-level =
1` and `debug = "line-tables-only"`, and `[profile.dev.package."*"]` has `debug = false`; the variables are gone from `ci.yml`
(only `CARGO_INCREMENTAL=0` stays, and the Windows smoke job's opt-level 0, phase 4). Debug assertions and overflow checks stay
on (the dev profile's defaults). No G-code changed.

## Measurements

From a cold `target/` on the phase 0 machine (with the merged test binary of phase 1): `cargo test --workspace --no-run`, then
`cargo nextest run --workspace`, then a rebuild after an edit (one function appended to the file).

| profile | cold build | all tests (nextest) | edit `src/lib.rs` | edit `tests/wcs.rs` | edit `gui/src/main.rs` | `target/` |
|---|---:|---:|---:|---:|---:|---:|
| **A: workspace opt 1, dependencies no debug info (chosen)** | **207 s** | **125 s** | **12.3 s** | 1.1 s | 2.9 s | 4.3 GB |
| B: dependencies opt 2, workspace opt 0 | 210 s | 383 s | 6.9 s | 1.2 s | 2.9 s | 3.9 GB |
| C: dependencies opt 2, workspace opt 1 | 282 s | 139 s | 19.8 s | 1.1 s | 3.6 s | 4.4 GB |

B rebuilds the core fastest but runs the tests three times slower: the heavy tests (golden matrix, cache, random projects, the
card audit) spend their time in the core's own geometry and toolpath code, which B leaves unoptimised. The slowest tests under B:
the card audit 260 s, `cache::cached_matches_uncached_and_stale_matches_keys_over_random_edits` 96 s, `golden::matrix::golden_examples`
85 s. C gains nothing on the tests over A and costs 75 s more cold and 7 s more per core rebuild.

## Decisions / deviations from the spec

- A is used locally and on Linux CI alike. The Windows smoke job runs a handful of short tests, and at opt-level 1 its build
  took 245 s instead of 88–92 s at opt-level 0, so it overrides `CARGO_PROFILE_DEV_OPT_LEVEL=0` (phase 4).
- `cargo --config profile…` does not reach `cargo nextest`: the first attempt at this comparison ran the tests with the default
  profile. The profiles were then written into `Cargo.toml` for each run.
