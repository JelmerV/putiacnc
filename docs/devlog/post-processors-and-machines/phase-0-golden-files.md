# Phase 0: golden files (commit f7f8d53)

[Index](README.md) · next: [Phase 1](phase-1-ir.md)

Freezes today's G-code (v0.7.6) so that phases 1–2, refactors that must change no output, can prove it.

- **Matrix** (`tests/golden.rs`, module `matrix`; files in `tests/golden/`, described in `tests/golden/README.md`): 6 projects
  (`examples/projects/oval-sign` and the 5 built-in samples: name plate, box, relief, shaped relief, oval) × 5 dialects
  (GRBL, grblHAL, FluidNC, Mach3 / LinuxCNC, Marlin) × mm / inch × arcs off / on. Each case is written the way
  `putia-gcode -o` and File → Export write it: `pieces::generate_parts` with the summary header from `summary::add_header`, and
  also `split::generate_files` per tool where that makes more than one file. Every `.nc` has a `.notes.txt` with
  `Output.notes`. 280 + 280 files, 27.2 MB.
- **Byte-exact** comparison; a mismatch prints the file, the first differing line with context, expected and actual. A stale
  or missing file fails. `UPDATE_GOLDEN=1 cargo test --test golden` rewrites them.
- **Fixed machine**, so nothing depends on the local setup: the app's default machine, 300 × 200 × 60 mm, rapid 2000 mm/min,
  safe Z 5 mm, spin-up 2 s, no line numbers, G54 (the project's own `job.wcs`), no machine limits. Sample tool ids pinned.
- **Deterministic** over two runs, one and many test and rayon threads, another locale, and a regenerate.
- The 8 older GRBL snapshots in `tests/data/*.snapshot.nc` (`UPDATE_SNAPSHOTS=1`, with a coordinate tolerance as fallback)
  stay as they were.
