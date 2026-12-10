# Phase 7: Windows-only failures

[Index](README.md) · previous: [Phase 6](phase-6-agent-loop.md) · next: [Phase 8](phase-8-hardening.md)

Three small fixes, each its own commit, that made `cargo test` and `cargo clippy -- -D warnings` fail on Windows only. All three
were checked from Linux with `cargo clippy --target x86_64-pc-windows-msvc --workspace --all-targets -- -D warnings` (with the
target's standard library added by `rustup target add`), which passes now; with the old `gui/src/wmstate.rs` it fails with
"variable does not need to be mutable" at line 45.

- `gui/src/app/mod.rs`, `a_plug_on_a_separate_piece_gives_two_files_and_old_projects_give_one`: compared
  `p.display().to_string()` with `"/x/job-plug.nc"`, but on Windows the joined path is `/x\job-plug.nc`. It now compares
  `Path`s, whose equality is by component, so both separators match.
- `gui/src/wmstate.rs`, `apply`: `let mut s = s.borrow_mut();` is only written to under `cfg(target_os = "linux")` (the X11
  connection). The Linux block now takes its own mutable borrow and the value is read with `s.borrow()` afterwards. No `allow`.
- `src/persist.rs`, `replace_file`: the Windows branch ended in `return Err(…);`, which Clippy's `needless_return` rejects when
  the Unix branch is compiled out. It now ends in its value, like the Unix branch. Found by the cross-target Clippy run; not in
  the spec's list.
