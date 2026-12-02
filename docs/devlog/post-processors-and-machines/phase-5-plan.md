# Phase 5 plan: Rhai post handlers

[Index](README.md) · previous [Phase 4c](phase-4c-machine-manager.md) · next [Phase 5a](phase-5a-rhai-sandbox.md)

The phase uses the current `Program`, `Post` and `PostPackage` contracts. Machine folders and
`.putiamachine` files already snapshot both post files and include them in the package hash.
The manifest stays the source of property definitions and types, including for the machine manager.
The existing Test post path takes a machine snapshot. Built-ins keep using templates.

| Subphase | Work | Gate |
|---|---|---|
| 5a | Compile the optional snapshot script in a restricted Rhai engine. Validate top-level declarations and handler signatures, and set resource limits. | Load errors point to the script. Loading runs no script code. Sandbox tests cover external access, unbounded execution, recursion and data growth. |
| 5b | Dispatch individual handlers from the post engine. Pass an event and validated properties. Render block requests with the existing template formatter and attach source events in the engine. | Tests cover handler fallback, modal words and resets, arcs, source mapping, diagnostics and output limits. Template goldens pass. |
| 5c | Exercise machine folders, packaged projects, Test post and CLI export. Document script authoring. | Real export rejects script failures and text that fails the independent verifier. The CLI writes no failed export. Workspace tests, independence and golden checks pass. |

The arc planner currently scratch-renders non-motion templates to see whether they break a run. It treats an event
with a scripted non-motion handler as a boundary and calls that handler once in the render pass. This keeps script
notes, limits and output in event order and preserves template-only fitting.

Rhai code and its effects stay in `src/post/`. GUI source display remains manifest-based. The machine manager's
existing error and Test post paths receive script diagnostics. The phase stops if a required change reaches into
the concurrent three-step workflow's document, history or project mutation paths.
