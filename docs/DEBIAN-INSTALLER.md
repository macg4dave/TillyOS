# Official Debian Installer prototype for Magneton

Status (2026-12-01): a file-only adapter now constructs a separate TillyOS text
installer candidate from the pinned official artifact. Automated structural and
virtual test outcomes are recorded in HANDOFF.md; implementation alone does not
establish those results. The official upstream artifact was acquired and inspected; its
kernel/initrd reached the Debian Installer main menu under QEMU ARM64. **No
Magneton installer boot or installation is verified. Do not write this research
candidate to hardware yet.** The working internal system remains the baseline.

## TillyOS media construction

Use the existing development container on Windows, Docker or an isolated Debian
VM; the new adapter needs no root privileges, loop devices or mounts:

```text
docker compose build dev
docker compose run --rm -T dev make installer-build OUTPUT=build/images/tillyos-installer
```

`tools/installer-media.py` reuses the image manager's pinned acquisition. It
preserves Debian's kernel, matching udebs/modules, all FIT device trees and
configurations, appends an initramfs overlay with standard cpio, recalculates FIT
hashes and signs with the same public ChromeOS developer keys. Those keys are
public boot compatibility keys, not an authenticity guarantee for TillyOS.
The raw disk uses GPT with a 256 MiB ChromeOS kernel partition (priority 1,
tries 1, successful 1) and preserves Debian's data partition payload. No UEFI
or GRUB boot path is added. It produces a 1,342,177,280-byte raw image named
`tillyos-magneton-debian13-installer-arm64.img`, its `.zst`, SHA256SUMS and reports.
An existing output directory is rejected. Failed validation does not publish an
output directory; pinned downloads are cached under ignored build/images.

The overlay adds Debian firmware-mediatek 20250410-2 with a SHA256 pin and
copyright notice, makes it available before networking, and requests its standard
package in the target. Audio retains the existing snd_sof_mt8186 restriction via
installer kernel parameters and modprobe configuration, copied to the target
before its kernel is installed. Because standard Debian UCM replaces the legacy
disabled UCM tree, the new path also blocks the modular `snd` core, disabling
all audio until safe physical validation. It does not alter PAM or PipeWire.
The validator rejects an installer with either protected driver built in.
No speaker test is authorised by this change.

Standard d-i reads `/preseed.cfg`. Only the firmware component, ChromeOS udebs,
GPT preference and an offered `tillyos` recipe are supplied. No disk, account,
password, desktop, destructive confirmation or automatic-install mode is selected.
The recipe offers two 512 MB ChromeOS kernel partitions and an ext4 root. Debian
partman-cros supplies their partition method; depthcharge-tools-installer and
depthcharge-tools own target boot packing and updates. No legacy flashing hook
or preconfigured rootfs is copied. Other recipes do not necessarily create
ChromeOS partitions; successful bootloader installation remains mandatory.

A partman initialization hook identifies the firmware's `kern_guid` PARTUUID,
requires one matching partition, resolves its parent through sysfs and sets the
medium and its partitions read-only. Missing/ambiguous identity or a failed
protection command aborts partman initialization (the partman-base 237 caller
was inspected). UUIDs are normalized for blkid's case-sensitive token lookup.
A second hook runs after Debian's 30parted, uses its existing CLOSE protocol to
discard the protected medium's in-memory object without committing it, and removes
only that medium's partman state directory. This prevents partman-cros from
changing its flags: libparted still lists BLKROSET-protected disks in this kernel.
The kernel read-only protection remains in place as a second safeguard.
Rebooting clears this kernel read-only state. Do not override it
to install onto the medium currently running d-i.

The independent validator checks primary/backup GPT CRCs and partition bounds,
kernel attributes/signature, three Magneton DTBs, every FIT payload hash,
module vermagic, driver-declared MT7921 firmware and exact overlay content/modes.
It records d-i's installed udeb status separately from target packages, which
cannot be known before a network installation. Source identity and dirty status,
input pins and overlay hashes are recorded. Generic QEMU smoke tests boot the
extracted kernel/initramfs without disks or networking; this bypasses Depthcharge.

The manual `TillyOS Debian Installer candidate` Actions workflow uses the free
standard ubuntu-24.04-arm runner, caches tools and verified inputs, and uploads
compressed media, hashes and reports for seven days. It uses the same adapter
and safe gate, with no privileged container. A workflow definition is not a
successful run; obtain the actual run URL and result from HANDOFF.md.
While historical `main` remains the default branch, activate this branch-only
workflow with an explicit `.github/installer-build-request` commit, matching the
existing legacy workflow's request-file convention. Do not change `main` to make
workflow_dispatch available.

For a completed installer run, the existing Windows range downloader accepts an
explicit artifact name and validates both GitHub's full ZIP SHA256 and the
compressed-image checksum (default discovery still selects legacy candidates):

