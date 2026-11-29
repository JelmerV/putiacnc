# Session request

[index](../README.md)

> Do all 10 improvements. Put each in its own commit that you add to the open pr. Try to be efficient but thorough in your work.

The ten improvements are listed in the [spec](../spec.md). The user requested retry after the environment interruption.

## Phase 2

> Geometry names and an object list. Name outlines "Outer edge," "Mounting holes," or "Lettering." Find, select, hide and lock them
> without hunting on the canvas. Named undo history. Show actions such as "Resize rectangle" or "Detach from Pocket," with a preview of
> what undo will affect. Multi-operation editing. Select several operations and change shared settings together. Show "Mixed" when
> their current values differ. Choose machining start points. Drag a start marker along an outline, with a live preview of the
> resulting entry and travel moves. Explain disabled controls. Every unavailable action should explain why: "Select a closed outline"
> or "Choose a compatible cutter." Remember the workspace per project. Restore the view position, split orientation, expanded operation
> cards and visibility settings when reopening a design. Show preset changes clearly. Display whether an operation still matches its
> preset, with explicit actions to reapply the preset or update it. Geometry dependency warnings. Before deleting an outline, identify
> the operations that will lose it. Offer "Detach from this operation" alongside deleting the geometry everywhere. Clear stale-toolpath
> feedback. After editing geometry or settings, visibly mark the previous paths as updating so users can distinguish them from the
> current result. Project comparison. Compare the current design with its last saved version: moved shapes, changed depths, different
> cutters and reordered operations.
>
> These improvements started in different commits under pr13. Check the progress and finish the work

None of the ten were in PR #13 (it holds phase 1's different ten), so all ten were built here, on top of it. The session restarted once
mid-way ("Try again"); the work went on from the last commit.
