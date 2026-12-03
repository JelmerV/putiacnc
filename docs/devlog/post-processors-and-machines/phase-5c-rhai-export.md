# Phase 5c: machine packages and export

[Index](README.md) · previous [Phase 5b](phase-5b-rhai-handlers.md)

A machine archive includes the script and uses the same package compiler as generation and import preview.
The standalone package checker reads the two package files before rendering its sample. Test post and the
project export use the machine snapshot. An integration test removes the original machine folder and checks
for identical CLI output and notes from the packaged project, including after an archive round trip.

Real exports exercise a late script error, an incorrect move and a missing ATC tool offset. All stop before
the CLI writes a file or emits G-code on stdout. An existing destination survives a failed render. The
read-back path requires no changes for scripts.

A CLI run of the TX-35 two-tool fixture with a scripted tool handler emitted 306 lines, including
M06T11 and M06T10 with their G43 offsets. The script's note appeared on stderr and the NC file matched
the template golden byte for byte. All eight legacy NC snapshots also matched without the golden
test's rounding tolerance.

The GUI code has two explicit string conversions in existing Post tab messages. Rhai's string dependency
adds a concatenation overload, so the existing expressions need an explicit `&str`. The Test post window
continues to show the manifest alongside the rendered sample. Script authoring is in the
[post guide](../../posts/authoring.md).

The GUI smoke test showed the 31-line TX-35 sample. With a script that raised an error, Test post
showed the script file, line and handler in the error banner and left the program pane empty.

The gates are `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`.
The scripting-specific CLI tests are available with `cargo test --test cli scripted`.
