# Magneton roadmap

Goal: native, maintainable Debian 13 ARM64 on the Lenovo Magneton Chromebook's internal eMMC, retaining Depthcharge, hardware-accelerated graphics and reliable updates. Prefer upstream fixes and Debian packages.

Development work may proceed on magneton-testing before hardware is available. Do not skip physical gates or treat proposed features as completed.

| Phase | Priority | Work and exit gate |
| --- | --- | --- |
| 0 — Engineering foundation | P0 | Repository rules, local test gate, CI, handoff and read-only inventory. Exit: safe gate passes on exact commit. |
| 1 — Build audit | P0 | Trace existing script inputs, dependencies, caches, loop devices, mounts, cleanup, errors and download integrity. Exit: documented safe native ARM64 VM procedure; regression cases identified. |
| 2 — Baseline image | P0 | Build upstream-compatible Corsola aarch64 trixie image; record source revisions, package manifest, hashes and build logs. Exit: validated GPT, kernel, DTBs and filesystems; no physical disks exposed. |
| 3 — Removable-media validation | P0 | Verify model, recovery media, developer boot settings; boot known-good upstream image and candidate from removable media. Exit: physical hardware report and baseline comparison; no internal wipe. |
| 4 — Internal install and recovery | P1 | Audit installer target validation, persistent boot configuration, eMMC selection and rollback. Exit: isolated virtual-disk tests then explicitly approved physical install, cold boots and tested recovery. |
| 5 — Kernel lifecycle | P1 | Investigate existing two kernel slots, update packaging, success markers and failed-boot fallback. Exit: known-good recovery path and actual update/rollback test. |
| 6 — Graphics and desktop | P1 | Confirm Panfrost, Wayland and GNOME vs upstream desktop; verify Vulkan and hardware video separately. Exit: non-software renderer and measured usability; stable fallback. |
| 7 — Hardware quality | P2 | Wi-Fi, Bluetooth, camera, USB-C, suspend, thermal/battery measurements; research speaker noise without enabling audio by default. Exit: observed results and known limitations. |
| 8 — Repeatable releases | P2 | Isolated ARM64 build automation, reproducibility assessment, manifests, checksums and release notes; no publishing without authorisation. Exit: repeatable verified candidate and clear test status. |
| 9 — Upstream contributions | P3 | Submit small independent fixes only after maintainer policy review and user approval, with evidence and AI disclosure. |

## Current state

A [validated candidate image](docs/CANDIDATE-2026-12-01.md) is downloadable from
native ARM64 workflow run 46697595596 (source 6baefea). The shared Debian/Docker
build, structural validator and throwaway virtual installer passed. Source,
package manifests, hashes and logs are retained. This is readiness for controlled
removable-media testing, not a physical boot/install or daily-driver verdict.

## Acceptance tracking

### Phase 1: build audit and safety implementation

- [x] Trace inputs, dependencies, caches, loops, mounts, cleanup, errors and integrity.
- [x] Investigate upstream docs, sources and relevant open issues/PRs.
- [x] Document and execute the isolated native ARM64 VM procedure.
- [x] Correct loop allocation/nodes, cleanup, error propagation, path/architecture
  validation, verified downloads and safe audio defaults, with regression evidence.
- [x] Keep shared pipeline/hooks authoritative and preserve other target callers;
  their physical builds remain untested.

### Phase 2: first candidate

- [x] Build Corsola aarch64 trixie in a disposable standard ARM64 runner VM.
- [x] Record source/boot-tool pins, package/host manifests, logs and image SHA256.
- [x] Validate GPT, signed kernel slots, embedded DTBs, filesystem checks, root
  identifiers, installed packages and audio policy in rootfs/initramfs.
- [x] Validate installation onto a throwaway virtual disk with fresh identities.
- [x] Upload compressed candidate and reports without publishing a release.
- [x] Compare against the separately obtained published upstream release in a
  fresh native ARM64 VM; matching layout, filesystem/signature checks and full
  package differences recorded in run 46706333118. Physical comparison remains
  in Phase 3.

### Physical gates and remaining phases

- [ ] Phase 3: actual Magneton identity/recovery, upstream and candidate removable
  boot, cold boot/reboot, measured renderer and hardware baseline.
- [x] Phase 4 preparation: guarded installer and independent virtual-disk test.
- [ ] Phase 4 exit: actual firmware/persistence requirements, exact eMMC approval,
  physical internal installation, cold boots and recovery evidence.
- [ ] Phases 5?9: kernel lifecycle/rollback, measured graphics and hardware quality,
  repeatable releases and separately approved upstream contributions.

The owner has physical hardware; the agent has no connected physical session.
Consult HANDOFF.md and the candidate record for exact passed/not-run evidence.
The complete candidate is now preserved under build/images/github-46697595596/;
ZIP, compressed and raw image hashes passed locally. Physical tests remain pending.

## Next work

Fix and validate the installer, then follow the on-device development procedure
in [the installation guide](docs/MAGNETON-INSTALL.md). The owner already has
internal Debian running; do not reinstall or alter firmware automatically.
Preserve rescue/recovery options and capture actual device diagnostics. Keep
privileged image construction isolated from this working Chromebook.

## Maintenance
Keep roadmap items actionable with a measurable exit gate. Record evidence in HANDOFF.md or HARDWARE.md and remove superseded tasks. Avoid calendar estimates until build and physical test constraints are known.

### Local artefact and construction workflow

- [x] Preserve compressed/raw candidate locally and verify both original hashes.
- [ ] Execute the shared image pipeline in the full local ARM64 system VM.
- [ ] Export versioned successful images with manifests/reports; preserve failures.
- [x] Provide shared Windows/Make image catalogue and checksum commands.

### Physical milestone and installer reliability

- [x] Owner reports candidate boot from external USB SSD and native internal eMMC.
- [x] Record problematic initial partition handling and non-executable installer.
- [ ] Validate revised full GPT/kernel synchronisation and busy-target rejection on virtual disks.
- [ ] Build updated candidate with executable magneton-install/magneton-doctor commands.
- [ ] Physically retest revised installer only after owner approval; no automatic reinstall.
- [ ] Capture on-device diagnostics and test GPU/video/audio/suspend separately.

Reported installation succeeded after retries/reboot; installer reliability is
not established. Recovery, repeated cold boots and update/rollback remain gates.
