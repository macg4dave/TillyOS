---
name: run-checks
description: Select proportionate TillyOS validation for a completed change batch or merge boundary. Preserve required CI and release gates. Never builds installer images.
---

# Run TillyOS checks

Follow the *Proportionate validation and execution efficiency* policy in [AGENTS.md](../../../AGENTS.md). [TESTING.md](../../../TESTING.md) defines the required gates. This skill is for a completed batch, not every edit.

1. Inspect the final diff, identify affected components and choose the narrowest useful checks. For prose, comments and AI instructions, inspect changed text and affected links/formatting; do not compile or run Rust tests solely for non-executable changes. Run applicable repository checks at the batch boundary or rely on required CI and report them as pending.
2. For executable changes, use focused syntax checks, tests and compilation while iterating. At the batch boundary, run the relevant repository and format checks when applicable:
   ```sh
   cargo run --locked --bin tillyos -- repo check
   cargo fmt --all --check
   ```
   For isolated Rust changes, prefer affected crates/targets, for example:
   ```sh
   cargo clippy --locked -p <crate> --all-targets -- -D warnings
   cargo test --locked -p <crate>
   ```
   Use workspace clippy and tests for shared/workspace-wide changes or when the required gate calls for them. On Windows, `cargo test --locked -p tillyos-cli` is the supported set. Hook and overlay tests need Linux: use the x86 development box, `make docker-test`, or CI and report what is pending.
3. Changed an installer overlay script? `every_overlay_script_has_a_test` requires a test that names it. Changed pinned Debian packages? Refresh the fixtures (`fixtures_match_the_pinned_debian_packages`).
4. Full gates (`make test` or `make docker-test`) run on the x86 development box or in GitHub Actions, not on the Chromebook. Do not duplicate an equivalent required CI run locally without a reason. Never skip required gates; distinguish pending from passing evidence.
5. Never build an installer image (`make test-image`, `tillyos dev test-image`, `installer build`), run QEMU installer tests, or publish packages without asking the owner. Say which required check needs approval.
6. Reuse still-valid results. If a check fails, run focused checks while correcting it; repeat the affected broader gate when ready. Continue independent work while long-running checks execute, using distinct revisions/worktrees. Do not merge while required checks are pending.
7. Owner-requested changes go directly to `main`; issue fixes go through their pull request (AGENTS.md, *Where changes go*).
8. Report exactly what ran, scope/revision, pass/fail and relevant output, what was not needed, and what remains pending or could not run. Implementation alone is not a passing result.
