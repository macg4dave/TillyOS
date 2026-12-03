# Instructions for AI agents

TillyOS is the project name. Applies to Codex, Claude Code, Copilot and other coding agents working on TillyOS.

## Project and navigation

TillyOS provides standard Debian installation and Magneton hardware integration. It originated as a fork of the Velvet OS imagebuilder (see LICENSE.md for attribution) and is now independent, targeting native Debian 13 ARM64 on Lenovo IdeaPad Slim 3 Chromebook 14M868 (Magneton, MT8186/Corsola), using the original Depthcharge firmware. Confirm the actual board before assuming device-specific properties. Only Lenovo IdeaPad Slim 3 Chromebook 14M868 (82XJ), Magneton, is supported downstream. Do not reintroduce unrelated hardware targets, the removed Velvet-based preconfigured image builder or Velvet kernels/tools/repositories.

Read only the documentation relevant to the task, plus these rules:

- [TillyOS README](readme.md) and [Corsola README](systems/chromebook_corsola/readme.md): existing support and known limitations.
- [Roadmap](ROADMAP.md): priorities and acceptance criteria.
- [Testing](TESTING.md) and [Handoff](HANDOFF.md): required checks and durable findings.
- [Hardware matrix](HARDWARE.md): diagnostics and physical test evidence.
- [Debian Installer integration](docs/DEBIAN-INSTALLER.md): media construction, overlay, validation and physical test plan.
- `systems/chromebook_corsola/`: installer pins and d-i overlay; `tools/`, `tests/`: construction, validation and emulated tests. Inspect callers and actual source before proposing commands.
- Relevant upstream Debian, Debian Installer, Linux kernel and Mesa sources.

## Product direction

Provide a familiar installation of ordinary Debian 13 ARM64 using the original
Depthcharge firmware. Adapt official Debian Installer first: evaluate Debian's
partman-cros, depthcharge-tools-installer and depthcharge-tools before custom code.
Investigate live-build and existing Chromebook projects; consider Calamares only
if d-i is unsuitable. Do not build an account wizard or partition manager when an
established component can do the work.

Installer prompts must cover locale, keyboard, networking, hostname, personal
account/password, time zone, selected storage and desktop choice where practical.
No predefined users/passwords, password hashes or automatic login in the new
installation path. Prefer standard GNOME/Wayland after measured hardware tests;
XFCE may remain optional. Keep APT/security updates, PAM, keyrings, Polkit,
NetworkManager, IPv4/IPv6, DNS, systemd and PipeWire/WirePlumber standard.
Diagnose account, keyring and IPv6 failures rather than disabling functionality.

