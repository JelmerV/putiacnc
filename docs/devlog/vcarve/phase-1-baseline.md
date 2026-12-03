# Baseline

The fixture in `tests/vcarve_flat.rs` combines a wide panel, a narrow arm, an island and two disconnected pointed ornaments. It requests 10.5 mm with a 90° Ø12 mm V-bit, an Ø8 mm end mill and a 5.25 mm floor. The seven focused tests passed on the original strategy.

| Strategy | Cutting runs | Cutting distance | Rapid distance | Vertical plunges | Estimated time |
|---|---:|---:|---:|---:|---:|
| Original | 271 | 13,521.15 mm | 11,004.10 mm | 272 | 16.713 min |

A cutting run begins after a rapid, tool-slot change or pass-number change. A vertical plunge is a downward feed at fixed XY. Distances are three-dimensional. Time comes from the generator's motion model.

The V-bit traced every inward offset, then added more offsets where features disappeared. Each outline got its own retract and plunge. The V-bit also entered at the contour's final depth in one move, bypassing its configured pass depth.

The fixture selected the end mill in G-code and stamped the corresponding tool slot in simulation. The cancellation predicate was still invalid: a single absolute erosion and pocket planning established eligibility, but the result was subsequently thrown away based on cumulative offsets, thinning and a loop limit. That predicate also skipped V-bit floor rest machining. The fixture did not trigger that branch. Tool-event emission and simulation already route the secondary slot correctly.
