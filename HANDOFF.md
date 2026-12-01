# Engineering handoff

Durable findings and verified next steps. Build/audit history is linked rather
than repeated here.

## Current candidate

- [Candidate evidence, hashes and download](docs/CANDIDATE-2026-12-01.md): source
  `6baefea27d8dabce7dbff153df9f6f8658fdd327`, successful native ARM64 run
  [46697595596](https://github.com/macg4dave/imagebuilder/actions/runs/46697595596).
  Artifact expires 2026-12-08 at 17:04 UTC; no public release published.
- Actual automated candidate/virtual-installation checks passed. The owner now reports external USB SSD and internal eMMC Debian boots,
  with installation requiring retries and a reboot. Installer reliability,
  acceleration, recovery and update/rollback remain unverified. Do not declare a daily-driver image or approve internal wiping yet.
- Debian 13 Trixie ARM64, upstream kernel 6.18.34-stb-cbm+, Mesa
  25.0.7-2+deb13u1, MediaTek firmware 20250410-2, Velvet tools 0.9.6; 1470
  installed packages recorded. XFCE retained; audio/PanVK/power workarounds off.
- First login linux/changeme forces password change. The initial external root
  has limited space; the internal installer creates a root occupying remaining
  target space. No automatic physical resize or firmware change is performed.

## Authoritative tools and discoveries

- [Development instructions](docs/DEVELOPMENT.md), [installation gate](docs/MAGNETON-INSTALL.md),
  [tests](TESTING.md), [historical source audit](docs/MAGNETON-BUILD-AUDIT.md).
- Full shared pipeline uses configurable IB_BASE paths, source-keyed completed
  cache, persistent signed apt archives and digest-verified kernel download.
  Native construction requires a disposable VM. Local Docker development is
  unprivileged; privileged Docker is used only inside the fresh hosted VM.
- scripts/build-runtime.sh owns dynamic loops, successful mounts and created
  device nodes; EXIT/INT/TERM cleanup unwinds only those resources. Failed
  unmounts prevent detach. SIGKILL/power loss requires VM disposal.
- Container /dev does not receive newly partitioned loop nodes: derive and verify
  them through sysfs after partition scanning. Do not mask this with sleeps.
- Read-only Btrfs uses rescue=nologreplay. The standalone option was removed in
  kernel 6.16; do not remove no-replay protection to bypass a mount error.
- Magneton uses google,steelix-sku393216 through 393221 in upstream Linux DTS.
  scripts/board-functions.sh is the single identification policy; generic Steelix
  is insufficient. All three embedded Magneton DTBs are inspected inside the FIT.
- Kernel packing uses pinned Velvet tools with NO_FLASH=1 and an explicit target
  PARTUUID. Shared helpers write and compare both slots; no inferred vtflash
  target. Populated slots do not establish working update fallback.
- Upstream vtinstall's regex matching, ignored rsync errors and label-only fstab
  rewriting were unsuitable. The downstream installer reuses layout/kernel
  helpers, checks whole unmounted MMC target/root/boot/holders, requires exact
  erase phrase, copies without ignoring failures and creates fresh identities.
  It passed a throwaway 6 GiB install plus independent image validation.
- Source UCM paths contradicted upstream's disabled-audio README. Candidate policy
  disables both codec variants and blocks the archive's actual snd_sof_mt8186
  module; rootfs and initramfs policy checks passed. Physical audio stays pending.
- Non-Corsola GRUB/BPI/Orbsmart hooks now consume LOOP_DEVICE. Mocked tests
  exercise loop17 and missing-target rejection. Other boards were not built or
  booted. Tiny retains legacy allocation and is outside the Magneton driver.
- QEMU/Buildx development builds/tests passed on Docker Desktop. Emulated uname
  and cpuinfo are not native-kernel proof; MIDR sysfs rejects that case. Native
  ARM64 CI confirmed the interface at 0bbdcd7.

## Verification and provenance

- Foundation work starts at ed49714; audited/guarded baseline committed as
  83200ba. main and magneton were not modified. All task changes are committed
  and pushed to magneton-testing with AI disclosure.
- Native candidate gate passed on exact source 6baefea. Follow-up compatibility
  checks passed in [46698677992](https://github.com/macg4dave/imagebuilder/actions/runs/46698677992)
  on 0bbdcd7, including amd64/ARM64 Docker, actual sparse-file GPT tests and native
  MIDR identity. These follow-ups do not change the published candidate identity.
- [Published upstream comparison 46706333118](https://github.com/macg4dave/imagebuilder/actions/runs/46706333118)
  passed on 65f85d5 in a second fresh native VM. It downloaded/decompressed the
  candidate and confirmed its original raw SHA256. Pinned upstream release
  251115-01 has matching GPT boundaries and valid filesystems/signed FIT with
  all three Magneton DTBs. Kernel 6.12.50 vs 6.18.34, tools 0.9.3 vs pinned
  0.9.6, Mesa security update and complete package differences are recorded.
  The upstream reference lacks the two `.off` directory paths checked; other
  possible disable mechanisms were not inferred. Candidate policy explicitly
  disables them. These observations do not establish physical audio behaviour.
- Safe local suite includes shell syntax, diagnostic schema, 24 argument cases,
  10 lifecycle/path/mount cases, audio/corruption/invalid-installer fixtures,
  six positive/four negative board cases and non-Corsola hook mocks.
- Complete Windows candidate download now passed: GitHub ZIP digest, compressed
  SHA256 and raw SHA256 match the original publication. Both files and all
  manifests/reports are in ignored build/images/github-46697595596/. Raw file
  is 4,081,057,792 bytes; compressed file 2,044,108,288 bytes. Candidate record
  contains exact hashes and source identity. No physical write was performed.
- The maintained downloader resumes the original partial with ordered parallel
  ranges, verifies/reuses an existing matching candidate and discovers latest
  successful unexpired candidates. Seven range tests and six offline Windows
  extraction/digest tests passed. One resumed transport failed at 1,312 MiB;
  completed bytes were retained and an explicit fresh-URL invocation completed.

## Next work

1. Preserve the verified local candidate and follow the removable-media/recovery
   guide. Owner has hardware; this environment has no connected hardware session.
2. Obtain actual board/SKU, firmware/security-chip, recovery/persistent boot and
   eMMC diagnostics. Establish the exact Magneton WP procedure before any
   firmware write or internal-erasure approval. Do not assume battery removal.
3. Record known-good upstream versus candidate physical baseline in HARDWARE.md,
   including real renderer, networking, cold boot and reboot. No physical result
   is established by the current automated gates.
4. Only after exact-target approval, test physical internal installation and
   recovery; then kernel update/rollback. Continue graphics/video/suspend work
   using measured observations, without enabling speakers or experimental tweaks.
5. Software upstream image comparison passed; physical baseline and reproducibility
   remain outstanding. Live apt inputs and source/host manifests are recorded
   rather than claimed immutable. Preserve disposable VM construction boundaries.

AI assistance: Codex; exact runtime model identity unavailable. Role: source
research, implementation, tests, workflow operation and documentation.

## Local workflow work in progress

Full QEMU ARM64 guest boot passed on Windows/Docker Desktop (aarch64, MIDR
0x00000000000f0510). No architecture/isolation check was weakened. The local
candidate download and decompression passed; the local construction remains in
progress until final hashes and validation evidence are recorded. See DEVELOPMENT.md.

## Physical feedback and installer fixes in progress

Owner reports external USB M.2 SSD boot, eMMC installation (after repeated attempts
and a reboot) and native internal Debian boot. HARDWARE.md records this as
user-reported evidence; no untested hardware feature is marked working. The old
installer was mode 100644 in Git and packaging used cp without chmod. Disk-holder
checks missed individual partitions; multiple intermediate table edits had no
udev synchronisation or kernel-versus-GPT geometry assertion.

The first local QEMU image build on b1f6af1 populated the cache and assembled the
root but failed after fdisk: a partition sysfs dev entry disappeared during node
discovery. The failure/root/logs are retained in the VM, not published as a good
image. This independently reproduces a table/event race, not the owner's exact
warning. Revised shared Corsola layout, checks, command packaging and virtual-disk
regressions are under test. Do not reinstall the owner's working device.

## Magneton-only installer migration ? 2026-12-01

Owner direction supersedes multi-target preservation. Stage 1 removes unrelated
active systems and their exclusive GRUB/header-hook test, narrows the shared build
and cache argument policy to aarch64/trixie, and replaces product rules/roadmap.
The large deletion is intentional: whole unsupported target trees are removed,
without restructuring the retained shared pipeline. `main` is unchanged.

Dependency review: Corsola get-files uses its own kernel.lock; postinstall uses
shared scripts/tools and its own GPT recipe. Retained Corsola UCM symlinks point
inside its own tree. The rootfs layers still use files/extra-files,
files/extra-files-aarch64 and files/extra-files-trixie. Preserve these and all
shared scripts until their legacy policy is replaced. Archive, tiny scripts and
unreachable release branches still need a separate cleanup; stage 1 is not the
whole architecture migration. Root licensing/attribution is retained; deleted
files remain in Git history and the original upstream reference.

Validation: Docker Desktop Linux amd64, existing magneton-dev:trixie image
sha256:e9a0cda0da52395619e2f412c82e461e66eaf20768b1adfc5d5f47f8741478b2.
`docker compose run --rm dev make test` passed: 43 shell parses, local doc links,
36 argument/cache cases, 10 lifecycle cases, doctor/audio/corruption/installer
fixtures, six positive/four negative board cases, seven artifact-report tests and
five image-manager tests. This is Tier 1 only. No candidate image was built and
no disk/firmware operation was performed. Existing candidate hashes and physical
reports do not validate this new source.

Upstream check: open upstream issues/PRs and downstream PRs inspected with gh;
downstream issues are disabled. Upstream #447 concerns the legacy rename helper;
#434 mentions IPv6 being disabled in the boot command line, but another Steelix
board's workaround is not a Magneton diagnosis. Do not adopt its experimental
Vulkan or power changes. Debian packages partman-cros 13,
depthcharge-tools-installer 12 and depthcharge-tools 0.6.2-2 are the first reuse
candidates. Downloaded source was inspected, not executed. Sources:
https://packages.debian.org/trixie/partman-cros and
https://packages.debian.org/trixie/debian-installer/depthcharge-tools-installer.
No tested d-i Magneton image exists yet; retain the current working installation.

## Official Debian Installer acquisition prototype ? 2026-12-01

Implemented `python tools/images.py installer` / `make installer-download` in the
existing image manager, with a versioned checksum lock. Real acquisition completed
on Windows and verified both compressed and raw pins; it reuses neither legacy
rootfs layers nor credentials. Four new offline tests cover verified acquisition
and reuse, corrupt metadata/archive/raw pins and size, network failure and insecure
redirects (nine image-manager tests total). See
[DEBIAN-INSTALLER.md](docs/DEBIAN-INSTALLER.md) for source identities, exact hashes,
authentication and gates. The existing unprivileged packed-kernel inspector passed
on the official kernel slot: signature, ARM64 FIT and all three Magneton DTBs.

Official kernel/initrd reached the d-i main menu under QEMU ARM64, no disks or
network attached, in the existing VM tools container. timeout 60 ended that smoke
with exit 124 after the menu appeared. This verifies generic emulated userspace
startup only. No full installation, graphical UI, Depthcharge firmware boot,
audio safety, kernel lifecycle or physical Magneton behaviour has been verified.
The pinned netboot image already exists upstream; prefer adapting it to writing
an image builder or installer frontend. Audio safety and target kernel lifecycle
are explicit stop gates before physical testing, not inferred from a menu boot.

Next independent work: remove archived/tiny-only paths; inspect Debian's versioned
board database and partman guided recipes; reproduce full installs on throwaway
virtual disks. Keep the working internal installation and IHAVEABACKUP legacy
path. No physical operation is authorised by this software migration request.

## Archived and tiny-only cleanup ? 2026-12-01

Removed archive/ hardware trees and the seven tiny-only shell entry points.
Dependency search found no retained Make/Actions/tools/test callers; tiny scripts
called only their own tiny guard/cache/chroot stages. No Corsola input or shared
runtime/helper was removed. The unsupported archived targets and their embedded
notices remain recoverable in main/upstream and Git history; root licence and
retained component notices remain unchanged. The large deletion contains complete
unrelated legacy trees, not a rewrite of active installation code.

This supersedes the archived/tiny cleanup TODO above. Still pending: simplify
unreachable distro/architecture branches and overlays in the legacy full builder
once its replacement and safety/rollback gates are established. Do not delete
shared files/extra-files indiscriminately: legacy image tests and kernel packaging
still depend on them. No legacy rootfs policy is applied to the official d-i image.

Cleanup validation: `docker compose run --rm dev make test` and focused ShellCheck
passed; 36 shell scripts parsed, 36 argument/cache cases, 10 lifecycle cases,
seven artifact-report and nine image-manager tests plus retained policy/doctor/board
fixtures. Tier 1 only; no full image rebuild or completed d-i install.

Final source review: all 881 removed paths are unrelated systems/archive trees,
tiny-only scripts or the removed exclusive hook test; no retained Corsola file
was deleted. The new argument test was run against guards from 6ebd4e1 and failed
on accepted armv7l as expected, then passed against the candidate guards. Six
offline PowerShell download tests passed. At 7a1cb62 the working tree was clean
and pushed; Actions run 46749136031 had passed static and Windows checks, with
container jobs still running at inspection. No native image build was triggered.
Debian's exact depthcharge-tools 0.6.2-2 board database includes Magneton; see the
prototype record for the remaining distinction between detection and validation.

## TillyOS repository cleanup ? 2026-12-01

Owner requested cleanup first and named the project TillyOS, then explicitly
selected rename of the existing GitHub repository. GitHub is now
macg4dave/TillyOS; origin was updated and upstream remains velvet-os/imagebuilder.
main remains the original upstream reference. Active workflow repository guards,
candidate-download defaults, README, roadmap and development instructions use the
new name; historical source/run links retain their original identity.

Removed unsupported distro/architecture rootfs layers and source lists, the
unused aarch64 Mali helper, optional app/third-party repository installers,
unrelated Xorg sample configurations, orphaned offline/setup/Orbsmart helpers,
unused version pins, misleading sample config, multi-device issue template and
superseded upstream TODO lists. Reduced cache/chroot scripts to their supported
Debian 13 ARM64 branches; removed unused GRUB/UEFI/legacy-board image paths and
the uncalled legacy slot helper. Existing shared target validation remains
authoritative. No new account frontend or build pipeline was introduced.

Retained by dependency: the Debian 13 source list and active shared/trixie layers,
four Corsola-selected Xorg samples, pinned kernel and boot-tools/APT provenance,
Depthcharge layout/packing, audio restrictions, installer/diagnostics, Docker/VM,
Actions, checksums/manifests, regression tests, historical evidence and licence.
Legacy active account/desktop/package policy remains until d-i can replace it;
this cleanup does not claim standard-account/keyring/IPv6 migration is complete.
Internal command, artifact, container and data-directory names are preserved for
compatibility with installed systems and existing caches.

Validation baseline: 927dea2. On Windows/Docker Desktop Linux amd64, safe
`docker compose run --rm dev make test` passed (32 shell parses, 36 argument/cache
cases, 10 lifecycle cases, doctor/audio/installer/board fixtures, seven artifact
and nine image-manager tests). Focused ShellCheck and six offline PowerShell
artifact cases passed. Both retained chroot stages were run with every mutating
command mocked; their exact command/argument traces matched 927dea2. Comparison
script is retained under ignored build/cleanup/compare-chroot.sh. No physical
device operation occurred. Full rebuilt-image verification is recorded separately;
these local checks establish Tier 1 only.

Open downstream/upstream PRs and relevant upstream cleanup issues were checked;
no applicable cleanup patch was found. The downstream issue tracker remains
disabled. Deletion review is scoped to unused inputs/helpers; historical audit
references describe their old source identity and are not instructions to use
removed setup commands.

### Cleanup verification outcome

Implementation: e20157fbcde63e6e304a1633ad032b33999cf301; native activation/source:
be7b5c2976405716e7dcc4a69703b0b0c56a64d2. Scope: 164 changed files,
137 inserted / 3,555 deleted lines. Origin rename preserved the earlier candidate
run 46697595596 and its source identity; the old candidate remains separate.

[Safe CI 46751802172](https://github.com/macg4dave/TillyOS/actions/runs/46751802172)
passed, including Windows artifact checks, focused static checks and amd64/native
ARM64 development-container tests. Native ARM64
[image attempt 46751802139](https://github.com/macg4dave/TillyOS/actions/runs/46751802139)
passed architecture/virtual mount preflight, then FAILED in
`tests/installer-disks.sh`: `Target is open by process 48: /dev/loop0`.
No candidate image, image SHA256 or new package manifest was produced. This is
not a completed Tier 2 check; do not reuse old image hashes as evidence for it.

Independently reproduced in the existing full-system ARM64 QEMU VM, which exposes
only its virtual 64 GiB guest disk and cloud-init seed, no physical disks:

- Baseline 927dea2ae921bee32d16fa044cb609c830611140: test exit 1,
  `Target is open by process 1453: /dev/loop0`.
- Cleanup be7b5c2976405716e7dcc4a69703b0b0c56a64d2: test exit 1,
  `Target is open by process 1475: /dev/loop0`.

Exact guest command per checkout:
`IMAGEBUILDER_ISOLATED_VM=1 IB_BASE=<private-test-directory> bash tests/installer-disks.sh`.
Checkout and temporary data were isolated under
`/compile/cleanup-verification.DA0O8d`; both logs remain there. Host driver:
ignored `build/cleanup/reproduce-guard.sh`. Both tests stopped before GPT writes.
No check was bypassed or counted as a pass. The identical open-device guard code
was retained through cleanup; this is a reproduced pre-existing verification
blocker requiring a separate diagnosed fix. Investigate the reported process and
inherited lock descriptors before changing the guard; do not ignore external
openers, weaken holder/mount assertions or retry blindly. Physical tests NOT RUN.

Cleanup source is reviewed and Tier 1 passes. Image verification remains
incomplete until that blocker is fixed and the full disposable-VM gate passes.
AI assistance: Codex; exact runtime model unavailable; source/dependency review,
cleanup, rename, test execution and evidence recording.

## First d-i media adapter — 2026-12-01

Owner explicitly authorised implementation, native ARM64 Actions, logical source
commits and pushes on magneton-testing; no physical device operations. Existing
main and the working internal installation are preserved. Relevant downstream
and upstream open PRs and installer/depthcharge issues were checked with gh;
downstream issues remain disabled. No applicable existing patch was found.

Construction reuses the pinned official Debian Depthcharge kernel/initrd and
matching udebs instead of mixing the legacy custom kernel with Debian modules.
The narrow overlay supplies pinned Debian MediaTek firmware, the existing audio
restriction, standard partman-cros recipe and a fail-closed boot-medium hook.
Debian base-installer 1.226 calls post-base hooks before target kernel installation;
partman-base 237 aborts initialization on a failing init hook. Both callers were
read from Debian's published sources. Firmware copyright is retained in media.
No upstream source or separate installer frontend was copied.

Reviewable stages: adapter/policy, independent validator and regression tests,
then explicit native-run activation. The first source change exceeds the usual
400-line review signal because independent validation/failure fixtures accompany
the new packaging path; it does not rewrite the legacy pipeline. Source review
caught usrmerge alias replacement: the overlay uses usr/lib and verifies Debian's
lib/bin/sbin symlinks. Standard cpio appends the overlay while preserving device
nodes; the public developer-key signature and every FIT hash are checked.

Windows/Docker Desktop amd64: `docker compose run --rm -T dev make test` passed
(35 shell parses; retained argument/lifecycle/board/policy cases; 7 artifact,
9 image-manager and 10 new installer-media Python tests). Focused ShellCheck
passed, including both new installer hooks. This is Tier 1; media construction,
QEMU install/update evidence and native-run status must be recorded separately.
The legacy loop-opener blocker is unchanged and is not bypassed by this new
file-only adapter. No physical test or firmware/storage operation was performed.

AI assistance: Codex; exact runtime model unavailable; implementation, source
research, review, test execution and evidence recording. Readiness: experimental;
no physical Magneton installation or update/rollback acceptance claimed.

### First construction and diagnosed partitioner stop

Native source 19b3ee370711b77d5c325224479f896897ec8f84 passed
[development checks](https://github.com/macg4dave/TillyOS/actions/runs/46757341146)
and [installer construction/smoke](https://github.com/macg4dave/TillyOS/actions/runs/46757341255).
Structural checks counted 1,282 matched modules, 126 FIT hashes and all three
Magneton DTBs. Local construction and the 90-second diskless QEMU smoke also
passed. These establish packaging and generic userspace startup, not installation.
This first artifact is superseded by the safety corrections below; do not use it
as the physical-test candidate.

The disposable full-install attempt returned to main-menu at partman. The guard
correctly refused an unidentified medium, but its lookup failed on uppercase
kern_guid values. Reproduced independently on an owned loop disk in the existing
ARM64 build VM: cgpt's uppercase UUID returned blkid status 2; the same lowercase
UUID matched the partition. The new offline uppercase fixture FAILED before the
fix and passed after normalization. In QEMU d-i, tracing the original hook failed
the same lookup; applying the exact corrected hook in installer RAM resolved
/dev/vda1, protected vda and both partitions, and verified read-only=1. That live
diagnostic is not a fresh final-image installation test. No physical disk was
exposed; both virtual media/destination are regular files in the VM volume.

The new standard Debian target does not inherit the legacy disabled UCM tree.
Strengthened its restriction to block the modular snd core as well as the legacy
SOF driver, in signed installer parameters and target modprobe configuration.
Validation checks the signed parameters and rejects protected built-in drivers.
All audio stays unavailable pending physical safety validation. Host tool package
versions are now included with the d-i udeb and source manifests.

### Excluding the protected medium from partman

Corrected source 2ab3d3721f8833e55799b50b81047705d48d85e1 passed native
[construction/smoke](https://github.com/macg4dave/TillyOS/actions/runs/46759148973)
and [safe checks](https://github.com/macg4dave/TillyOS/actions/runs/46759148948).
The diagnostic QEMU install then exposed partman-cros marking the original
medium changed and commit.d/30parted attempting COMMIT on vda, although vdb was
the selected destination. The kernel refused the write (`Operation not permitted
during write on /dev/vda`); protection was not disabled. Running parted_devices
still listed vda while blockdev --getro reported 1. Inspecting partman-base 237
showed commit iterates its device-state directories and CLOSE discards a device
object without writing it. Added a hook immediately after 30parted to CLOSE and
remove only the positively identified medium's state, before 50cros modifies it.
Eleven offline tests cover its exact target, readonly and mismatch paths as well
as earlier regressions. A fresh image/full-install test remains required; manually
cancelling that old image's commit error is not an unattended-install pass.
