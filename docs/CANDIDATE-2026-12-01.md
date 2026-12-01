# Magneton candidate: 2026-12-01

Verdict: the owner reports successful external USB SSD boot, eMMC installation
and internal Debian boot. Initial installation required repeated attempts/reboot
and had an executable-permission defect; this is not a reliable-installer or
daily-driver verdict. Internal installation
still requires the recovery/persistent-boot/device-identification gates in
[the installation guide](MAGNETON-INSTALL.md).

## Download and identity

- [Download workflow artifact](https://github.com/macg4dave/imagebuilder/actions/runs/46697595596/artifacts/15515585533)
  (GitHub sign-in required; approximately 2 GB).
- [Successful native build and logs](https://github.com/macg4dave/imagebuilder/actions/runs/46697595596).
- Artifact: `magneton-trixie-6baefea27d8dabce7dbff153df9f6f8658fdd327`.
- Candidate source: `6baefea27d8dabce7dbff153df9f6f8658fdd327`, magneton-testing.
- Artifact expires **2026-12-08 at 17:04 UTC**. No public release was published.
- Image: `chromebook_corsola-aarch64-trixie.img.zst`; decompress before writing.
- Raw image size: 4,081,057,792 bytes (3892 MiB). Use separate removable media
  of at least 8 GB; keep ChromeOS recovery media separate.

SHA256 of the compressed image:

```
b342927737f86c4a315f47a1eba353d74afa3c92280af33966b9ff12a9a70414
```

SHA256 after decompression:

```
2d65feac0e794827f80dbe8ab056a832122bf5bed428f13932f4bf1c4ccdfa37
```

GitHub's ZIP artifact digest (a different file from the image):

```
63e9877a2e1811fd231712cc3f9cfdab99b1aef7f3efcb935219e5cd25b8b483
```

The artifact includes SHA256SUMS, package/host manifests, build report, signed
kernel/FIT reports, initramfs inventory, installer validation and complete stage
logs. All 1470 package records in packages.tsv have installed status.

## Environment and components

The build used a fresh standard `ubuntu-24.04-arm` VM with the shared Debian 13.8
tools container. Preflight confirmed aarch64, dependencies, approximately 104 GiB
free space and actual owned loop/mount capability. Only virtual runner disks were
present. Privileged construction did not run on the Windows development host.

| Component | Candidate identity |
| --- | --- |
| Distribution | Debian 13 Trixie ARM64 |
| Kernel archive | 6.18.34-stb-cbm+; SHA256 pinned in kernel.lock |
| Mesa libgl1-mesa-dri | 25.0.7-2+deb13u1 |
| MediaTek firmware package | 20250410-2 |
| Velvet tools | 0.9.6, version pinned |
| Velvet tools .deb SHA256 | 20da2599764f16f57a22cf1af6d1a62f9581649c99ed523235a14bc111ee8a27 |
| Desktop task | XFCE, task-xfce-desktop 3.81 |
| Git / build-essential | 1:2.47.3-0+deb13u1 / 12.12 |
| ALSA UCM package | 1.2.14-1; Corsola codec paths disabled |

The upstream kernel archive's content hash is
`d8c4bbde8eb206145aa53733d2ab2d0f985b7b983b9151a5f0543ffe0d5c83ad`.
Its prepacked kernel was independently inspected locally: developer-key signature,
ARM64 FIT and all three Magneton DTBs passed. Mainline DTS confirms their six
Steelix-named SKU compatibility aliases. No kernel patches were added. Debian
repositories remain live; this is not a reproducibility claim.

## Actual verification

| Check | Observed result |
| --- | --- |
| Safe gate and focused ShellCheck | Passed locally and on native amd64/ARM64 CI |
| Docker Desktop amd64 and emulated ARM64 development | Container builds and safe tests passed; no emulated disk construction |
| GPT | Four partitions; two 128 MiB ChromeOS kernel slots, 512 MiB ext4 boot, remaining Btrfs root; expected priorities and types |
| Filesystems | e2fsck -fn and btrfs check --readonly passed; read-only inspection used rescue=nologreplay |
| Kernel packaging | Developer-key verification, ARM64 FIT, all three embedded Magneton DTBs, exact packed bytes in both kernel slots |
| Root identification | Packed root PARTUUID and fstab filesystem UUIDs matched the actual image |
| Audio policy | Disabled UCM directories/aliases and MT8186 SOF block policy; policy also present in initramfs |
| Packages | Essential desktop, graphics, firmware and developer packages installed; complete manifest retained |
| Virtual installation | Copied to a new 6 GiB throwaway disk, assigned distinct filesystem identities, packed target root reference, verified both slots, independently revalidated resulting image |
| Published upstream comparison | Passed in a second fresh ARM64 VM; candidate downloaded, decompressed and raw SHA256 independently confirmed; identical partition boundaries and valid signed FITs/filesystems |
| Native kernel identity follow-up | MIDR sysfs check passed on ARM64 CI at 0bbdcd7; emulated x86-hosted ARM64 preflight rejected locally |
| Physical boot/install | User reports external/internal boot and eMMC installation; initial installer handling/permissions defective, revised installer not yet physically retested |
| Windows complete artifact | Full ZIP digest, compressed SHA256 and decompressed raw SHA256 passed; both image forms and all reports retained locally |

The virtual installation used a different target root PARTUUID from the source
and passed the same kernel/filesystem/package/audio assertions. It is evidence
for the installer logic on virtual disks, not evidence that eMMC cold boot works.

The Windows download completed using the maintained resumable range utility.
GitHub's complete ZIP digest and both original image hashes above passed locally.
The compressed file is 2,044,108,288 bytes; the raw image is 4,081,057,792 bytes.
Both are retained under ignored `build/images/github-46697595596/`, together
with artifact metadata, manifests, source/build report and all validation logs.
The `.img` is ready for the owner's Rufus/removable-media testing. No physical
storage write or boot was performed. A repeated download verifies/reuses the
existing compressed file rather than fetching it again.

## Published upstream comparison

[Comparison run 46706333118](https://github.com/macg4dave/imagebuilder/actions/runs/46706333118)
passed on source 65f85d51d48d1202517b345d413dc80ce2f31236. The
[comparison artifact](https://github.com/macg4dave/imagebuilder/actions/runs/46706333118/artifacts/15519470984)
contains complete GPT, filesystem, signature/FIT, package and difference reports.
The candidate bytes and its original expiry are unchanged.

Reference: upstream release 251115-01,
`chromebook_corsola-aarch64-trixie-251015.img.gz`, compressed SHA256
`f7a160e79e6673bce3473b0e4650ab6069c4c7c0a592372146e0ad0d4610cda1`;
decompressed SHA256
`874b217ef9b38b9f0247c2dd2ffad24ffc31d6569d5afd1886580a10751b2890`.
Both were inspected read-only with identical native VM tools. The comparison
runner also downloaded/decompressed the candidate and matched its pinned raw
SHA256, independently of the original producer.

All four partition starts and sizes match exactly. The upstream image contains
kernel 6.12.50-stb-cbm+, Mesa 25.0.7-2 and Velvet tools 0.9.3; the candidate has
6.18.34-stb-cbm+, Mesa's deb13u1 update and pinned tools 0.9.6. MediaTek firmware
20250410-2 is unchanged. Upstream has 1441 package records (1440 installed), versus
1470 installed candidate packages: 100 names added, 71 absent and 324 shared
versions changed. Full package differences are retained; these are live Debian
updates/upstream source evolution and added development tools, not a claim of
identical userspace. The upstream reference does not have the two renamed `.off`
directories checked by this comparison; this does not identify every possible
upstream audio-disable mechanism. Candidate paths are disabled with the explicit
SOF block policy. Physical audio and baseline behaviour remain unverified.

## Remaining physical gates

- Confirm the actual board/SKU, RAM, eMMC, firmware/security chip and persistent
  developer/external boot policy. The owner has hardware; this agent has no
  connected physical diagnostic session.
- Create and verify recovery media, then boot known-good upstream removable media
  and this candidate under equivalent physical conditions. Software image
  comparison passed; this device's physical baseline comparison remains pending.
- Observe cold boot/reboot, Panfrost renderer, networking, controls and baseline
  power behaviour. No physical graphics, Vulkan, video, audio, suspend or thermal
  functionality is claimed.
- Resolve the exact Magneton firmware write-protection/persistence procedure
  before approving internal erasure. No battery-disconnect or WP-screw method is
  assumed. No firmware or physical storage writes were executed.
- Approve the exact internal target only after those prerequisites. Then perform
  physical installation, independent rescue boot and update/rollback tests.

Default credentials are `linux` / `changeme`; first local login requires a password
change. The external image has limited free root space; it is intended for the
initial trial/install, not a large development workspace without later expansion.
Audio, experimental PanVK and power workarounds remain disabled.

## Durable failures resolved during bring-up

| Run | Result and root cause |
| --- | --- |
| 46692977604 | Stopped before mkfs: container did not receive new loop partition nodes; now creates/verifies owned nodes from sysfs |
| 46694318643 | Built image; validator rejected uppercase cgpt GUID rendering; canonical exact-type comparison and sparse-file regression added |
| 46695489334 | Cancelled to avoid repeating the already diagnosed GUID failure |
| 46695789052 | GPT/filesystem checks passed; old standalone nologreplay option rejected by new kernel; replaced with upstream-supported rescue=nologreplay |
| 46697595596 | Candidate and virtual installer gates passed; artifact uploaded |

AI assistance: Codex, exact runtime model identity unavailable; research,
implementation, tests, workflow operation and documentation. Changes were committed
and pushed only to magneton-testing. No upstream contribution or release publication.
