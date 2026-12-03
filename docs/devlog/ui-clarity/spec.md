# PutiaCNC interface clarity and form layout

Make the job’s settings, current state, and next action easy to scan. Use the V-carve operation card as the first implementation, then apply the same layout and copy rules to the other operation cards, project sidebars, and settings and export dialogs.

## Problems to solve

The V-carve card at 1354 × 820 shows `10.5 mm` in the header and `10` in the Depth control for the same stored value. The numeric widget can shrink its type and reduce its displayed precision when a row runs out of space. The first Clearing pass layout also clipped its label because the shared label cell painted beyond its allocated width. Giving that one row a wider label fixed the clipping locally. The form still needs a single rule for allocating space to labels, fields, units, and reset buttons.

The same card stacks four generator messages, then repeats tool names, dimensions, feeds, and pass settings in two long footer lines. Several distinct facts matter in this case: the requested depth is 10.5 mm, the generated floor is 5.25 mm deep, and the flat end mill leaves 0.6 mm sideways for the V-bit. The Ø12 mm bit’s separate 6 mm limit is useful diagnostic context. Printing every fact as a paragraph pushes Advanced options down the card.

Relevant code is in `gui/src/widgets.rs` (`label_cell`, `num_with`, `fit_text`), `gui/src/panels/project.rs` (operation rows, generator notes, and cutter footers), `gui/src/panels/mod.rs` (G-code toolpath notes), and `gui/src/app/toolpaths.rs` and `gui/src/checkui.rs` (generation warnings and findings). The wider rollout starts with a screen inventory and checks these patterns against each screen.

## Form layout

1. **Measure before placing a row.** Use the width inside the card after padding and any scroll bar. Measure translated labels and units at the actual font and scale. Give related rows a shared label column while the required controls fit. When two controls compete for space, move the second to its own row. If a single label and control still cannot fit together, place the wrapping label above the control. Use one layout calculation for the section so adjacent rows reflow together.
2. **Protect numeric values.** Size a numeric control for the formatted current value, representative limits for its range, the full stepper area, and edit padding. Render the value at the configured display precision. Fit a longer value by growing the control or switching the row layout. Use the editor’s horizontal scrolling for long expressions while typing. A stored 10.5 displayed with sufficient precision must read 10.5 in both the field and any readout. Preserve inch fractions, unit input, keyboard stepping, and the existing Enter and Esc behavior.
3. **Keep a field’s parts together.** Put the unit directly beside the value or in a reserved suffix cell. Reserve a consistent reset slot where resetting is available. Preserve alignment when a reset button appears and preserve widget identity and tab order when resizing crosses a layout breakpoint. Keep disabled control reasons available through keyboard focus and pointer interaction.
4. **Give each text type a fitting rule.** Wrap labels, validation messages, and help prose. Ellipsize names in lists and pickers, with the full name available on focus and hover. A numeric value uses the numeric layout rules. A critical warning wraps and remains readable.
5. **Use consistent spacing.** Start with 8 egui points between label and control, 4 between rows, and 12 between sections, following the active theme and scaling. Keep controls at least as tall as the theme’s standard interaction height. Make the section heading and spacing carry the grouping.

## What appears by default

| Content | Default placement |
|---|---|
| Inputs needed to set up or run the operation | In the form, grouped by the task the user is doing |
| Validation or a decision the user needs to act on | One concise message at the affected setting. Use the existing Checks surface for job-wide findings and for navigation to the full details |
| A generated result the user needs to interpret the settings | A compact label and value or short status near those settings |
| Help explaining a control, its limits, or keyboard shortcuts | Contextual help available on hover and by keyboard through the control or a focusable help affordance |
| Infrequent settings that change the operation | Advanced options. The collapsed header shows the count of active overrides. Keep consequential modes such as Air cut visible in the card header when active |
| Tool specifications, generator reasoning, or resolved feeds | Tool details or toolpath details, shown when opened. Keep existing edit controls available from their owning section |
| Editable project notes | The project Notes tab |

Give a fact one primary location in each view. Shared findings can link to the same details from several views. Use short labels and direct wording such as “Floor 5.25 mm” and “End mill skipped · floor too narrow.” Let messages wrap where the available width requires it. Explain successful defaults through labels and values. Reserve sentences for decisions, errors, and actions.

## V-carve operation card

Keep the operation title and estimated time in the header. Use the existing name and shape assignment actions. Group the fields in this order:

```text
V-carve                                      16 min 55 s
[Name]                         [Edit shapes]
Type              [V-carve ▾]    Cut [Climb ▾]

Tool              [90° V-bit Ø12 mm                 ▾]
Depth             [10.5] mm       V-bit pass [2.0] mm
Clear with        [Ø8 mm flat end mill               ▾]
Flat depth        [5.25] mm
Clearing pass     [1.2] mm

Tool order        End mill → V-bit             [Details]

▸ Advanced options (1 on)
▸ Tool details
```

This example shows field order and grouping. Use the measured stacking rules at narrow widths. With Advanced options open, **Wall stock** appears under the header. Its help explains that the value is measured sideways from the flat floor edge and that a positive value runs the end mill first. Show the configured amount in that field. In the compact layout keep the result of the choice, the tool order, visible. Use “V-bit only · floor too narrow” or the specific reason if the selected mill is skipped. Clearing pass remains available for a selected valid flat mill with a flat depth. Keep it editable when the current geometry skips the mill so the user can adjust settings freely.

Use at most two default result rows for a successfully generated V-carve. Show the tool order when two cutters run, or the clearing outcome when a selected cutter is skipped. Add a depth result if the effective floor differs from the entered value, or if the shape never reaches the target. For example, show “Floor limited to 5.25 mm” for a clamped floor and “Reaches 3 mm” for narrow geometry with no floor. The form already shows the entered floor depth. Put the diameter limit, depth adjustments, allowance, and rest machining explanation in Details. Critical warnings can add visible rows. During regeneration, use a single “Updating toolpath…” state and label or clear stale results. After a generation error, show the error with its affected field or existing Checks action.

Move the two cutter specification paragraphs into **Tool details**. Use one labeled block per tool with the machine-resolved spindle speed, feed, plunge, and stepover in a compact key/value layout. Put pass limits where the user edits them. Leave the project’s G-code summary and setup sheet available for review.

## Implementation phases

### 1. Shared field layout and the V-carve card

Add a small section layout helper in `gui/src/widgets.rs` or a sibling module, then migrate the V-carve rows in `gui/src/panels/project.rs`. Reuse the existing controls and focus behavior. Give the migrated numeric widgets a display path that preserves configured precision and refuses a too-narrow inline layout. Move the repeated cutter readouts below Tool details. Use this implementation to validate spacing, field sizing, and keyboard navigation before migrating other rows.

### 2. Compact result and warning presentation

Have V-carve preparation provide typed per-operation results containing the effective depth, achieved depth if lower, and clearing outcome with its reason and tool order. Attach these to the current generated output through the existing strategy and generation pipeline. Keep the existing detailed `Output.notes` for CLI and the G-code panel. Render the operation card from the typed result in the current display units. Use the existing findings for warnings, with a way to jump to the full message. Preserve export review behavior. Align the typed result with the diagnostic work in the three-step workflow spec so both efforts can share the same data contract. [Three-step workflow spec](../three-step-workflow/spec.md)

### 3. Migrate by screen

| Screen | Deliverable |
|---|---|
| Other operation cards | Adopt shared rows for depth, tool selection, tabs, and two-tool settings. Replace permanent explanations with contextual help and collect resolved specs under details |
| Project and Stock sidebars | Adopt shared rows for stock size, work zero, clamps, and placement. Keep essentials and add actions visible in empty states |
| Tools, Machines, and Preferences | Give settings a clear section and owner. Keep summaries short on list rows and put specifications in the selected item’s detail view |
| Export, G-code, and Checks | Keep the export action, output files, and findings easy to reach. Collapse optional and repetitive diagnostics by default and keep full details available via the relevant finding or disclosure |

For each migration, list the primary user tasks, mark duplicated text, and identify the remaining location for every removed copy. Treat the existing operation settings, save format, undo scope, and generated machining behavior as compatibility requirements. Coordinate placement of the shared components with the planned Design, Operations, and Export workflow.

## Acceptance checks

- At **1354 × 640**, **1354 × 820**, and a regular desktop viewport, fields, labels, units, and reset actions stay inside the card and avoid horizontal scrolling. Repeat at 125% UI scale. Test metric, decimal inch, and fractional inch display in English and Italian, with a long tool name. Use representative values `10.5 mm`, `0.2067 in`, and `15 31/32 in`, plus negatives where supported. Verify rendered numeric text and its bounds, including the text drawn inside the control. A test of the outer widget rectangle alone can miss the original defect.
- Tab and Shift+Tab traverse each group in visual order before and after the layout stacks. Enter applies edits, Esc restores the starting value, stepper arrows retain their behavior, and closing a disclosure returns focus to its header if focus was inside. Verify help and long names with keyboard navigation.
- With Advanced options collapsed, Wall stock stays behind the disclosure and its active count updates. The V-carve card has no tool-spec paragraphs in its default view. Test eligible clearing, wall stock and reversed order, an oversized end mill, a narrow carve that never reaches the floor, stale generation, and an export-blocking finding. Check that the warning and its action remain visible with explanatory help turned off.
- Extend the focused assertions in `gui/src/audit.rs` and the existing widget tests. Start with one V-carve fixture, one two-tool operation, and one shared numeric widget test. Capture collapsed and expanded V-carve screenshots with `scripts/shot.sh` at minimum width. Use the broader operation-card and dialog audit when migrating a shared component or finishing a group of screens. Run the existing export safeguards and targeted V-carve goldens when wiring generated summaries. [Screenshot and audit workflow](../../testing.md)
