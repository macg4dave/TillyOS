# Testing and merge readiness

Read AGENTS.md for the binding tier definitions. Run from a clean checkout and
record the commit, host architecture and exact output. Execution results live in
HANDOFF.md; implementation alone is not a passing result.

## Tier 0/1: safe local gate (no root, no devices, no network)

Run `make test` on Debian 13 ARM64 with the [native build tools](docs/DEVELOPMENT.md#native-development-on-debian-13-arm64),
or run `make docker-test` with the development container. ARM64 is the target:
on an ARM64 machine, run the native ARM64 checks only; x86-64 results (from CI
or an x86-64 development host) are optional and never required evidence.
CI runs the same test target.

- `tools/check.sh`: parses every shell script, checks required files and local
  documentation links.
- `tests/artifact-reports-test.py` (7) and `tests/images-test.py` (3): range
  download transport, checksum corruption, path escape and empty directories.
- `cargo test --workspace` (72 library unit, 1 CLI and 15 integration): GPT primary/backup header and table corruption
  and overlap; FDT round trip, property replacement and malformed blobs; newc
  overlay order, modes, truncation and Linux-compatible filename NUL padding; required hashes on every FIT payload, hash recomputation and unsupported
  algorithms; reproducible overlay mtimes and modes; pinned d-i acquisition and
  firmware cache/pin/network/non-HTTPS failures (mocked, nothing published);
  signed command line (including the missing `console=tty0` regression);
  emulation command line, early diagnostic/unknown-medium refusal and kernel-update acceptance rules;
  Magneton compatibles; target account/package parsing; and the d-i hooks run
  under sh/bash with mocked commands: boot-medium guard (four cases, uppercase
  `kern_guid`), protected-medium exclusion through Debian's partman API, target
  firmware hook, keyboard rule hook (byte-identical copy, rerun, missing source),
  CPUFreq module-load hook (single-module policy, byte-identical copy, rerun,
  missing source), `/tmp` mask hook (fresh target, rerun, existing unit), the
  recipe's swap entry, target swap (GPT type, UUID in fstab) and `tmp.mount`
  mask parsing,
  UCM profile hook (byte-identical files, `conf.d` link, rerun), DKMS registration
  (tree names match `dkms.conf`, byte-identical `/usr/src` trees, rerun, apt and
  `dkms add` failures, missing trees), DKMS module names and listing checks,
  the depthcharge-tools Steelix and target command-line
  hook, and the diagnostic
  log writer (writes only to the booted medium's `TILLYOSLOG`, records blocked
  process stacks, stops cleanly when the guard protects the medium, never
  starts without `tillyos.log` or after protection); kernel udeb dependency
  resolution (including linux-base without Kernel-Version), initrd kernel
  replacement and preserved device-node headers; backports hook mirror rejection
  and APT failure propagation; SDIO driver/WPA/regulatory prerequisites,
  missing module dependencies, disabled DT hosts and broken power-sequence
  links; passive hardware-report fixtures for SDIO/driver/RFKill, missing data,
  malformed counters and identifiers, CPUFreq, thermal and battery data,
  memory sleep mode selection and suspend counters, coreboot console
  boot records (log-level marker bytes, truncated and non-UTF-8 consoles, wake
  attribution to the previous boot, malformed tokens), boot diagnostic flags,
  IPv6 scope counts, help/invalid arguments, unconfirmed boards
  and exclusion of private addresses/serials/SSIDs; external-tool stderr/status
  on broken input pipes, large bidirectional streams and missing commands;
  required firmware must be nonempty regular data at its actual kernel search
  path (empty files, directories, dangling links and wrong-prefix entries fail);
  smoke command lines carrying no module block, menu/log evidence and exact expected exit
  status. Nothing touches devices.

Focused lint: `shellcheck -x tools/*.sh` plus the overlay hooks (see
`.github/workflows/magneton-checks.yml`). Windows: `powershell -File
tests/download-candidate-test.ps1` runs nine offline ZIP/digest/extraction and
artifact-selection cases.

### Rust gates

`make test` runs `make rust-check`, which CI runs in the pinned Debian container
on x86-64 and native ARM64:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

A migration ports the replaced component's tests, including failure paths, and
must pass the same Tier 2 checks as the code it replaces.

### Branding packages

`make test` checks that every wallpaper is listed in `branding/wallpapers.list`.
The arch-independent package build validates the GNOME override with
`glib-compile-schemas --strict`. `tests/branding-package-test.sh` installs,
upgrades and removes the branding packages as root inside a disposable Debian 13
container only (it refuses to run elsewhere). CI runs it after the package build
on native ARM64 (x86-64 CI results are optional). The commands are in [Branding](docs/BRANDING.md#building-and-testing).
It does not show the theme on a display: GNOME, GDM and Plymouth rendering on
Magneton is Tier 3.

## Tier 2: construction and emulated installation

- `make installer-build OUTPUT=<new directory>` runs `tillyos installer validate`
  on every output: both GPT tables/CRCs, bounds, ChromeOS kernel attributes and
  developer-key signature, required signed command-line parameters, three Magneton
  DTBs, every FIT hash, kernel/module ABI, driver-declared firmware and exact
  overlay content/modes. The validation report identifies the image by filename
  and SHA256 so it stays usable after the artifact is downloaded.
- `tillyos test smoke <dir> <new test dir>` and `tillyos test install` verify
  the image's first signed ChromeOS kernel slot and extract the QEMU kernel
  and initramfs from it. A candidate directory containing the raw image is
  sufficient. Standard and diagnostic policy come from the signed command
  line in that slot.
- `tillyos test smoke <dir> <new test dir>` replaces the shell smoke test.
  Standard and text media get a 150-second diskless, networkless generic
  ARM64 QEMU boot that must reach both the d-i menu and language prompt. Diagnostic media use
  240 seconds and a newly copied regular-file USB medium; mtools refuses a
  nonempty FAT volume (no stale log evidence), then reads back a populated
  kernel log, module list and valid uptime of at least 30 seconds. Only the
  expected timeout exit code is accepted. Original image SHA256 must stay
  unchanged. `result.json` and console/log files remain in the test directory.
  No target disk or network is attached; no Depthcharge or physical Wi-Fi test.
- The smoke test and `tillyos test install` use a serial console, so d-i
  always selects its text frontend there: they exercise the graphical medium's
  text path only. The graphical frontend and the X-failure fallback are
  covered by the hook tests in `cargo test` and by the physical test plan.
  Text media (`--text`) are smoke-tested like standard media; `tillyos test
  install` still requires standard media.
- `tillyos test install <dir> <new test dir>`: unattended d-i installation
  (test-only preseed with random credentials) from a copy of the medium onto a
  new 12 GiB regular-file disk; d-i syslog is captured; the medium copy must be
  byte-identical afterwards. The QEMU command line is the image's signed one
  (real `kern_guid` substituted) plus test parameters, so the target inherits
  exactly what it would on hardware.
  Only the standard variant is accepted, before any test files are created:
  diagnostic media deliberately write to TILLYOSLOG. Test their
  logger separately with a USB-storage boot and FAT readback.
- `tillyos installer inspect-target <test dir> <reports>`: inspects the target
  without mounting: only the requested account, locked root, matching password
  hash, Debian kernel, MT8186 UCM profile, per-route WirePlumber mic calibration,
  GNOME Camera launcher, `dkms` and matching headers, all
  overlay-declared DKMS modules in `updates/dkms`, Steelix override, top-row udev rule,
  pinned firmware, depthcharge-tools update hooks, fstab root UUID and a signed
  kernel slot whose command line names the new root and carries the installed
  command-line policy, including `console=tty0` and quiet logging. It also verifies
  the swap partition and its UUID entry in fstab, the on-disk `/tmp` policy,
  and the absence of inherited diagnostic arguments.
- `tillyos test kernel-update <test dir>`: requires a regular-file target from
  the emulated installation and boots a copy of the installed system
  (QEMU virt) with slot 1 as the booted `kern_guid`, checks
  `depthcharge-tools.service` is enabled and runs `depthchargectl bless` as that
  service does after a completed boot, runs Debian's `update-initramfs`, then
  checks offline that slot 2 is a one-shot try with higher priority while slot 1
  is unchanged and marked successful. The test accepts guided targets with
  trailing swap and targets from the earlier guided recipe without swap.

None of these emulate Depthcharge or Magneton devices. Firmware fallback after a
failed boot, display, keyboard, Wi-Fi and storage on the real machine are Tier 3.

## Tier 3: real device

Use removable media first; keep the existing working installation and recovery
media. Record results in HARDWARE.md with the image SHA256. The exact test list
is in [DEBIAN-INSTALLER.md](docs/DEBIAN-INSTALLER.md#physical-test-plan).
Internal installation and firmware changes require explicit approval.

Use the [installed-system baseline](docs/MAGNETON-FIRST-BOOT.md) for the
post-install checks and owner-attended tests. Capture the passive hardware
report before and after any approved power or kernel change. Keep the native
update and cold-boot results separate from the emulated slot-write result.
Use `dpkg --audit`, `apt-get -s check`, `systemctl --failed` and
`systemctl --user --failed` for local Debian consistency. Review the boot log
locally for firmware and probe failures. Query the graphics renderer and
physical boot slot separately from the passive report. Record only redacted
observations.

## Report template
- Commit / image SHA256:
- Environment / hardware:
- Tier and exact commands:
- Observed results (pass/fail/skip/not run/blocked):
- Remaining risk / recovery:
- Verdict: ready for next tier / not ready (reason)
- AI tool and model:
