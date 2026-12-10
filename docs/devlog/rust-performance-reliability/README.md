# R5 — Performance and reliability

Status: **R5.0 done, independent R5.1 lanes done, independent R5.2 property/hostile tests done**; R5.3 (Jobs/persistence fault audit) and architecture-dependent R5.1 lanes (CAM generation / `model.rs` / `history.rs`) deferred pending R2/R3/R4 & PR #87 integration.

- [Design specification](spec.md)
- [Kickoff prompt](prompts/kickoff.md)
- [R5.0–R5.2 implementation report, baselines, profiling & deferred assignments](phase-0-2-perf-reliability.md)
- Machine-readable JSON artifacts:
  - [Refreshed R5.0 pipeline baseline (`4230f55`)](baseline-pipeline.json)
  - [R5 candidate pipeline metrics (`a9190bf`)](candidate-pipeline.json)
  - [R5.0 workload baseline (`846bd72`)](baseline-workloads.json)
  - [R5 candidate workload metrics (`a9190bf`)](candidate-workloads.json)
- Merge-readiness pass (section 9 of the report): a bit-identical hit-distance fix, an independent reference oracle and Parts pick
  coverage, a 3D mesh cache bounded to one entry and matching the pre-cache drawing, and replay capacity trimming. Tested at `e5f2cea`.
  - [`bench_r5`: main / PR head / final](merge-workloads-final.json) ([main](merge-workloads-main.json), [PR head](merge-workloads-pr.json))
  - [`bench_baseline`: main / PR head / final](merge-pipeline-final.json) ([main](merge-pipeline-main.json), [PR head](merge-pipeline-pr.json))
- [Modernization program](../rust-modernization/spec.md)
