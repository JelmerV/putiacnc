# R2.1a typed operation and layer IDs

PR #106 introduced the ID types and allocator. The operation allocator reserves an ID above both the counter and the largest existing operation. Inlay creation reserves two consecutive IDs. Shape creation resolves its target drawing layer through `LayerId`.

The second increment types the model, operation membership, layer APIs, GUI and history inputs. The high-water counter `oid` stays an integer. A missing operation is `None` in Rust and zero on disk. Layer zero is `LayerId::FIRST`. Toolpath indices are still positional.

The architecture tests use typed inputs and expectations with the same behavior assertions. The baseline already included the M3 and M5 fixes for undo, dangling layer references and invalid operation IDs. See F4 and F7 in `tests/arch_history.rs` and F5 in `tests/arch_settings.rs`.

The two-operation tool-change fixture pins both history fingerprints and the first operation’s cache key. Wire tests cover scalar and array operation references, the `ops` alias, deduplication, and the distinct meanings of zero for active operations and active layers.

## R2.2 preparation

The Parts integration suite checks that drawing an open path and placing it from part-local coordinates round both signs of a half-grid coordinate away from zero. The production geometry migration follows R2.1b-core in the phase ledger.
