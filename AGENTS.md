# AGENTS.md

PutiaCNC fork (JelmerV/putiacnc, app id `io.github.jelmerv.putiacnc`): 2.5D CAM in Rust. Core crate (`src/`, lib
`putiacnc_core`, CLI `putia-gcode`) and the egui desktop app (`gui/`, binary `putiacnc`). The sprints, their specs and their
status: `docs/devlog/README.md`. Read `ARCHITECTURE.md` and `docs/testing.md` before changing generation code.

## Build and test

Needs Rust 1.89+ (`rust-version` in `Cargo.toml`). The core is pure Rust: no C or C++ compiler is needed.
On Linux the GUI also needs the window libraries CI installs:
`libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev`,
plus `libssl-dev` and `pkg-config` for OpenSSL, which `openssl-sys` builds because `gui/Cargo.toml` uses
`ureq` with the `native-tls` feature. `.github/ci/install-linux-deps.sh` is the source of truth for that list.
To *run* the GUI (screenshots under Xvfb) it also needs `libxkbcommon-x11-0`; without it the app panics at start
with "Library libxkbcommon-x11.so could not be loaded" (`scripts/shot.sh` then fails and prints that output).

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Narrower loops while working:

```bash
cargo test --test golden                      # G-code snapshots in tests/data and the matrix in tests/golden
cargo test -p putiacnc-core                   # core only, no GUI build
cargo run --bin putia-gcode -- tests/data/two_ops_toolchange.project.json -o /tmp/out.nc
```

CI (`.github/workflows/ci.yml`) runs every command with `--locked` (dependencies pinned to `Cargo.lock`).
Linux is a two-job matrix:

- `unit`: `cargo test --locked --workspace --lib --bins --no-fail-fast`, then
  `cargo clippy --locked --workspace --all-targets -- -D warnings` in the same job.
- `integration`: `cargo test --locked --workspace --test '*' --no-fail-fast`, then the doc tests
  `cargo test --locked --workspace --doc`.

Doc tests and Clippy also run in the workflow, and all of these checks must pass before a merge.

## Working rules

- **Never update golden files without stating why.** `UPDATE_SNAPSHOTS=1` (and any later `tests/golden/` regeneration)
  is only for intended output changes. Read `git diff tests/data` line by line and put the reason for every changed
  snapshot in the commit message. An unexplained golden change is a bug.
- **Core logic lives in `src/` with a test.** Anything that decides G-code, geometry, tool numbers or post behaviour
  goes in the core crate with a unit or integration test, not in `gui/`. The GUI only displays and edits.
- `verify`/`replay` stay independent of `toolpath` and of the posts: they read the final text. Do not share code
  between them (see `ARCHITECTURE.md`); `tests/independence.rs` fails on a path into either from `verify`, `replay`, `crosscheck`
  or `moves`.
- Fixtures in `tests/data/tx35/` (VCarve post and its output, CRLF) are reference inputs: never edit them.
- **No legacy readers.** Settings from before v0.8.0 are not converted: an old project opens but its machine is chosen again,
  an old `machines.json` is not read, and a machine's post is only `"builtin:<name>"` or `"local"` (see the devlog,
  `docs/devlog/post-processors-and-machines/phase-4c-machine-manager.md`, "After the sprint"). Do not add a reader that turns an
  old value into a current one; refuse it with a message that names it.
- **No parity with the old browser app, no backwards compatibility.** Matching the browser (JavaScript) app is not a goal anywhere in
  the code, and compatibility with older versions may be dropped. Comments saying "like the browser app" describe history, not a requirement.
- Phases of a sprint land in order, each only when the gate its spec gives passes.
- Each sprint has its own folder in `docs/devlog/`, and each phase of it writes its log there as a new file (the post-processor
  and machine work: `docs/devlog/post-processors-and-machines/`; conventions in `docs/devlog/README.md`).
- **Rust standards & verification policy.** Follow [`docs/engineering/rust-standards.md`](docs/engineering/rust-standards.md)
  (standard `rustfmt` on new/refactored files, narrow visibility, no new production `.unwrap()`/`.expect()` or blanket
  lint allows, `Document` as sole writer, no new `&mut App` allowlist growth, justified dependencies with `rhai` pinned)
  and [`docs/engineering/testing-and-performance.md`](docs/engineering/testing-and-performance.md) (exact-SHA integration
  gates, golden immutability, reproducible `--release` benchmarks, and PR evidence checklist).

## Testing like the end user

Test efficiently, but to the level a user would hit it. In this order:

1. **Unit / integration tests** for the logic (`cargo test`), including the case that failed.
2. **CLI flow**: run `putia-gcode` on a real project (`tests/data/*.project.json`, `examples/projects/`), read the
   G-code it writes, and for TX-35 work diff it against `tests/data/tx35/vcarve/*.nc`. Check the exit code and the
   `note:` lines, not just that a file appeared.
3. **UI**: build the app (`cargo build -p putiacnc-gui`) and look at the affected window with `scripts/shot.sh`
   (Xvfb + ImageMagick, no screen needed; see `docs/testing.md` for options and `PUTIACNC_*` variables). Open the
   screenshot and check it. `shot.sh` exits non-zero and writes no picture when the app dies or the window never
   draws, so a missing picture is a failure, never a pass. Use `scripts/shot-sweep.py` when a change touches many windows.

Report what was run and what was seen; say plainly if a step was skipped.