```text
powershell -NoProfile -File tools/download-candidate.ps1 -RunId 46759969498 -ArtifactName tillyos-magneton-debian13-installer-arm64 -Destination build/images/installer-github-46759969498
python tools/images.py decompress build/images/installer-github-46759969498
```

The second command verifies the raw SHA256 after decompression. Download helpers
do not establish installation readiness; consult the run's actual test record.
Firmware binaries retain Debian's package-specific redistribution terms and
notices; the project's GPL does not relicense them. MediaTek notices and the
unchanged Debian firmware package accompany the overlay; no firmware is modified.

For a future approved external boot test: verify SHA256SUMS, decompress `.zst`
with `python tools/images.py decompress <artifact-directory>`, then select the
raw `.img` in Rufus and verify the exact removable target before writing. Use the
existing external Depthcharge boot route and keep known-good recovery media.
First record whether the local display reaches language selection and whether
keyboard/touchpad, USB, microSD, eMMC enumeration and Wi-Fi work. Keep audio off.
Cancel before committing partition changes; do not erase the working internal
installation. A separate approved disposable-target installation must verify all
personal prompts, both boot slots, root/fstab identities, firmware, cold boot,
an actual kernel upgrade, failed-upgrade rollback and external rescue. Until
those gates pass, this candidate is experimental and installation readiness is
incomplete. Graphical d-i and GNOME hardware performance remain untested.

## Reuse decision

Debian 13 already publishes complete
[Depthcharge netboot disk images](https://deb.debian.org/debian/dists/trixie/main/installer-arm64/20250803+deb13u8/images/netboot/depthcharge/),
including a separate
[graphical variant](https://deb.debian.org/debian/dists/trixie/main/installer-arm64/20250803+deb13u8/images/netboot/gtk/depthcharge/).
The official arm64 installer includes Magneton device trees. Start with these
existing artifacts instead of rebuilding the installer or writing a frontend.
Generic in the filename describes Debian's multi-board FIT; it is not a promise
that every ARM64 machine boots it. Downstream supports only Magneton.

Debian's [partman-cros](https://packages.debian.org/trixie/partman-cros)
(version 13) supplies the ChromeOS kernel partition method.
[depthcharge-tools-installer](https://packages.debian.org/trixie/debian-installer/depthcharge-tools-installer)
(version 12) installs Debian's boot tools into the target, checks an eligible
partition, rebuilds initramfs, builds the boot image and writes it. Its
isinstallable hook checks cros_secure or an explicit board preseed. The downloaded
source was read, not run against a system. These are installer udebs, not packages
to install on the owner's working desktop.

[depthcharge-tools](https://packages.debian.org/trixie/depthcharge-tools)
0.6.2-2 provides installed-system kernel/initramfs update hooks. The exact 0.6.2-2 package's boards.ini contains a Magneton section beneath
Corsola/Steelix, with a Magneton HWID match and a 512 MiB inherited image limit.
That is not proof of detection on the owner's device, nor the capacity of its
actual kernel partitions. Its slot selection and behaviour on Magneton need
inspection
and disposable-disk testing. Do not install it alongside Velvet's flashing hooks
without establishing which implementation owns kernel updates.

Standard d-i owns locale, keyboard, networking, hostname, personal account,
password, time zone, storage selection and tasksel desktop selection. The prototype
has no account preseed, automatic partitioning or late-command custom installer.
No credentials are added by our acquisition tool. No d-i installation has been
completed here, so these prompts remain end-to-end acceptance tests.

Other Chromebook work reviewed: [Cadmium](https://github.com/Maccraft123/Cadmium)
is an existing Linux installer project for ARM laptops. Its separate baseboard,
kernel, loader and flavour trees are references, not code adopted into this
prototype; Magneton compatibility was not established. Debian's own boot udebs
and complete images provide the more direct starting point for our standard
Debian objective. No third-party code or new licence dependency was copied.

[Debian live-build](https://live-team.pages.debian.net/live-manual/html/live-manual.en.html)
would be useful if an offline live desktop becomes necessary, but adds
a live filesystem and another package selection to maintain. It is not required
for the existing netboot artifact. Calamares remains an alternative only if d-i
proves unsuitable: no evidence currently justifies a second installer frontend.
The existing Velvet pipeline supplies the known working kernel/recovery baseline;
retain it until Debian's kernel and boot lifecycle pass physical testing.

## Acquire without touching a device

From the checkout, on Windows or Linux with Python 3.11 or newer:

```text
python tools/images.py installer
```

Equivalent Make target: `make installer-download`. This downloads Debian's
unmodified text netboot image to the ignored directory
`build/images/debian-installer-20250803+deb13u8/`, checks pinned upstream metadata
and compressed SHA256, decompresses it and checks pinned raw SHA256 and size.
It writes source and checksum manifests. Existing matching files are reused;
mismatched existing files are preserved and rejected. Network/corrupt downloads
cannot publish a completed candidate directory. No root, disks, loop devices or
Docker are needed for acquisition. The file catalogue remains `python tools/images.py list`.
Use `python tools/images.py validate <directory>` for checksum verification;
`--full` is the legacy rootfs-image validator and does not validate d-i media.

Pins live in [installer.lock.json](../systems/chromebook_corsola/installer.lock.json).
Update them only after authenticating Debian release metadata and inspecting the
replacement. Debian may remove old installer versions from its live mirror; a
missing pin must fail, not silently fall back to current.

## Evidence from this prototype

- Debian installer source identity: 20250803+deb13u8; included kernel
  6.12.117+deb13-arm64 (udeb source version 6.12.117-1).
- Debian trixie InRelease signature verified with gpgv and the Debian archive
  keyring in an ephemeral Debian container. Good signatures included Debian 13
  archive fingerprint B8E5F13176D2A7A75220028078DBA3BC47EF2265 and stable-release
  fingerprint 41587F7DB8C774BCCF131416762F67A0B2C39DE4. Its SHA256 section binds
  the versioned images/SHA256SUMS; that file binds the compressed disk image.
- Upstream SHA256SUMS SHA256:
  `5bef083e20b874b76404aa67a5dcfd21b601de1d9c40cbeb65463cd869f9ff4b`.
- Compressed image SHA256:
  `5b2097555cbbcdc054a34c01735cb4c399b2b0b812e0e8070a369c103ac43481`.
- Raw image: 999,997,440 bytes; SHA256:
  `16339082d1332a7156dd0100fa27a7b588f29e9df87c911a86cba63442f496cb`.
- Read-only fdisk inspection: GPT; kernel partition sectors 2048?172887,
  data partition 172888?1951743. This installer-media layout is separate from
  the installed system's existing four-partition layout.
- Extracted the kernel partition as a regular file; existing
  `tools/inspect-kernel.sh` passed: developer-key signature, ARM64 FIT and all
  three embedded Magneton DTB variants. Embedded command line:
  `kern_guid=%U --- quiet` (no IPv6-disable parameter).
- Extracted the kernel and ramdisk using dumpimage, then booted them with the
  existing magneton-vm:trixie tools container under QEMU virt/cortex-a72,
  TCG, two CPUs, 1536 MiB, serial console, **no disks and no network**.
  The console displayed Debian installer main menu and Choose language.
  The command used timeout 60 and terminated with status 124 as intended;
  menu observation is the evidence, not a claimed completed installation.
- Windows/Docker Desktop amd64 host. Local inspection files and console log:
  ignored `build/installer-research/`. This is an emulated generic ARM64 userspace
  smoke test, not Depthcharge firmware emulation or physical hardware evidence.

## Gates before activation

1. Inspect Debian's exact versioned board configuration and firmware/kernel
   support against the actual Magneton SKU. DTB presence alone proves neither
   display/keyboard nor eMMC/Wi-Fi functionality.
2. Establish installer **and target** audio safety. The unmodified Debian image
   has not been shown to preserve our UCM restrictions. Do not assume a text
   installer cannot load audio. The TillyOS overlay now carries the existing
   driver restriction and target copy hook; verify those in the actual installed
   target and retain the physical speaker-test gate without bypassing protection.
3. Inspect/load the official partition and boot udebs, including guided recipe,
   kernel-slot sizing/attributes and eligible-target detection. Test full installs
   and failure paths on disposable virtual disks; confirm personal account,
   GNOME/XFCE tasks, standard PAM/keyring/Polkit/networking and unique root identity.
4. Test update hooks, failed updates and recovery. Retain known-good external
   recovery; do not run a generic installer bootloader hook on physical storage.
5. Only then request physical external-media boot testing with verified device,
   media and recovery. Internal installation requires exact-target erasure
   approval. Retain IHAVEABACKUP on the legacy custom installation path.

No legacy default credentials, APT overrides or custom desktop layers are copied
into this official image. Those remain in the separate legacy builder until its
replacement is validated; removing them from already installed systems requires
root-cause diagnostics and a separate tested change, not a reinstall.

## Repeating the diskless emulation smoke

After extracting the verified image's kernel partition to a regular file, use
`vbutil_kernel --get-vmlinuz` and `dumpimage` to obtain its kernel-1 and ramdisk-1
payloads. The actual QEMU command used in the existing VM tools container was:

```text
docker compose run -T --rm vm timeout 60 qemu-system-aarch64 -machine virt -cpu cortex-a72 -accel tcg,thread=multi -smp 2 -m 1536 -nographic -no-reboot -kernel /workspace/build/installer-research/linux -initrd /workspace/build/installer-research/initrd.gz -append "console=ttyAMA0 priority=low" -nic none
```

Capture stdout/stderr and verify the main-menu text before accepting the smoke.
The timeout exit alone is not a pass. This bypasses the Chromebook firmware and
uses QEMU's generated virt device tree, so neither the embedded Magneton device
trees nor hardware boot are exercised by this command.
