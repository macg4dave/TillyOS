# TillyOS development and candidate builds

The [2026-12-01 candidate](CANDIDATE-2026-12-01.md) passed native build, structural
validation and virtual installation. Physical boot/install and the exact persistent
firmware settings remain gated. Use the record for download, checksum and versions.

## Safe development on Windows, WSL2 or Linux

Use Docker Desktop's Linux engine on Windows/WSL2, or Docker Engine + Compose
on Linux. From the repository root:

```
docker compose build dev
docker compose run --rm dev make test
docker compose run --rm dev bash tools/preflight.sh --dev
docker compose run --rm dev bash
```

The Debian 13 base is pinned by multi-architecture digest in docker/Dockerfile;
installed versions are recorded in `/usr/local/share/imagebuilder/host-packages.tsv`.
BuildKit caches apt lists/packages; Compose keeps a separate named download/cache
volume. Actions additionally preserves BuildKit layers per architecture. Set
DEV_PLATFORM=linux/arm64 on an ARM64 host (default linux/amd64), or
explicitly select another platform for emulation. WORKSPACE_DIR changes the
workspace bind mount. OUTPUT_DIR changes the path *inside* the development
container; it should be under its persistent cache directory. Native VM image
output is configured separately through IMAGE_DIR.

Docker Desktop already supplies multi-platform emulation. On native Linux inspect
`docker buildx inspect --bootstrap` and the
[Docker multi-platform documentation](https://docs.docker.com/build/building/multi-platform/)
before installing binfmt handlers. Buildx/QEMU can run unprivileged development
and package tests; they do not supply a separate ARM64 kernel or safe disk-device
boundary. Do not register privileged binfmt helpers on a working host casually.

The development container runs as UID 1000, drops capabilities, disallows gaining
privileges and mounts no devices or Docker socket. It cannot construct disk images.
If Linux workspace permissions prevent writes, match ownership deliberately;
do not make the entire workspace world-writable. Use a Linux clone for real
builds, preserving tracked symlinks and executable permissions. `.gitattributes`
keeps shell files LF on Windows. If Docker cannot connect, start Docker Desktop
and select the Linux engine; do not bypass the daemon with privileged WSL builds.

## Disposable native ARM64 build VM

Never run image construction on the installed Chromebook OS or a normal host.
Provision a fresh Debian 13 ARM64 VM with virtual disks only, no physical disk,
USB storage or private directory passthrough. Allocate disk space for tool image,
expanded cache/root, raw image and compressed output; preflight requires at least
12 GB free at the workspace before root construction, not a guarantee of total
space sufficiency. Avoid simultaneous builds. Inspect VM configuration yourself:
IMAGEBUILDER_ISOLATED_VM is an operator assertion, not a sandbox.

Install the shared host dependency inventory inside that VM:

```
sudo apt-get update
xargs sudo apt-get install -y --no-install-recommends <tools/build-packages.txt
sudo mkdir -p /compile/local
sudo env IMAGEBUILDER_ISOLATED_VM=1 make preflight
sudo env IMAGEBUILDER_ISOLATED_VM=1 make build
```

IB_BASE defaults to /compile/local. IMAGE_DIR must be below IB_BASE and defaults
to its imagebuilder-diskimage directory. Pass overrides through `sudo env`.
The shared driver locks the workspace, selects a source-keyed completed rootfs
cache, preserves verified downloads and apt archives, and executes the original
full stages with shared lifecycle handling. A failed stage stops the build.
Failed roots/images are retained for diagnosis; never recursively delete mounted
trees. Inspect ownership, mounts and loop devices or revert the VM snapshot.
`make clean` removes only empty transient directories, never roots/caches/images.

The kernel archive is content-pinned in systems/chromebook_corsola/kernel.lock,
using the digest supplied by GitHub's release asset API on 2026-12-01. Debian and
Velvet package repositories remain live: manifests record exact resolved versions;
this is not a reproducible snapshot build. Velvet tools is pinned to 0.9.6 in
systems/chromebook_corsola/packages.lock; its cached Debian archive digest is
included in candidate provenance. No kernel patches or proprietary
graphics replacements are introduced; upstream GPL notices remain in place.

The builder allocates an unused loop device and tracks successful mounts. Cleanup
on EXIT/INT/TERM unwinds only tracked mounts in reverse order. Failed unmounts
prevent loop detach and report failure. SIGKILL/power loss cannot run shell traps;
discard the disposable VM. Kernel packing uses upstream velvet-tools with
NO_FLASH=1 and an explicit root PARTUUID; the host writes and validates both slots
on its owned virtual image. This avoids vtflash's inferred target. Slots are not
proof of a working update/rollback mechanism.

## GitHub Actions

The public fork uses free standard ubuntu-24.04-arm for full builds and standard
amd64/arm64 runners for unprivileged container checks. No larger/paid runner,
service or release publication is configured. GitHub documents the standard VM
[limits](https://docs.github.com/en/actions/reference/runners/github-hosted-runners);
the workflow records actual disk/loop capabilities and preflight probes a private
virtual file. Storage availability is checked rather than assumed.

The full build uses the same Debian tools container, running as root with disk
capabilities **only inside the fresh disposable hosted VM**. All its exposed disks
belong to that virtual runner, with no user physical disks attached. Do not copy
that privileged Docker invocation to your normal Docker Desktop/Linux host.

Full builds are manual. Once the workflow is on the default branch, use Actions
→ Magneton candidate image → Run workflow → magneton-testing. This task does not
change main. While the workflow exists only on the development branch, manually
change `.github/image-build-request`, commit and push that file to request a build;
ordinary code pushes do not build full images. The request commit is the candidate
source identity. Concurrency serializes full builds. Only successful builds upload
candidate .img.zst, checksums, package manifests, validation results and reports
(7 days). Failure logs last 3 days. Download before expiry; artefact access requires
a GitHub login. No release is published. Download/package caches persist separately;
partial rootfs trees are not cached by Actions.

## Validation and first boot

The same manual workflow can compare the pinned candidate with a published
upstream Corsola release: update the request file in a commit whose message
contains `[compare-upstream]`. This mode downloads the reference identities in
tools/upstream-baseline.lock, verifies hashes and inspects both images read-only
with the same VM tools. It uploads only small comparison reports and does not
rebuild or replace the candidate. Update the pinned candidate run before its
artifact expires. Physical behaviour still requires an actual device comparison.

On Windows, the maintained downloader requires GitHub CLI authentication, Python 3
on PATH:

```powershell
.\tools\download-candidate.ps1 -RunId 46697595596 -ReportsOnly
.\tools\download-candidate.ps1 -RunId 46697595596
```

Reports-only mode fetches small reports over HTTPS ranges and validates ZIP member
CRCs; it explicitly does not claim a locally verified full image. Full mode keeps
ordered 8 MiB ranges (eight concurrent requests) in ignored build/images/ for resumption, then requires GitHub's
ZIP digest and the image SHA256 before reporting success. Rerun after a transport
failure to resume; no automatic retry, certificate bypass or physical disk writes.
It removes temporary ZIP/chunk files only after successful verification/extraction.
Offline PowerShell tests cover digest failures, unsafe ZIP paths and extraction;
Python tests cover range limits, truncated/ignored ranges and missing reports.


`make build` runs `make validate-image` logic before compression and upload. The
validator attaches an image read-only, checks GPT/kernel types and priorities,
filesystem checks, both kernel slot bytes, packed kernel verification and explicit
root reference, Magneton DTB presence, fstab UUIDs, essential packages and disabled
Corsola UCM paths. It produces packages.tsv and kernel-verification.txt. Structural
validation is not a physical boot or proof of accelerated rendering.

Use [the installation guide](MAGNETON-INSTALL.md) for recovery/external boot.
Default account is linux, password changeme; the candidate forces a password
change on first login. Use a local console for the first login. XFCE is retained;
GNOME/Wayland, experimental PanVK, audio and power tweaks are not enabled.
No automatic internal install or firmware modification runs during image build.

After booting removable media, clone this fork, select magneton-testing, run
`make test` and `make hardware-report`. The image includes Git, build-essential,
make, ShellCheck, Python, Mesa tools and video/network diagnostics. Keep disk-image
construction in a disposable VM even when developing on the Chromebook.

Board identification uses the exact
[Linux v6.18 Magneton SKU compatibility strings](https://github.com/torvalds/linux/blob/v6.18/arch/arm64/boot/dts/mediatek/mt8186-corsola-magneton-sku393216.dts),
which are named google,steelix-sku393216 through 393221. Generic Steelix alone
does not identify Magneton. Kernel inspection verifies all three embedded DTB
variants rather than relying on their filenames alone.

## Internal installer verification

The upstream vtinstall source was reviewed at velvet-tools revision
8517b06dbb7104ef90887066e656d31eabb30d83. Its regex target matching, ignored
rsync failures and label-only fstab substitutions are not sufficient for this
candidate's UUID fstab. The downstream tools/install-to-emmc.sh follows that
filesystem-copy approach using the same layout and kernel helper as image
construction. It creates fresh filesystem identities, rewrites fstab, packs an
explicit target PARTUUID and checks both written kernel slots. It does not
change firmware or offer silent physical installation.

The candidate gate runs tools/test-install.sh on a throwaway virtual image and
validates it independently; this is not physical install/boot evidence. The
physical entry point accepts only a confirmed Magneton and an unmounted whole
MMC device distinct from root/boot, then requires typing its exact erase phrase.
It ships in /usr/local/lib/magneton-imagebuilder in the image. See the installation
guide for the physical approval/recovery gate. Do not use the unreviewed GUI
installer or upstream vtinstall for this candidate.

## Local Windows ARM64 system VM and image catalogue

Run `python tools/images.py build` from PowerShell with Docker Desktop running
and a clean, committed magneton-testing checkout. This boots a full ARM64 QEMU
TCG guest inside an unprivileged, capability-free container. It exposes only a
64 GiB virtual disk, a cloud-init seed and user-mode networking; no host disks,
USB devices or Docker socket are passed through. Its own ARM64 kernel must pass
the unchanged architecture/MIDR and loop/mount preflight. TCG is substantially
slower than GitHub's native ARM64 runner; native Actions remains independent.

The Debian generic ARM64 cloud base is SHA512-pinned in tools/local-vm.sh.
The versioned official base is 20261130-2678; a changed object fails
verification and needs a reviewed pin update. VM disks, SSH credentials, package
caches and guest workspaces persist
in Docker volume `imagebuilder_vm-data`; `docker compose stop vm` stops CPU use
without deleting it. Do not use `docker compose down --volumes` unless intentionally
discarding caches and failed-build evidence. The development container remains
the default Dockerfile target used by GitHub Actions.

Each guest build uses a fresh root/output under /compile/local/runs, sharing the
existing verified downloads, source-keyed root cache and apt archives. The same
`make build` performs construction, filesystem/kernel validation and virtual
installation. Only successful output is exported into a new `build/images/local-*`
directory; failed runs and previous successful images are retained. Host-side
progress/failure logs are under build/logs/. If export is interrupted after the
guest succeeds, `python tools/images.py export` exports its latest success
without rebuilding. Cleanup removes empty transient VM directories only; it
retains roots, caches, partial downloads and images for diagnosis/resumption.

Commands (Make equivalents: local-build, candidate-download, image-verify,
image-decompress, images, local-clean):

```
python tools/images.py build
python tools/images.py download
python tools/images.py download --run-id 46697595596
python tools/images.py validate build/images/github-46697595596
python tools/images.py validate build/images/github-46697595596 --full
python tools/images.py decompress build/images/github-46697595596
python tools/images.py list
python tools/images.py clean
```

Default validation checks downloaded/exported content against SHA256SUMS.
`validate --full` additionally copies the raw file into the already provisioned,
running local VM and repeats preflight and read-only structural validation. It
retains local-validation.log beside the original reports. Full
filesystem, kernel and installer validation runs inside the isolated build VM;
retain its reports rather than treating a checksum as a new filesystem check.
Decompression retains the compressed archive and publishes the raw .img only
after its original raw checksum passes. The raw file is the Rufus input.
All generated files belong under ignored build/ (including partial downloads,
private SSH material, logs and reports); never add disk images or Git LFS.
The legacy downloader Destination option can resume a pre-existing partial.

Upstream investigation for local construction: open [upstream PR #170](https://github.com/velvet-os/imagebuilder/pull/170) only adds
fdisk for WSL; it does not establish an ARM64 kernel or disposable disk boundary.
No downstream open issue/PR provided this workflow. QEMU's
[ARM virt platform](https://www.qemu.org/docs/master/system/arm/virt.html) supports
TCG full-system execution. The official Debian
[versioned cloud checksums](https://cloud.debian.org/images/cloud/trixie/20261130-2678/SHA512SUMS)
and image metadata establish the base identity; no custom kernel patch or
privileged Docker Desktop workaround is used. Local and GitHub images need not
be byte-identical: live package inputs and image identities differ.
