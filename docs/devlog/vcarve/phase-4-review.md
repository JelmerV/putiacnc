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
