# Native installation: Magneton

Status: the owner reports successful external USB SSD boot, eMMC installation
and internal Debian boot. Initial installation required retries/reboot and had
permission defects; installer reliability is not established. Updated installer
software/image checks and physical retesting are tracked separately. This procedure retains Depthcharge and
replaces ChromeOS completely only after recovery, external boot, device identity
and explicit erasure approval gates. Do not assume a generic ARM64 Debian ISO,
GRUB or PC UEFI works. See [development instructions](DEVELOPMENT.md) for build
status and [HARDWARE.md](../HARDWARE.md) for physical results.

## Candidate preparation and external boot

The build workflow must have a successful validation report before downloading a
candidate. Keep a separate known-good upstream rescue image as well as ChromeOS
recovery media. The user-reported boot/install milestone is recorded in HARDWARE.md; remaining
hardware features, recovery and repeatability still need evidence.

1. Back up ChromeOS files. On another computer use Google's
   [Chromebook Recovery Utility](https://support.google.com/chromebook/answer/1080595?hl=en)
   with an expendable USB drive of at least 8 GB. Select the model identifier
   displayed by this Chromebook's recovery screen, not an assumed similar Lenovo.
   Verify that recovery mode recognizes the media; do not start recovery just to
   test it, because recovery erases internal storage. Keep that USB separate from
   the Debian installation medium.
2. Update ChromeOS, connect power, then follow Chromium's
   [Developer Mode instructions](https://www.chromium.org/chromium-os/developer-library/guides/device/developer-mode/).
   On this keyboard Chromebook the recovery chord is Esc+Refresh+Power; the modern
   recovery UI offers Advanced options and Developer Mode. Follow its displayed
   confirmation. Entering Developer Mode wipes local ChromeOS data. Do not enable
   the separate debug-features option or return to verified/normal mode after
   replacing ChromeOS.
3. In ChromeOS Developer Mode open the chronos console (Ctrl+Alt+the key in the
   F2 position) or Crosh then `shell`. The upstream Depthcharge external-boot
   settings are `sudo crossystem dev_boot_usb=1 dev_boot_signed_only=0`.
   These change developer boot policy; they do not install UEFI. Verify with
   `crossystem dev_boot_usb` and `crossystem dev_boot_signed_only`, including after
   a cold reboot. Select external boot in the Developer Mode menu (Ctrl+U on the
   keyboard interface where supported).
4. Download the successful workflow artefact, extract the archive and check the
   compressed image's SHA256 against SHA256SUMS. On Linux use `sha256sum`;
   on Windows use `Get-FileHash -Algorithm SHA256 <image.img.zst>`. Decompress with
   `zstd -d <image.img.zst>` and verify the raw image hash too. Write the `.img`
   using a trusted raw-image writer, selecting the USB/microSD by capacity and
   unplug/replug identification. The selected removable medium is erased. Never
   select the internal eMMC or the recovery USB. Ignore any request from Windows
   to format Linux partitions after writing. Use the writer's read-back check.
5. Boot that medium with internal ChromeOS intact. Log in locally as `linux`,
   password `changeme`, and complete the forced password change. Collect
   `make hardware-report` from a clone or use the commands in HARDWARE.md. Confirm
   the board is Magneton, root/boot are on removable media, keyboard/display/network
   work and `glxinfo -B` reports Panfrost rather than llvmpipe/softpipe. Record the
   image hash, kernel and Mesa versions. Keep speakers disabled. Do cold boot and
   reboot tests before considering internal installation.

## Persistent boot policy and write protection: physical gate

Developer Mode/external boot does not itself require disabling firmware write
protection, per Chromium's developer documentation. Persistently forcing developer
and external boot using GBB flags is a separate firmware write. The
[upstream GBB guide](https://github.com/velvet-os/velvet-os.github.io/blob/main/chromebooks/setting_gbb_flags.md)
recommends doing this before erasing ChromeOS to preserve recovery access after
loss of developer settings. Its screw/battery/CCD examples are generic, not proof
of Magneton's exact unlock procedure. Chromium also distinguishes newer Ti50
[read-only firmware unlock](https://www.chromium.org/chromium-os/developer-library/guides/device/ro-firmware-unlock/)
from older Cr50 methods.

Before erasing eMMC, record read-only `crossystem fwid`, `crossystem wpsw_cur`,
`crossystem dev_boot_usb`, `crossystem dev_boot_signed_only`, `sudo gsctool -a -I`
(if supported) and `sudo futility gbb --get --flash --flags` in ChromeOS. Review
these locally and redact identifiers. Confirm the security chip/firmware and the
specific Magneton procedure from authoritative sources. No exact battery-disconnect
or WP-screw method is established here. Firmware backup, any unlock/write and
restoration of protection require a separately reviewed procedure and explicit
approval. Keep ChromeOS until this persistent-recovery prerequisite is resolved.

## Internal installation gate and procedure

Updated candidates provide `magneton-install` in /usr/local/bin, a symlink to the
single implementation in /usr/local/lib/magneton-imagebuilder/tools. Run
`magneton-install --help` for prerequisites, safety and recovery information. Its virtual-disk
test status must be present in the candidate report before proceeding. The
upstream GUI and vtinstall are not the reviewed installation path for this fork;
they do not safely handle all this candidate's identifiers and errors.

1. Finish external boot, backups, recovery and persistent-boot checks above.
   On removable Debian inspect `findmnt /`, `findmnt /boot` and
   `lsblk -o NAME,SIZE,TYPE,RM,MOUNTPOINTS`. Internal eMMC is an MMC device with
   boot0/boot1 siblings; microSD is normally type SD. Capacity is a cross-check,
   not sufficient proof. Never use boot0/boot1, rpmb, a partition, or the current
   root disk. Do not assume mmcblk0 versus mmcblk1.
2. Run `sudo magneton-install --check /dev/mmcblkN` (substitute the positively
   identified whole eMMC, using sudo for device reads). This mode is read-only and
   checks board, MMC type, active root/boot, mounts, holders and capacity.
3. Stop here for explicit approval of erasing that exact verified device. Once
   approved, use a local text console with desktop/apps stopped, AC connected and
   suspend prevented. Run `sudo magneton-install --install /dev/mmcblkN`; it
   displays capacity, layout, use state and root/boot separation, then requires
   the exact case-sensitive text `IHAVEABACKUP`. This text bypasses no checks. It creates fresh filesystems, copies the
   running system without ignoring rsync failures, writes fstab UUIDs, packs the
   target root PARTUUID and verifies both kernel-slot writes. Any failure means
   the target is not ready to boot; retain removable media and inspect diagnostics.
4. After success, shut down, remove Debian removable media and cold boot internal
   storage. Verify findmnt/lsblk, password, graphics and networking. Test reboot,
   a further cold boot and independently bootable rescue media before normal use.
   The owner reports initial internal boot, but repeatability, the revised
   installer and kernel-update rollback still require physical evidence.

If the candidate fails to boot, keep the internal disk untouched and return to
ChromeOS or independently verified rescue media. If an internal install fails,
boot rescue media for diagnosis, or use Esc+Refresh+Power and the verified ChromeOS
recovery medium to restore ChromeOS (erasing Debian). Recovery is not a backup of
your files. Kernel update/fallback still needs its separate physical test; two
populated slots alone do not establish it.

## Partition failures and interrupted installation

The previous flow rewrote/reloaded several intermediate layouts and did not
synchronise udev or prove that kernel geometry matched GPT. It checked holders
only on the disk. The local full ARM64 VM independently reproduced a disappearing
partition sysfs entry. The owner's exact old-partition warning is unavailable;
desktop automount, partition holders or open devices are plausible contributors,
not proven physical causes.

The revised Corsola helper writes the complete layout, explicitly requires a
successful kernel reread, drains available udev events and compares every kernel
partition start/size and device number with GPT/sysfs before any mkfs. Physical
installation requires udev, checks holders/open users across partitions, holds
the whole-disk advisory lock and temporarily excludes only the selected target
from desktop automount. It never unmounts your devices or disables swap for you.
Filesystem creation deliberately replaces previous signatures only after the
same target checks and confirmation; this supports a planned reinstall without
mistaking a partially completed target for a bootable system.

If it stops, preserve the external boot and the full terminal output. Inspect
`lsblk`, `findmnt`, `swapon --show`, `sudo fuser -v /dev/mmcblkN*` and partition
holders under /sys/class/block. Close target users deliberately. Do not continue
formatting with stale nodes or keep rerunning the installer. A failed kernel
reload leaves the target incomplete; diagnose from rescue media. A reboot may
clear kernel state but is not a substitute for identifying the blocker. Never
try this installer against the internal disk while running from it.

After success, shut down fully, remove external Debian storage and boot internal
Debian. Retain separately verified rescue/recovery media. Confirm `findmnt /`,
`findmnt /boot`, cold boot and reboot. No firmware update is part of installation.

## Development on the already installed Chromebook

No OS reinstall is needed to start development. On native Debian, as your normal
user (installing packages uses sudo):

```bash
git clone --branch magneton-testing https://github.com/macg4dave/imagebuilder.git magneton-imagebuilder
cd magneton-imagebuilder
sudo apt-get update
xargs -a tools/device-packages.txt sudo apt-get install -y --no-install-recommends
make test
mkdir -p build/hardware
make hardware-report | tee build/hardware/report.txt
git rev-parse HEAD
```

The dependency inventory is also used when assembling future images. It supplies
build tools and passive graphics/video/network diagnostic programs; installing
them does not verify acceleration or enable audio/experimental Vulkan. Keep
speaker protection and audio-disabled policy intact. Review reports before
sharing; build/ remains ignored. Use `bash tools/magneton-doctor.sh` from the clone
on the older installed image; future images also provide `magneton-doctor`.
Do not run privileged image construction on this working OS: `make build` remains
reserved for disposable VMs. Use the Windows local VM workflow or native Actions.
The next physical work is read-only identity/renderer and hardware testing, with
results recorded separately. No automatic reinstall or firmware operation occurs.

Upstream references: [systemd block-device locking](https://systemd.io/BLOCK_DEVICE_LOCKING/),
[udevadm](https://www.freedesktop.org/software/systemd/man/latest/udevadm.html),
[Debian Trixie UDisks properties](https://manpages.debian.org/trixie/udisks2/udisks.8.en.html).
