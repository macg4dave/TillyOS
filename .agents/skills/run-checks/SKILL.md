---
name: run-checks
description: Run the right TillyOS checks for a change - repo check, Rust format, clippy and tests, focused crate tests - once, after all edits are done. Never builds installer images. Use before committing, opening a pull request or claiming a change works.
---

# Run TillyOS checks

[TESTING.md](../../../TESTING.md) is the full reference. Run checks **once, after all edits are finished**, not after every small change.

1. Always, from the repository root:
   ```sh
   cargo run --locked --bin tillyos -- repo check
   cargo fmt --all --check
   ```
2. For Rust changes, run clippy and the tests for the affected crates (`-p <crate>`), or the workspace for shared code:
   ```sh
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --locked -p <crate>          # or: cargo test --workspace --locked
   ```
   On Windows, `cargo test --locked -p tillyos-cli` is the supported set. Hook and overlay tests (`crates/tillyos/tests`) need Linux: run them on the x86 development box, in `make docker-test`, or leave them to CI and say so.
3. Changed an installer overlay script? `every_overlay_script_has_a_test` requires a test that names it. Changed pinned Debian packages? Refresh the fixtures (`fixtures_match_the_pinned_debian_packages`).
4. Full gate (`make test` or `make docker-test`) runs on the x86 development box or in GitHub Actions, not on the Chromebook.
5. **Never** build an installer image (`make test-image`, `tillyos dev test-image`, `installer build`), run QEMU installer tests, or publish packages without asking the owner. Say the change is ready for one and ask.
6. Work the owner asked for directly is then committed and pushed to `main`; issue fixes go to their pull request (see AGENTS.md, *Where changes go*).
7. Report exactly what ran, pass or fail with the relevant output, and what could not run and why. Implementation alone is not a passing result.
