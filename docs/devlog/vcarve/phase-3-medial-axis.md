# Medial axis and floor coverage

Sharp cones follow the internal edges of a segment Voronoi diagram. Each disk on that graph is tangent to the design and defines a cutting depth through `ToolGeo`. The finite graph includes straight and parabolic edges. Exterior edges and those inside islands are filtered using the operation's even-odd region. Curved edges and changing clearances are subdivided. Branches covered by a neighboring cutter sweep or by the floor are pruned. A wall bounding volume hierarchy speeds up clearance checks in dense imported outlines. Diagram construction and the absolute floor inset run per connected region, with cancellation checked between regions. A signed-clearance bound skips the inset when a component cannot contain the floor radius. The explicit cancellation test returned in 19.8 ms in a debug run and 0.7 ms in the optimized run. A quadratic swept-disk test checks the entire linear move against the design walls, including the tool width at the stock surface. A 0.006 mm radial margin allows for post rounding.

A V-bit stays down within a connected graph component and backtracks along previously cut edges where needed. Between paths, short links are checked against the exact tool footprint at a depth no deeper than the next first pass. XY rapids still use the safe height, followed by a rapid to 0.5 mm above the surface before the plunge. Each depth pass follows the same XY trajectory with a depth cap. This limits the axial increment along each segment, including between its vertices. Rounded-tip, ball and arc tools retain the constant-depth strategy because their surface radius is nonlinear in Z. Those contours are checked for a safe constant radius before emission.

An absolute inset defines the flat floor. Flat-end-mill eligibility and links are checked against the original design using the end-mill radius plus the inset. Residual floor comes from the actual pocket rings' swept area. The V-bit traces the floor perimeter and clears the residual at a smaller stepover. A pointed tip leaves a small cusp between adjacent floor passes, so a supported flat end mill remains preferable for a level finish. Panels using only a pointed tool and a broad depth-limited floor still need closely spaced floor passes.

## Benchmark

90° Ø12 mm V-bit, Ø8 mm end mill, 10.5 mm requested depth, 5.25 mm floor. The decorative fixture includes narrow and wide regions, an island and two disconnected pointed ornaments. Run `cargo test --test vcarve_flat mixed_width_decoration -- --nocapture`.

| Strategy | Cutting runs | Cutting distance | Rapid distance | Plunges | Estimated time |
|---|---:|---:|---:|---:|---:|
| Original | 271 | 13,521.15 mm | 11,004.10 mm | 272 | 16.713 min |
| Depth-limited offsets | 271 | 21,427.87 mm | 11,987.49 mm | 398 | 23.886 min |
| Medial axis | 81 | 7,519.41 mm | 1,450.94 mm | 144 | 6.490 min |

Compared with the original, the fixture reduced cutting distance by 44%, rapid distance by 87%, plunges by 47%, and estimated time by 61%. The time is the generator's estimate. The improvement depends on cutter choice and floor area. The single-tool circle went from 4 min 37 s to 6 min 39 s with axial increments and closer floor spacing. The existing oval sign, which has no secondary clearing tool on its two V-carve operations, went from 33 min 5 s to 42 min 17 s for the complete job.

The integration tests check the shape against an independent point-to-wall distance calculation and simulate the replayed G-code, including actual secondary-tool selection. A separate narrow-floor fixture checks that the V-bit reaches a floor the end mill cannot enter. Another fixture guards against the original offset iteration ceiling canceling a valid clearing plan.

## Snapshot review

- `vcarve_circle` now traces the capped perimeter and the floor at controlled depth increments with the single pointed tool. The floor is finished more closely than in the old program, at the cost of more cutting time.
- `opt-vcarve-flat` keeps the same two tools and post behavior. Its updated moves show the variable-depth corners, validated rest machining, and the end mill's inset pocket paths.
- `oval-sign` and `sample-oval` change the two V-carve programs and the resulting time and distance summaries. The online and profile operation geometry is unchanged.

## Clearing controls

**Clearing pass** limits the flat end mill's stepdown independently of the V-bit, up to the tool library's maximum. Resetting the field restores the inherited limit, which is the smaller of the operation's pass setting and the end mill's limit.

**Wall stock** under **Advanced options** leaves that much material sideways from the flat floor's perimeter, including around islands. A positive allowance runs the flat end mill first at the usual floor depth. The V-bit then finishes the stock the end mill leaves. Zero preserves the original tool sequence. An allowance that leaves no room for the end mill falls back to the V-bit and explains the reason on the operation card.
