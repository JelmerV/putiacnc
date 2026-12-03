# Review fixes

## Flatpak dependencies

The new Voronoi dependency and four transitive crates were missing from the
Flatpak offline sources. Regenerated `packaging/cargo-sources.json` with the
pinned generator documented in `docs/flatpak.md`. All 465 registry packages in
`Cargo.lock` now have a matching archive and checksum in the source list.
Materializing those archives and resolving the workspace with Cargo's locked,
offline directory source also passed. A complete Flatpak bundle still needs
the Flatpak SDK used by CI.
