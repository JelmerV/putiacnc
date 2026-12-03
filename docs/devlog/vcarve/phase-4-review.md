# Review fixes

## Flatpak dependencies

The new Voronoi dependency and four transitive crates were missing from the
Flatpak offline sources. Regenerated `packaging/cargo-sources.json` with the
pinned generator documented in `docs/flatpak.md`. All 465 registry packages in
`Cargo.lock` now have a matching archive and checksum in the source list.
Materializing those archives and resolving the workspace with Cargo's locked,
offline directory source also passed. A complete Flatpak bundle still needs
the Flatpak SDK used by CI.

## Split-export setup

Split files take their starting-tool instruction and per-tool label from the
first generated tool selection. This includes V-carves that clear first and
the fallback when wall stock leaves no room for the end mill. File suffixes
still use the configured primary tool so the export preview and saved names
agree before and after generation. The split and V-carve integration tests
pass, including both split modes and both clearing outcomes. All 59 golden
tests pass without changing snapshots.

## Floor clearing limit

The floor planner now rejects a job that still needs another ring after its
4,000-ring budget. It names the operation and suggests a flat clearing tool
or a wider-angle V-bit instead of exporting a partly cleared floor. Empty
offset attempts do not consume the ring budget, so a completed floor can still
finish its final tolerance check. The error is translated into Italian.

The regression uses a 200 mm square, a 10° sharp V-bit and a 2 mm floor. It
checks that generation fails, then adds a flat end mill and checks the formerly
uncut interior patches in a simulation of replayed G-code. The focused floor
and localization tests pass. The CLI also refuses the original case without
writing an output file and exports successfully with the clearing tool.

## Final validation

The locked workspace unit/binary and integration suites pass: 1,175 tests,
with 14 explicitly ignored tests. Workspace doc tests and Clippy over all
targets with warnings denied also pass. The GUI builds and its Xvfb screenshots
show the floor-limit error in the status bar and the split-export window with
the expected stable filenames. No golden snapshots changed.
