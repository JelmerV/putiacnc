# R0.3 — Workspace formatting boundary

The V-carve work merged in #95 and the staged toolpath integration merged in #98. GitHub listed no open PRs when the formatting started from `main` at `dd323964efccae908e60c34e2a31d31031a5c473`.

The standalone formatting commit `4a35c47` used `cargo fmt --all` with rustfmt 1.11.0 from Rust 1.100.1. The check found 6,354 diff hunks before formatting. A second formatter pass settled two files, and `cargo fmt --all -- --check` then passed. The formatting commit touches 300 Rust files. The diff for `tests/data` and `tests/golden` is empty.

The **Rust formatting** job runs independently of the builds. The required `test` job checks its result alongside the Linux matrix and the CI script tests. The pull request records the full verification results for the final candidate commit.
