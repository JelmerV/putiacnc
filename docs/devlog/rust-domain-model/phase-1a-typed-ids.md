# R2.1a typed operation and layer IDs

The first increment starts from `3cad525`, after rebrand phases 1–4. The operation allocator reserves an ID above both the counter and the largest existing operation. Inlay creation reserves two consecutive IDs. Shape creation resolves its target drawing layer through `LayerId`. Persisted model fields still use integers. The next increment migrates those fields and the operation membership and layer APIs.

The two-operation tool-change fixture pins both history fingerprints and the first operation’s cache key. Wire tests cover scalar and array operation references, the `ops` alias, deduplication, and the distinct meanings of zero for active operations and active layers.

## R2.2 preparation

The Parts integration suite checks that drawing an open path and placing it from part-local coordinates round both signs of a half-grid coordinate away from zero. The production geometry migration follows R2.1b-core in the phase ledger.
