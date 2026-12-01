# Engineering handoff

Durable findings, not a session transcript. Update when evidence changes; link test records and source commits rather than duplicating contracts.

## Baseline
- Fork upstream main is preserved. Work starts on magneton-testing; reviewed changes move to magneton.
- Upstream target: chromebook_corsola / aarch64 / trixie. Argument validation requires an architecture-compatible host. Native ARM64 disposable Debian VM preferred.
- Upstream build uses fixed /compile/local paths, bind mounts, chroot and /dev/loop0. Audit cleanup, target checking and error propagation before running.
- Corsola partition mapping: ext4 boot (3), Btrfs root (4); create-image.sh creates two ChromeOS kernel slots before those partitions. This is not proof of working A/B updates.
- Corsola get-files.sh references kernel 6.18.34-stb-cbm+ at the inspected baseline. Verify release availability, integrity and dependencies.
- Upstream Corsola README says sound is disabled after reports of abnormal noises, but the source audit found active UCM paths and no disabling step. Disabled audio in newly built images is unverified; resolve before boot. Do not enable speakers automatically.
- Prior downstream static CI passed; no physical test, custom image, installation or kernel update is verified.

## Next work
Current continuation: Phase 1 baseline is committed as 83200ba and pushed. Docker
development image builds on Windows Docker Desktop amd64 and passes make test.
The native ARM64 build workflow and shared lifecycle are being implemented, with
Tier 2 execution pending. Do not claim an installable image before validation.

Native run 46692977604 on f8e5499 passed ARM64 container build, safe tests,
loop/mount preflight, bootstrap and root construction. It failed before mkfs:
kernel partitions existed but the container /dev had no loop partition nodes.
The next candidate creates and verifies nodes from sysfs after partprobe; no
sleep/retry workaround. Both amd64/ARM64 development-container CI jobs passed.
Package caches now save on failure too. Full image validation is still pending.

Installer preparation: upstream vtinstall at 8517b06 was audited. It matches
devices by regex, ignores rsync failures, and substitutes labels rather than UUID
fstab entries. The downstream installer follows its copy flow but reuses shared
Depthcharge layout/kernel functions, verifies a whole unmounted MMC target on
Magneton, requires an exact erase phrase, assigns fresh identities, and writes
both verified kernels. It is included in the rootfs. Candidate gate now includes
a throwaway 6 GiB installation and independent validation. Implementation is
Tier 1 tested; native installer execution and all physical operations pending.
Hardware report v2 adds allowlisted package versions/session without raw logs or
identifiers. Current safe gate has 24 argument and 9 lifecycle/path cases, audio
policy/corruption/invalid-installer fixtures. Physical WP method still unconfirmed.

Native run 46694318643 on cea4ba3 built the full image and cleaned its mounts;
structural validation rejected cgpt's uppercase GUID rendering against a lowercase
string. A non-privileged sparse-file GPT regression confirms the exact GUID and
layout; validation now compares canonical casing without changing its type check.
Run 46695489334 was cancelled before repeating that known failure. No successful
candidate artefact yet; source image occupied 2.5/3.1 GiB root and 104/504 MiB boot.

Run 46695789052 on e684c76 passed GPT and both filesystem checks, then correctly
stopped at read-only mounting: the runner's new kernel removed standalone
nologreplay. Btrfs documents its replacement as rescue=nologreplay (since 5.9,
standalone removed in 6.16); the shared read-only mount helper now uses that form,
with a command regression. Do not remove no-replay protection to make it mount.

Embedded-DTB inspection of the verified upstream archive revealed Magneton uses
google,steelix-sku393216 through 393221, confirmed against torvalds/linux v6.18
Magneton DTS files. Generic Steelix is not sufficient. A shared board helper now
drives doctor/installer/FIT inspection, with six positive and four negative cases.
All three actual embedded Magneton DTBs and the upstream developer-key signature
were verified unprivileged. The full validator uses this inspector and requires
the audio block policy in both rootfs and initramfs. Local amd64 and emulated
ARM64 development-container make test passed; native install is still pending.

Compatibility review found non-Corsola GRUB, BPI and Orbsmart hooks still used
loop0 after the shared allocator changed. They now receive LOOP_DEVICE; mocked
GRUB/header tests verify loop17 and failure before writes when unset. Tiny retains
its legacy fixed allocation and explicitly supplies that value to its shared
hooks; it is not the supported Magneton build path. Other boards were not built
or boot-tested. Preflight now checks ARM64 MIDR sysfs, since Docker's emulation
can present ARM64 uname/cpuinfo on x86; this was reproduced locally and the new
check rejects it without disk access. Native ARM64 CI tests that sysfs interface.

1. Follow [the build audit and regression queue](docs/MAGNETON-BUILD-AUDIT.md): full pipeline source map and upstream investigation are recorded; do not repeat them without changed evidence.
2. Obtain an isolated native ARM64 Debian VM; address loop ownership/locking, errors and cleanup, cache/download integrity, and audit installed velvet-tools device selection before a build. Tier 2 does not need physical Magneton hardware.
3. Resolve the audio default mismatch, then produce an isolated baseline build and image inspection tooling; capture provenance and package manifest.
4. Boot upstream removable media on the actual device and collect a reviewed hardware report; only then customise and test. Physical gates remain pending.

## Phase 1 verification (2026-12-01)

- Starting source: `ed4971414552a3ba96c0abe456f3b3b4bdbed0e7`; candidate is the uncommitted worktree on magneton-testing. No commit/push performed.
- Environment: Windows host, Debian 13.5 x86_64 WSL for safe checks only. Native ARM64 disposable build VM unavailable; no privileged build stages run.
- Baseline: `make test` passed (23 parsed shell scripts and diagnostic smoke assertions). WSL lacked make; Debian make 4.4.1-2 was downloaded with apt and extracted unprivileged to `/home/dave/.cache/imagebuilder-tools`; no system package installation needed. Invoke `/home/dave/.cache/imagebuilder-tools/usr/bin/make` or add its directory to PATH.
- Regression before fix: `bash tests/args-check.sh` failed because empty target architecture with inherited POSSIBLE_TARGET_HOST returned 0 instead of 1. Extended cases also exposed incorrect &&/|| grouping admitting i686/jammy.
- Candidate: `make test` passed (24 parsed shell scripts, diagnostic assertions, 18 argument cases). `shellcheck -x tools/check.sh tools/magneton-doctor.sh tests/doctor-smoke.sh tests/args-check.sh scripts/args-and-arch-check-functions.sh` passed. Shared guard preserves supported native and 32-on-64 combinations; rejects unknown/empty architecture and unsupported i686 Ubuntu.
- Highest verification: Tier 1 argument logic only. No image, image SHA256, installed kernel/Mesa versions, baseline image comparison, physical test or candidate remote CI result exists. No readiness claim for build/boot/install.
- AI assistance: Codex; exact runtime model identity not supplied. Role: upstream research, source audit, narrow guard fix, tests and documentation.

## Open questions
Exact firmware write protection and persistence procedure, eMMC identity, baseline Mesa renderer, video decoding, suspend, audio safety, and the installer version/rollback contract remain unverified. Record answers in the relevant docs or hardware matrix, not as assumptions.
