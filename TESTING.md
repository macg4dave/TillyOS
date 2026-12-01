# Testing and merge readiness

Read AGENTS.md for the binding tier definitions. Run from a clean checkout and
record the commit, host architecture and exact output. Execution results live in
HANDOFF.md; implementation alone is not a passing result.

## Tier 0/1: safe local gate (no root, no devices, no network)

`make test` (CI uses the same command; in Docker: `docker compose run --rm -T dev make test`):

- `tools/check.sh`: parses every shell script, checks required files and local
  documentation links.
- `tests/doctor-smoke.sh`: the passive hardware report's output schema.
- `tests/board-check.sh`: six Magneton SKU compatibles accepted; generic Steelix,
  other SKUs and malformed strings rejected.
- `tests/artifact-reports-test.py` (7) and `tests/images-test.py` (7): range
  download transport, checksum corruption/path escape/empty directories, pinned
  official d-i acquisition, corrupt metadata/archive/raw pins, network failure
  and insecure redirects.
- `tests/installer-media-test.py` (12): corrupt GPT/header/backup/overlap, invalid
  cpio, firmware cache/network/hash/redirect failures, mocked boot-medium guard
  paths, uppercase `kern_guid` normalisation and protected-medium exclusion through
  Debian's partman API. Mocked cases never touch devices.

Focused lint: `shellcheck -x tools/*.sh tests/*.sh` plus the overlay hooks (see
`.github/workflows/magneton-checks.yml`). Windows: `powershell -File
tests/download-candidate-test.ps1` runs nine offline ZIP/digest/extraction and
artifact-selection cases.

## Tier 2: construction and emulated installation

- `make installer-build OUTPUT=<new directory>` runs `tools/validate-installer.py`
  on every output: both GPT tables/CRCs, bounds, ChromeOS kernel attributes and
  developer-key signature, three Magneton DTBs, every FIT hash, kernel/module ABI,
  driver-declared firmware and exact overlay content/modes.
- `tests/installer-smoke.sh <dir>`: diskless, networkless generic ARM64 QEMU boot
  reaches the d-i main menu. Proves userspace startup only.
- `tests/installer-install.sh <dir> <new test dir>`: unattended d-i installation
  (test-only preseed with random credentials) from a copy of the medium onto a
  new 12 GiB regular-file disk; the medium copy must be byte-identical afterwards.
- `tests/installer-target-test.py <test dir> <reports>`: inspects the target
  without mounting: only the requested account, locked root, matching password
  hash, Debian kernel with modular sound, audio restriction, pinned firmware,
  depthcharge-tools update hooks, fstab root UUID and a signed kernel slot whose
  command line names the new root.
- `tests/installer-update.sh <test dir>`: boots the installed system (QEMU virt)
  with slot 1 as the booted `kern_guid`, runs Debian's `update-initramfs`, and
  checks offline that depthcharge-tools wrote slot 2 as a one-shot try with higher
  priority while slot 1 remains the successful fallback.

None of these emulate Depthcharge or Magneton devices. Firmware fallback after a
failed boot, display, keyboard, Wi-Fi and storage on the real machine are Tier 3.

## Tier 3: real device

Use removable media first; keep the existing working installation and recovery
media. Record results in HARDWARE.md with the image SHA256. The exact test list
is in [DEBIAN-INSTALLER.md](docs/DEBIAN-INSTALLER.md#physical-test-plan).
Internal installation and firmware changes require explicit approval.

## Report template
- Commit / image SHA256:
- Environment / hardware:
- Tier and exact commands:
- Observed results (pass/fail/skip/not run/blocked):
- Remaining risk / recovery:
- Verdict: ready for next tier / not ready (reason)
- AI tool and model:
