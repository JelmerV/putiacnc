# Phase 5a: sandboxed script loading

[Index](README.md) · previous [Phase 5 plan](phase-5-plan.md) · next [Phase 5b](phase-5b-rhai-handlers.md)

The local package loader compiles `post.rhai` from the machine snapshot. The existing cache key already
includes the script contents and the package's location, so changing a script invalidates the cache and
diagnostics identify the right file.

The compiler checks top-level declarations and handler signatures with optimization off. It runs no
top-level code or function bodies. The engine starts with a small set of arithmetic, string, logic and
iterator packages. Rhai's module, time and closure features are disabled. The sandbox also bounds
the source, operations, nesting, variable count and values. The dependency pins the version because
the declaration checks inspect Rhai's AST.

The gate is `cargo test -p putiacnc-core --lib post::script`. The tests cover script diagnostics,
function-only loading, external APIs, looping, recursion, and string, array and map growth.
