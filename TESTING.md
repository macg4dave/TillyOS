# Testing and merge readiness

Read AGENTS.md for the binding tier definitions. Run from a clean checkout and record the commit, host architecture and exact output.

## Available now (no root)
- `make test` also exercises 7 lifecycle failure/interruption cases with mocked commands, both Corsola audio codec defaults in a fixture, and corrupt-kernel rejection. These tests never access real disks.
- Docker: `docker compose build dev`, then `docker compose run --rm dev make test`. Focused lint: `shellcheck -x tools/*.sh tests/*.sh scripts/build-runtime.sh scripts/args-and-arch-check-functions.sh`.
- `make check`: parse shared build scripts, Corsola scripts and local tools; confirm required documents exist.
- `make test`: all checks plus diagnostic smoke assertions and 18 shared build-argument guard cases. CI uses the same command. Argument tests source only the guard with a mocked host architecture; they never execute build stages.
- `make hardware-report`: passive inventory only; does not establish hardware functionality. Review output before sharing. Run natively, not Crostini, for useful device evidence.

## Tier 2: image and installer (planned)
See [the build audit](docs/MAGNETON-BUILD-AUDIT.md) for the dependency map,
native ARM64 VM procedure, known stop gates and failure-injection regression queue.
The procedure has not been rehearsed. WSL x86_64 local checks are Tier 1 only.

Use a fresh disposable ARM64 Debian VM without host disks, shared directories containing private data or privileged host access. Confirm the fixed build paths and loop-device requirements. Validate image size, GPT types and priorities, kernel packaging, DTBs, root identifier, filesystem integrity, installed package manifest and checksums. Compare baseline and candidate; test negative inputs and interrupted operations on virtual disks. No automated full image build or image validator exists yet.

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
