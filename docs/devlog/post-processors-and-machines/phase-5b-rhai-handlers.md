# Phase 5b: script handlers through the post engine

[Index](README.md) · previous [Phase 5a](phase-5a-rhai-sandbox.md) · next [Phase 5c](phase-5c-rhai-export.md)

The engine runs a matching Rhai function for each event. The manifest's fallback templates handle the other
events. The script receives one event and the values from the same property validation the form and templates use.
The engine validates and formats requested blocks in order and creates their source entries. Lines and notes stay
in memory until the render succeeds. Required commands must produce a command block.

The arc planner treats scripted non-motion events as boundaries. Fitted arcs go through `on_circular` and take
their source from the run's first cut. The tests exercise modal words across a stop, formatted tool numbers and
offsets, template fallback, a scripted arc, machine code and line numbering, and errors with file and line.
Rhai's per-call limits are supplemented by per-program execution and output limits. Map key sizes and nested
assignment are restricted so script-created data stays inside the sandbox's memory budget.

The gates are `cargo test -p putiacnc-core --lib post::` and
`cargo test -p putiacnc-core --test golden --test independence`. The golden matrix remains byte-identical.