Custom scope: installation-media boot, Depthcharge partitions and signed kernels,
DTBs, required firmware/patches, hardware integration, safe storage installation,
kernel updates, recovery and diagnostics. Reuse Debian or maintained external
components before adapting existing code, and justify any new implementation.
Keep working Docker/VM, native ARM64 Actions, checksums and manifests. Exclude
images from Git. Preserve the owner's existing internal installation and recovery
baseline (the owner's installed system is not managed by this repository); test
individual hardware changes without requiring reinstallation.
Do not add unnecessary prompts to Debian Installer itself; its standard storage
selection and confirmation remain mandatory.

## Scope and implementation

- Inspect the implementation, tests, current diff and worktree before editing. Check relevant open upstream and downstream issues/PRs for existing fixes or duplicate work; disclose if this check was unavailable.
- Make the requested change and its necessary tests/docs. Report unrelated defects separately; no opportunistic rewrites, renames, mass formatting or dependency upgrades.
- Search for existing helpers and fixes first. Keep one authoritative implementation of each operation, configuration policy and validation rule. Extend existing platform hooks rather than duplicating the shared build pipeline.
- Prefer Debian packages, upstream kernel/Mesa support and narrow board-specific overrides to custom patches. Keep implementation specific to Magneton. Pin source revisions and record provenance and checksums where available; verify licence compatibility and retain notices.
- Fix root causes rather than hiding errors with retries, ignored exit statuses, arbitrary sleeps or unsupported fallbacks. Preserve useful diagnostics and do not invent hardware identifiers, build options or feature support.
- Keep one logical change per PR. Around 400 changed lines (excluding generated output and fixtures) is a review signal, not a hard limit. Explain larger reviewable stages first: preparation, implementation and tests, then activation. Keep intermediate commits coherent.
- In permitted shell, quote expansions and check error handling and cleanup. Avoid repository-wide formatting or lint suppression. Change the source or generator rather than hand-editing generated output.

## Non-blocking development

- Launch long builds, tests, VM runs, downloads and other external operations
  asynchronously or in managed background processes. Track each operation's
  process or run ID, source commit, log, expected output and dependencies.
  Switch immediately to independent work when available.
- Use `gh run view` or `gh run list` between tasks. Do not use `gh run watch`
  during autonomous development. Avoid blocking waits, long sleeps, polling
  loops and duplicate workflows for the same revision. Read failure logs
  promptly. Retrieve and verify successful artifacts before reporting them
  as available.
- Isolate concurrent work with source snapshots, worktrees or separate build
  directories. Preserve active build inputs and limit concurrency to available
  CPU, memory and storage. When blocked, record the specific dependency and
  return to the task when it clears.
- Record outstanding operations and their identifiers in the handoff. Leave
  useful operations running when the session ends.

## Languages: Rust first

Permanent policy; detailed standards, workspace layout and the audit of existing code are in [docs/RUST.md](docs/RUST.md).

- **Rust** is the primary language for all TillyOS-owned code: tools, build orchestration, installation logic, validation, hardware diagnostics, automation and test utilities. Use one Cargo workspace with a shared library; one authoritative implementation per operation; no crate or binary per minor operation.
- **Migrate incrementally.** Working scripts stay until they need a functional change. That change migrates the component to Rust: understand its behaviour and callers, keep required compatibility, port the tests (including failure paths), update every caller and doc, then delete the old implementation in the same change. Never keep parallel implementations, and do not migrate code only to add Rust.
- **Shell** only for small integration points whose format another system dictates (Debian Installer, systemd, initramfs and kernel hooks), package-installation steps and minimal entry points. No complex validation, state or business logic in shell. Do not wrap Rust binaries in scripts without an integration need.
- **No Python** for TillyOS-owned code, including tests and committed utilities. Existing Python is migrated when it needs a functional change. Debian or third-party software that uses Python internally is fine.
- Coordinate established tools (APT, dpkg, d-i, cgpt, vboot, mkimage, cpio, e2fsprogs, QEMU) instead of reimplementing them; Rust validates their inputs and outputs and reports failures.
- Rust changes pass `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` on ARM64, the only target. On an ARM64 machine, do not build or test on x86-64 (natively or under emulation); x86-64 remains a supported development host and CI may still run it, but it is not required evidence. Use typed errors and validated, checked parsing of external data; no unchecked results, silent fallbacks, blind retries or panics on external input; `unsafe` only with justification. Commit `Cargo.lock`. Ship device-side tools as Debian packages.

## Build and verification

Choose checks according to the actual risk; higher tiers include applicable lower tiers. These are local development rules, not a claim that automated coverage exists.

| Tier | Scope | Required evidence |
| --- | --- | --- |
| 0 | Documentation only | Review the full diff, check referenced paths/commands, run applicable documentation checks. |
| 1 | Shell scripts, configuration and non-privileged logic | Syntax checks, focused regression tests and relevant lint where available. Exercise failure paths, missing dependencies and invalid inputs without touching real devices. |
| 2 | Build pipeline, packages, image layout, kernel packaging or installer logic | Build/test in an isolated disposable Debian VM; inspect image layout and kernel/root metadata; verify checksums and manifest. Exercise installer logic on throwaway virtual disks only. Compare against a known-good baseline. |
| 3 | Boot, GPU, video, audio, suspend, power, firmware, installation or kernel updates | Appropriate Tier 2 checks plus real Magneton hardware evidence, including rollback/recovery where applicable. Hardware operations require the permissions below. |

Run `make test` from the repository root for the safe local gate (also used by CI); `make check` performs static checks only. `make hardware-report` is a passive inventory, not hardware validation. See TESTING.md. There is no established automated full-image build or hardware-test gate yet; do not invent commands or claim missing coverage exists.

- A bug fix needs a regression test that fails before the fix where feasible; new logic needs a test. If a hardware-dependent failure cannot be reproduced, document that limitation and the exact physical test needed.
- Never weaken assertions, disable a test, suppress a real failure, fabricate logs or count a skipped test as a pass. Distinguish passed, failed, skipped, blocked and not run.
- Run the appropriate tests before claiming success. Record exact commit/source identity, environment, commands, actual counts where available, image SHA256, kernel/Mesa versions and observed results. For behaviour changes compare the baseline and candidate under equivalent conditions.
- A successful shell parse is not an image build; an image build is not a boot; an emulated boot is not physical hardware validation. Report the highest tier actually verified.
- Review the entire diff, including tests and docs. When reviewing a PR, test against the current base in an isolated clean checkout/worktree rather than a stale or dirty tree.

## Device and build safety (non-negotiable)

- Preserve Depthcharge verified-boot-compatible kernel packaging, DTBs, GPT kernel priorities, root identification and a known-good boot path. Do not assume GRUB or generic UEFI. Review kernel update compatibility and provide rollback.
- Inspect scripts and callers before running them. Installer construction is unprivileged and uses regular files only; emulated installation tests use newly created regular-file disks in the `vm` container. Never expose physical disks or loop devices to tests, and never run privileged image-building code on a normal development host.
- Never execute firmware writes, developer-mode changes, partitioning, formatting, dd, internal installation or other destructive host/device operations on real hardware without explicit approval for that exact operation and a verified target. Read-only diagnostics are distinct from writes. Verify board, root device, recovery and backups before proposing destructive steps.
- Audio is enabled; never hide an audio defect behind a module block (owner decision, 2026-12-02). Fix the cause: kernel, DT, firmware or UCM. The RT1019P speaker amplifier has no protection of its own, so first speaker playback after an audio change is attended, at low volume, with `EN_SPKR` (GPIO 150) observed. Do not bypass thermal limits.
- Do not silently enable experimental Vulkan, unstable kernels or power-management tweaks. Measure before and after each change.
- Never commit credentials, private logs, firmware dumps, recovery images or generated disk images. Redact serial numbers and other personal identifiers.

## Documentation and handoff

- Follow [images/STYLE-GUIDE.md](images/STYLE-GUIDE.md) for branding and keep screenshots labelled accurately.
- User-visible changes must update the affected user documentation. Keep roadmap acceptance criteria current; record completed work and remove superseded TODOs without losing durable evidence.
- Put physical test outcomes and unresolved hardware questions in HARDWARE.md (or link to a dedicated test record). Record build/recovery discoveries in the relevant documentation instead of duplicating contracts or maintaining competing guides.
- Distinguish upstream-reported support from locally verified results. When evidence is incomplete, record what is missing and how to obtain it. Do not declare the image ready for installation until the required checks pass.

## Git, review and AI disclosure

- `main` is the TillyOS development branch; use short-lived topic branches for experiments. TillyOS is independent of Velvet OS: do not submit anything to Velvet OS without the owner's instruction.
- Preserve existing user changes. Do not commit, push, open/merge PRs, publish releases or post comments/issues except within explicit user authorisation for the task.
- Keep commits logical and describe the reason and root cause. Use concise area-prefixed subjects consistent with the project. Every commit should remain coherent.
- PR descriptions should contain: what and why, changes, **Tested** (source identity, environment, commands and actual results), **Not tested** (including blocked/skipped checks), **AI use** (tool, exact model if known, role), and a readiness verdict. Link related issues. Disclose AI assistance in contributions; follow upstream's actual contribution policy. Do not send untested patches or automated issue/PR spam.
- Do not guess a model name or invent test output. If a test or review is requested, report the findings and verdict; do not post them unless authorised.

## Definition of done

A scoped change is reviewed for compatibility and safety, the applicable verification tier has passed, documentation reflects actual behaviour and rollback is available where needed. Missing required checks mean verification is incomplete: explain the blocker and what remains. Only real hardware evidence establishes physical functionality.

Engineering workflow principles adapted from [XCL agent instructions](https://github.com/xcl-dev/xcl/blob/main/AGENTS.md) and the existing downstream RAMpire/ShellMate rules; project-specific constraints take precedence.
