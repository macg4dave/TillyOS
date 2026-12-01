# Testing and merge readiness

Read AGENTS.md for the binding tier definitions. Run from a clean checkout and record the commit, host architecture and exact output.

## Available now (no root)
- `make test` also exercises 10 lifecycle/path/mount-option cases with mocked commands, six positive/four negative board cases, both Corsola audio codec defaults in a fixture, corrupt-kernel rejection and invalid installer inputs. These tests never access real disks.
- Docker: `docker compose build dev`, then `docker compose run --rm dev make test`. Focused lint: `shellcheck -x tools/*.sh tests/*.sh scripts/build-runtime.sh scripts/args-and-arch-check-functions.sh`.
- `make test` also runs seven Python artifact-report tests without network access. Five image-manager tests cover corruption, path escape,
missing images, incomplete exports and preservation of earlier successful images on failed export.
`powershell -File tests/download-candidate-test.ps1` (or pwsh) runs ten offline Windows ZIP/digest/extraction and argument-selection cases, including the installer checksum format; CI uses a free standard Windows runner for those.
- Native build and virtual-installer results, exact hashes and not-run physical gates are in [the candidate record](docs/CANDIDATE-2026-12-01.md).
- `make check`: parse shared build scripts, Corsola scripts and local tools; confirm required documents exist.
- `make test`: all checks plus diagnostic smoke assertions and 36 Magneton build/cache argument guard cases. CI uses the same command. Argument tests source only the guard with a mocked host architecture; they never execute build stages.
- `make hardware-report`: passive inventory only; does not establish hardware functionality. Review output before sharing. Run natively, not Crostini, for useful device evidence.

## Tier 2: image and installer
See [the build audit](docs/MAGNETON-BUILD-AUDIT.md) for the dependency map,
native ARM64 VM procedure, known stop gates and failure-injection regression queue.
The native GitHub ARM64 procedure passed; exact evidence is in HANDOFF.md.
WSL x86_64 and Docker user emulation checks alone remain Tier 1. The local
full-system ARM64 QEMU workflow supplies a separate ARM64 kernel and virtual
disks; its build result is recorded separately from native-runner evidence.

Use a fresh disposable ARM64 VM without physical host disks or private shares.
The full workflow uses the shared Debian tools container only within that VM.
`make build` runs image validation and a throwaway virtual installation before
compression. It validates GPT, kernel slots/packing, DTB presence, root identifiers,
filesystem integrity, packages and checksums. Execution status lives in HANDOFF.md;
implementation alone is not a passing Tier 2 result.

## Tier 3: real device (planned)
Use removable media first. Confirm recovery path, exact board and image hash. Record hardware test results in HARDWARE.md. Test cold boot, reboot, accelerated renderer, desktop use, networking, battery and suspend; audio remains disabled pending safe investigation. Internal installation and firmware changes require explicit approval and verified recovery. Verify update and rollback before declaring a daily-driver image.

## Report template
- Commit / image SHA256:
- Environment / hardware:
- Tier and exact commands:
- Observed results (pass/fail/skip/not run/blocked):
- Baseline comparison:
- Remaining risk / recovery:
- Verdict: ready for next tier / not ready (reason)
- AI tool and model:

Installer regressions additionally check packaged executable modes/symlink help,
Git command modes, exact confirmation (wrong case/whitespace rejected), and
invalid-target rejection even with the confirmation token. Full `make build`
also runs tests/installer-disks.sh on an owned virtual disk: complete geometry,
mounted/holder rejection without GPT writes, failed reload and planned reinstall.
Execution results are recorded in HANDOFF.md, not inferred from implementation.

## Magneton-only migration

The argument gate accepts only `chromebook_corsola aarch64 trixie` on an
ARM64 host. Negative cases retain removed board/architecture/release names to
verify rejection before build stages. Tests for removed GRUB/header hooks were
removed with those targets; Depthcharge, audio and installer safety tests remain.
The legacy image build is not yet a Debian Installer build.

The separate `make installer-build OUTPUT=<new-directory>` target adapts official
d-i using regular files and unprivileged Debian container tools. Every output
passes `tools/validate-installer.py`: both GPT tables/CRCs, bounds, kernel
attributes/signature, Magneton DTBs, FIT hashes, module ABI, driver-declared
firmware and overlay policy/modes. `tests/installer-media-test.py` adds eleven
offline tests, including corrupt GPT/header/backup/overlap cases, invalid cpio,
firmware cache/network/hash/redirect failures and four mocked boot-medium guard
paths, uppercase UUID normalization and protected-medium exclusion with Debian's
partman API. Mocked cases never touch devices. `tests/installer-smoke.sh <directory>`
requires QEMU and observes a diskless/networkless generic ARM64 d-i menu before
an expected timeout. None of these proves a complete install, update rollback
or physical Magneton functionality. The manual installer Actions workflow uses
this separate path; the legacy native-image blocker is not bypassed or fixed.

Four additional image-manager tests exercise the official Debian Installer
acquisition path: verified image/reuse and corrupt-existing rejection, four
metadata/archive/raw size/hash failures, network failure and insecure redirects.
`python3 tests/images-test.py` now runs nine tests. Real official-image inspection
and generic QEMU smoke evidence are in [the prototype record](docs/DEBIAN-INSTALLER.md);
these do not count as a completed installer or hardware gate.

## TillyOS cleanup verification

Unsupported release and architecture rejection remains covered by the existing
36 argument/cache cases. The retained Debian 13 ARM64 chroot stages were compared
to 927dea2 with all package, service and account mutations mocked; command traces
matched. See HANDOFF.md for results. Removal of unreachable paths is not evidence
of a full rebuilt image; the Tier 2 and physical gates still apply.
