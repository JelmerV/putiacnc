# Phase 3: linker

[Index](README.md) · previous: [Phase 2](phase-2-profile.md) · next: [Phase 4](phase-4-ci-jobs.md)

Nothing changed in the end. Linux x86_64 already links with rust-lld: `readelf -p .comment` on a test executable shows
`Linker: LLD 22.1.6`, so mold was not tried; after phase 1 the workspace links five test executables and two binaries instead of
66, and linking no longer shows in the `--timings` report. On Windows, rust-lld (`.cargo/config.toml`, `[target.x86_64-pc-windows-msvc]
linker = "rust-lld.exe"`) built and passed the smoke job, but gained nothing measurable, so it was taken out again.

## Measurements

The Windows smoke job with a warm cache, one run each, the two `cargo` commands of its build step (`Finished` lines):

| linker | `cargo build` of both binaries | `cargo test --no-run` of the smoke targets | total |
|---|---:|---:|---:|
| rust-lld (run 48385956918) | 56 s | 33 s | 89 s |
| link.exe (run 48388388959) | 62 s | 30 s | 92 s |

The difference is within the run-to-run spread of these runners. `release.yml` was never changed (it was to keep `link.exe`
through `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER` while rust-lld was the default).
