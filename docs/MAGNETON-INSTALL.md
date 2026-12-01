# Native installation: Magneton

Status: [candidate build/virtual installation tests passed](CANDIDATE-2026-12-01.md); no
physical installation has been verified. This procedure retains Depthcharge and
replaces ChromeOS completely only after recovery, external boot, device identity
and explicit erasure approval gates. Do not assume a generic ARM64 Debian ISO,
GRUB or PC UEFI works. See [development instructions](DEVELOPMENT.md) for build
status and [HARDWARE.md](../HARDWARE.md) for physical results.

## Candidate preparation and external boot

The build workflow must have a successful validation report before downloading a
candidate. Keep a separate known-good upstream rescue image as well as ChromeOS
recovery media. Physical tests have not yet been recorded for this fork.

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

The downstream installer is included at
`/usr/local/lib/magneton-imagebuilder/tools/install-to-emmc.sh`. Its virtual-disk
test status must be present in the candidate report before proceeding. The
upstream GUI and vtinstall are not the reviewed installation path for this fork;
they do not safely handle all this candidate's identifiers and errors.

1. Finish external boot, backups, recovery and persistent-boot checks above.
   On removable Debian inspect `findmnt /`, `findmnt /boot` and
   `lsblk -o NAME,SIZE,TYPE,RM,MOUNTPOINTS`. Internal eMMC is an MMC device with
   boot0/boot1 siblings; microSD is normally type SD. Capacity is a cross-check,
   not sufficient proof. Never use boot0/boot1, rpmb, a partition, or the current
   root disk. Do not assume mmcblk0 versus mmcblk1.
2. Run the included installer with `--check /dev/mmcblkN` (substitute the positively
   identified whole eMMC, using sudo for device reads). This mode is read-only and
   checks board, MMC type, active root/boot, mounts, holders and capacity.
3. Stop here for explicit approval of erasing that exact verified device. Once
   approved, use a local text console with desktop/apps stopped, AC connected and
   suspend prevented. Invoke the same script with `--install /dev/mmcblkN`; it
   requires typing `ERASE /dev/mmcblkN`. It creates fresh filesystems, copies the
   running system without ignoring rsync failures, writes fstab UUIDs, packs the
   target root PARTUUID and verifies both kernel-slot writes. Any failure means
   the target is not ready to boot; retain removable media and inspect diagnostics.
4. After success, shut down, remove Debian removable media and cold boot internal
   storage. Verify findmnt/lsblk, password, graphics and networking. Test reboot,
   a further cold boot and independently bootable rescue media before normal use.
   No claim of successful physical installation or kernel-update rollback is made
   until these observations are recorded.

If the candidate fails to boot, keep the internal disk untouched and return to
ChromeOS or independently verified rescue media. If an internal install fails,
boot rescue media for diagnosis, or use Esc+Refresh+Power and the verified ChromeOS
recovery medium to restore ChromeOS (erasing Debian). Recovery is not a backup of
your files. Kernel update/fallback still needs its separate physical test; two
populated slots alone do not establish it.
