# Corsola build audit and isolated VM procedure

Historical baseline audit. Subsequent implementation and execution status lives
in [development instructions](DEVELOPMENT.md) and HANDOFF.md. Findings below
describe the starting source unless explicitly marked implemented; do not use the
old stop list as a claim about a newer tested candidate.

Source audit: 2026-12-01, branch `magneton-testing`, starting commit
`ed4971414552a3ba96c0abe456f3b3b4bdbed0e7`. Local upstream reference:
`9c5ef93d468de17dc4207126b75871bbfe9d51fc`. This is source evidence,
not an image-build or hardware result. Tiny/offline variants are outside the
selected baseline path; do not assume fixes to the full pipeline cover them.

## Upstream investigation

Read the [upstream build guide](https://velvet-os.github.io/using-the-imagebuilder-framework.html),
the Corsola README, and current upstream argument guard and image builder through
the connected GitHub tools. The guide confirms native architecture and fixed
paths, but its Chromebook kernel-copy example predates the current ARM64
`velvet-tools` path. Follow the actual sources when they differ.

Searched open issues for build/cache/loop/Corsola and listed open PRs in both
`velvet-os/imagebuilder` and `macg4dave/imagebuilder` before changing code.
No downstream open issues/PRs were returned. No open PR solving cache integrity,
loop ownership or cleanup was returned; this is a search result, not proof that
no solution exists elsewhere. Relevant results:

- [PR 170](https://github.com/velvet-os/imagebuilder/pull/170): missing fdisk in WSL;
  include fdisk in VM dependencies, rather than copying an incomplete setup.
- [Issue 5](https://github.com/velvet-os/imagebuilder/issues/5): older alternative
  build framework/cache proposal; no reason to replace the shared pipeline.
- [Issue 231](https://github.com/velvet-os/imagebuilder/issues/231): historical
  Bookworm bootstrap failure; current trixie branch does not use that key path.
- [Issue 228](https://github.com/velvet-os/imagebuilder/issues/228): Magneton reports,
  not local validation. [Issue 381](https://github.com/velvet-os/imagebuilder/issues/381)
  tracks Wayland login failures; preserve XFCE for the baseline.
- [Issue 388](https://github.com/velvet-os/imagebuilder/issues/388): unresolved audio
  noise. The README says audio is disabled, but this checkout contains active
  `sof-mt8186_rt10` and `rt56` directories and conf.d symlinks, with no `.off`
  rename in the traced pipeline. **Audio-disabled defaults are not established
  for a newly built image.** Resolve and inspect the resulting rootfs before boot.

The configured [6.18.34-stb-cbm+ release](https://github.com/hexdump0815/linux-mainline-mediatek-mt81xx-kernel/releases/tag/6.18.34-stb-cbm%2B)
exists. Its notes explicitly describe a reuploaded archive: a versioned URL is
not an immutable content pin. Asset bytes/digest and signatures were not verified.
No kernel, Mesa, audio, suspend or Vulkan workaround is adopted by this audit.

## Inputs, dependencies and side effects

All three full entry points change to the repository root and source
`scripts/args-and-arch-check-functions.sh`. Arguments are
`chromebook_corsola aarch64 trixie`. Architecture is the uname spelling;
debootstrap translates aarch64 to arm64. Run from a Linux clone preserving
executable bits and symlinks, not a Windows checkout copied into the VM.

| Stage / caller | Inputs and dependencies | Writes and lifetime |
| --- | --- | --- |
| `scripts/prepare.sh` (manual setup) | apt/network; debootstrap, btrfs-progs, cgpt, vboot-kernel-utils | Installs VM host packages; not a complete dependency installer; no fail-fast setting. |
| `scripts/get-files.sh` | shared guard, versions.conf, Corsola get-files hook; wget, CA certificates, tar | `/compile/local/imagebuilder-download`; creates system/arch/release metadata before download; reuses matching metadata without checking completeness. |
| Corsola `get-files.sh` (sourced) | versioned GitHub archive `6.18.34-stb-cbm%2B.tar.gz` | Downloads kernel archive; extracts boot, moves kpart to boot dd artifact, removes extraction directory. No checksum, signature or archive path validation. |
| `scripts/create-fs-cache.sh` (called by create-fs) | arch/release, optional executable `scripts/imagebuilder.conf`, debootstrap, Debian archive keyring; chroot stage 01 | `/compile/local/imagebuilder-aarch64-trixie-cache`; binds dev/dev/pts, mounts sys/proc; copies resolver. Directory existence alone means reusable. |
| `scripts/create-chroot-stage-01.sh` (in cache chroot) | trixie apt sources, apt, tasksel; Debian XFCE, Mesa, PipeWire, firmware incl. MediaTek | Installs/updates generic rootfs packages; no set -e; later success can hide failed apt commands. |
| `scripts/create-fs.sh` | cache, download metadata, config, kernel tar, shared + architecture + release + board overlays, stage 02, postinstall | `/compile/local/imagebuilder-root`; rsync preserving ownership/xattrs; binds dev/dev/pts and mounts sys/proc. Extracts kernel, overlays trusted repo files, configures user/services, builds initramfs. |
| `scripts/create-chroot-stage-02.sh` (in root chroot) | release and DEFAULT_USERNAME (default linux) | Creates default account, enables SSH, disables automatic apt updates; use only isolated VM networking and change default password before normal use. |
| Corsola `postinstall.sh` (host shell with cwd rootfs) | samples in rootfs | Copies modesetting, swapped DRI nodes, monitor, touchpad config. rc-local additions are appended separately; suspend workaround remains commented. |
| `scripts/create-image.sh` | rootfs, downloads, partition mapping, gpt fdisk input, config; util-linux, gdisk, parted, e2fsprogs, btrfs-progs, lz4, rsync | Creates image in `/compile/local/imagebuilder-diskimage`, fixed mountpoint `/tmp/imagebuilder-mnt`, fixed `/dev/loop0`; partitions, formats, mounts, copies rootfs; binds dev/dev/pts/run, mounts sys/proc for chroot. |
| ARM64 Chromebook image finalization | target apt repository, `velvet-tools`, vtbuild/vtflash | Installs tools from live Velvet apt repo in rootfs; rebuilds and flashes Depthcharge kernel inside VM loop image. Actual tool version and device selection require separate audit before execution. |

`scripts/versions.conf` pins a generic-tree revision but the selected full
Corsola downloader does not use it. Debian suites and the Velvet repository are
live inputs, not snapshots. The latter is added by `files/extra-files`, with a
repository key and apt preference; capture exact packages and repository metadata.
`imagebuilder.conf.sample` sets LOGINUSERNAME, whereas create-fs reads
DEFAULT_USERNAME: do not assume copying the sample changes the account name.

## Layout, failure and cache findings

- Corsola sets CROSPARTS=true, ext4 boot partition 3, Btrfs root partition 4.
  Image defaults to 3892 MiB. KernelA starts at sector 8192, KernelB at 270336,
  each 262144 sectors (128 MiB at 512 bytes/sector). A has S=1/T=2/P=10;
  B has S=0/T=2/P=5. Two slots do not prove working updates or fallback.
- fdisk input creates a 512 MiB boot partition and remaining root partition.
  Image builder uses `bootpart`/`rootpart` labels and a 512 MiB swap file.
  Label collisions are possible when multiple images are attached. PARTUUID_ROOT
  substitutions apply to selected other boot paths; do not infer Corsola's
  vtbuild cmdline from those branches. Inspect packed kernel and root metadata.
- No loop ownership check or lock exists. Failed losetup can be followed by
  sgdisk, cgpt, fdisk and mkfs against an already occupied loop0. This is a
  build safety blocker, not just a missing dependency.
- create-fs/cache/image have no general fail-fast or EXIT/INT/TERM cleanup.
  Success messages are not evidence of success. create-fs only rejects cache
  exit status exactly 1; stage scripts can mask failures with later successes.
  Multi-command unmounts and final detach occur only on the ordinary path.
- Existing root and mountpoint checks help but do not validate nested mounts,
  symlinks, concurrent invocations, available space or source identity.
  create-image does not match root/download identity to requested arguments.
- Download metadata is written before completion; download set -e starts late,
  and extraction subshell's final rm can mask tar/mv failure. Offline mode copies
  name-matching files without validating release or content. Never reuse a
  failed cache/download/rootfs or delete a tree while it may contain mounts.
- Shared host guard now rejects empty/unknown architecture even if
  POSSIBLE_TARGET_HOST is inherited, quotes comparisons, and handles uname
  failure. Its old chained &&/|| expression also admitted i686/jammy; grouped
  release checking fixes that. System/release allowlists and board compatibility
  are still incomplete across stages; cache has a separate guard. Tiny variants
  retain independent logic. Do not expand this fix into an untested refactor.

## Native ARM64 VM procedure (execution pending)

1. Provision a disposable Debian 13 ARM64 VM, booted with an aarch64 kernel,
   using only virtual disks. No raw disks, USB storage passthrough, host /dev,
   private shared folders, Docker socket or privileged container. Use an ext4
   VM workspace initially; snapshot the clean VM. Allow sufficient virtual disk
   space for cache, expanded root, image and logs (32 GiB is an upstream starting
   point, not a measured local requirement). Verify isolation in hypervisor config;
   a guest script cannot prove absence of host disk passthrough.
2. Clone this fork to `/compile/local/imagebuilder`, select magneton-testing,
   record exact HEAD, diff and source hashes. Run `make test` unprivileged.
   Inspect scripts/imagebuilder.conf if present; it is executable shell, not data.
3. Use Debian packages for the host tool inventory: bash, coreutils, findutils,
   grep, sed, gawk, git, make, ca-certificates, wget, tar, gzip, debootstrap,
   debian-archive-keyring, btrfs-progs, vboot-kernel-utils, cgpt, rsync,
   util-linux, fdisk, gdisk, parted, e2fsprogs, lz4, kmod. Reconcile command
   availability with actual sources, including tools called by vtbuild/vtflash;
   record package versions. prepare.sh alone is insufficient. Do not install
   unrelated kernel-development tools merely because upstream's broad buildtools
   helper includes them.
4. Before each privileged stage, inspect `uname -m`, `lsblk`, `findmnt` and
   `losetup --list`. Confirm loop0 is unbound (and exists), no stale build mounts
   and no competing build. Start with absent output/cache/download directories;
   later stages must have only the prerequisites from the preceding successful
   stages, with no existing mountpoint or output image.
   Confirm every effective path and the backing VM disk. Prefer a fresh snapshot
   over automated recursive deletion. Record available disk space.
5. **Stop before privileged execution at this revision.** Resolve loop ownership,
   error propagation/cleanup, download verification, audio-default mismatch and
   vtflash target selection with tests below. Do not treat preflight observation
   alone as protection against a race or a later failed attach.
6. Once those blockers pass Tier 2 review, use the existing stages in order:
   `bash scripts/get-files.sh chromebook_corsola aarch64 trixie`,
   `bash scripts/create-fs.sh chromebook_corsola aarch64 trixie`, then
   `bash scripts/create-image.sh chromebook_corsola aarch64 trixie`, with root
   only inside the isolated VM. create-fs calls create-fs-cache as necessary;
   do not run chroot stages directly on the host. Capture each stage's full log
   and exit status; if piping to tee, use pipefail. Stop and inspect after each
   failure, never proceed on a success message alone.
7. On failure, record mount/loop ownership and preserve logs, then revert or
   discard the VM. Do not blindly detach loop0 or recursively remove mount trees.
   On success, require no remaining build mounts/loop attachments; validate GPT,
   filesystems, both kernel slots, packed kernel/DTBs/cmdline, root identity,
   audio-disabled state, package manifest (including Mesa and velvet-tools),
   archive and image SHA256. Compare the known upstream baseline and candidate
   with equivalent inputs. No image validator currently supplies this evidence.

## Regression queue and reviewable changes

| Order | Case and expected result | Verification |
| --- | --- | --- |
| 1 (implemented) | Empty/unknown/whitespace architecture with inherited host hint rejected; valid native and supported 32-on-64 accepted; mismatch and i686 Ubuntu rejected | `tests/args-check.sh`: 18 safe cases, included in make test; empty arch failed on baseline before fix |
| 2 | Shared argument allowlists/board checks and cache guard agree; invalid inputs stop before any writes | Stubbed command tests, then VM integration; retain legacy supported targets |
| 3 | Busy loop0, failed attach, concurrent builder: no partition/format command issued | Disposable VM with throwaway image already bound; assert original bytes unchanged; lock/ownership lifecycle tests |
| 4 | Fail each bind/mount, rsync, apt, chroot, vtbuild and vtflash; interrupt midway | Nonzero status, no false completion, unwind only resources owned by this invocation; test cache child exit 2/127 too |
| 5 | Interrupted/mismatched/stale cache; corrupt/truncated/wrong archive; missing/multiple kpart | Reject incomplete inputs before extraction/use; publish cache completion atomically with source identity and verified digest |
| 6 | Existing/mismatched root/download/image, labels colliding, kernel ambiguity | Reject wrong identity; inspect exact packed root reference and DTB list on disposable images |
| 7 | Corsola audio disabled in assembled rootfs, supported other boards preserved | Add board-scoped default policy via existing hook/overlay, verify resulting paths and package interactions in ARM64 VM before boot |

This document satisfies the source-map and regression-identification work. The
procedure is documented with explicit stop gates; it has not been rehearsed and
does not establish that the current builder is safe. Phase 2 execution remains
blocked pending VM availability and the listed safety changes.
