# TillyOS Debian Installer for Magneton

TillyOS's installer is the **official Debian 13 ARM64 Debian Installer** (text
frontend) for Depthcharge, with a small Magneton overlay. Debian supplies the
kernel, installer, partitioning, account creation, package selection and the
installed system's boot/update tooling. TillyOS adds only what Magneton needs.

**Status:** structural and emulated tests only (results and run links in
[HANDOFF.md](../HANDOFF.md)). **Not yet verified on a physical Magneton.** Use the
[physical test plan](#physical-test-plan) below; keep your current installation
and recovery media until it passes.

## What is in the image

| Component | Source | Notes |
| --- | --- | --- |
| Installer kernel, initrd, udebs | Debian d-i `20250803+deb13u8` netboot/depthcharge image | Kernel `6.12.117+deb13-arm64`; all module udebs share this ABI. Pins in [installer.lock.json](../systems/chromebook_corsola/installer.lock.json) |
| Device trees | Debian's FIT | Magneton `mt8186-corsola-magneton-sku393216/7/8` |
| Firmware | Debian `firmware-mediatek 20250410-2` | SHA256-pinned in [firmware.lock.json](../systems/chromebook_corsola/installer/firmware.lock.json); copied into the installer initrd and installed in the target |
| ChromeOS partitioning | Debian `partman-cros` (from the mirror) | Overlay offers a `tillyos` recipe: two 512 MB kernel slots + ext4 root |
| Target boot and kernel updates | Debian `depthcharge-tools-installer` / `depthcharge-tools` | Signed with the public ChromeOS developer keys, as Debian does |
| Audio restriction | TillyOS overlay | Blocks `snd` and `snd_sof_mt8186` in installer and target until speaker safety is tested |
| Medium protection | TillyOS overlay (two partman hooks) | Installation medium is made read-only and hidden from partitioning |

Nothing else is preseeded: language, keyboard, network, hostname, user account
and password, time zone, disk, partitioning and desktop/task selection are all
standard d-i prompts. There are no predefined users, passwords or autologin.

Media layout: GPT; partition 1 is a 256 MiB ChromeOS kernel partition (priority 1,
tries 1, successful 1) holding Debian's signed FIT with the TillyOS initrd;
partition 2 is Debian's original data partition. Raw size 1,342,177,280 bytes.
No UEFI or GRUB boot path. The image is netboot: packages come from
deb.debian.org during installation, so **a network connection is required**
(Wi-Fi via the built-in MT7921 or a USB Ethernet adapter).

### Hardware coverage audit

Every enabled node in the Magneton DTB (`sku393216`) was matched against the
installer initrd's `modules.alias` and Debian's kernel config
(`linux-image-6.12.117+deb13-arm64` 6.12.117-1, package SHA256
`73805585385c78e048e63fdfba66da36bab724c2cdebd96a3055a8a4f1ae287a`):

- In the installer initrd: display pipeline (`mediatek-drm`, DSI, `anx7625`,
  `it6505`, `panel-edp`, `pwm-mtk-disp`, `pwm_bl`), MT8186 clocks, IOMMU/SMI,
  eMMC/SD/SDIO (`mtk-sd`), keyboard (`cros_ec_spi`, `cros_ec_keyb`), touchpads
  (`elan_i2c`, `i2c-hid-of`), I2C/SPI, USB (`xhci-mtk-hcd`, `mtu3`, T-PHY,
  `usb-storage`, `uas`), Wi-Fi (`mt7921s`, `mt7921e`) with MT7961/MT7922
  Wi-Fi and Bluetooth firmware.
- Built into the kernel: pinctrl, PMIC wrapper and MT6358 regulators, power
  domains, timers, UART, `pwrseq-simple`, Cr50 TPM.
- Modules in the installed kernel: Panfrost (Mali-G52), MT7921S Bluetooth
  (`btmtksdio`), SBS battery, cros-ec charger/Type-C, LVTS thermal, SCP, video
  codecs, MT8186 audio (blocked by policy).

This shows driver presence only; it does not show the hardware works.

## Build

```
docker compose build dev
docker compose run --rm -T dev make installer-build OUTPUT=build/images/tillyos-installer
```

The `tillyos installer build` command ([crates/tillyos](../crates/tillyos/src/media.rs))
acquires the pinned Debian image (see [input evidence](#input-evidence)), keeps
Debian's kernel, udebs and every FIT device tree/configuration unchanged,
appends the overlay to the initrd with standard `cpio`, has `mkimage` recompute
FIT hashes and signs with the same public developer keys and the TillyOS command
line (below). Outputs: `tillyos-magneton-debian13-installer-arm64.img`,
`.img.zst`, `SHA256SUMS` and `reports/` (source identity, input pins, initrd file
list, d-i udeb status, host tool versions, FIT description, kernel verification,
validation JSON). Every build passes `tillyos installer validate`
([validate.rs](../crates/tillyos/src/validate.rs)) before it is published.
Native ARM64 CI builds and tests the same way; see [DEVELOPMENT.md](DEVELOPMENT.md).

### Signed kernel command line

`console=tty0 kern_guid=%U --- quiet module_blacklist=snd,snd_sof_mt8186 modprobe.blacklist=snd,snd_sof_mt8186`
(defined once in [policy.rs](../crates/tillyos/src/policy.rs)).

- `console=tty0` is required. Magneton's DTB sets `stdout-path = "serial0:115200n8"`;
  without an explicit console Linux makes that internal UART the system console,
  d-i runs there, and the screen shows only a blinking cursor. This was seen on
  the physical Chromebook with the first images (see [HARDWARE.md](../HARDWARE.md)).
  depthcharge-tools copies the installer command line (minus `root`, `kern_guid`
  and `cros_*`) into the installed system, so the target gets it too; the target
  inspection requires it.
- The validator rejects media whose signed command line lacks any required
  parameter.

### Diagnostic image

`tillyos installer build --diagnostic <dir>` builds the same media with two
additions, for diagnosing problems on the device:

- The signed command line has `loglevel=7 ignore_loglevel` instead of `quiet`
  (every kernel message prints over the installer screen) and `tillyos.log`.
- A third partition: 128 MiB FAT32, Microsoft basic data type, label
  `TILLYOSLOG`, which Windows mounts like a USB stick partition.

`tillyos.log` makes [S12tillyos-log](../systems/chromebook_corsola/installer/overlay/usr/lib/debian-installer-startup.d/S12tillyos-log)
start [diagnostic-log.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/diagnostic-log.sh)
in the background. It waits for `TILLYOSLOG` on the same disk as the booted
medium (identified by `kern_guid`, with the helper shared with the medium guard;
another disk's `TILLYOSLOG` is ignored), then every 3 seconds writes a new
`boot-N` folder with `syslog.txt` (installer and kernel messages), `dmesg.txt`,
`modules.txt`, `ps.txt`, `blocked.txt` (kernel stacks of processes stuck in
uninterruptible sleep) and `uptime.txt`, syncing after each copy. When
partitioning starts, the medium guard stops it (final copy, unmount) before
making the medium read-only; it never writes after that. d-i itself saves the
complete installer logs to `/var/log/installer` in the installed system.

The validator identifies the variant from the exact signed command line and
requires the log partition (FAT32, label `TILLYOSLOG`) only on diagnostic media.
`reports/build-report.txt` says `DIAGNOSTIC`. An installation made from it
inherits the verbose command line.

Reading the logs: after a failed attempt, plug the drive into Windows and open
the `TILLYOSLOG` drive. Windows may offer to format the other (Linux)
partitions: choose **Cancel**. Copy the newest `boot-N` folder.

## Installation-medium protection

[01tillyos-media.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/partman/init.d/01tillyos-media.sh)
runs before partman scans disks. It finds the partition whose PARTUUID equals the
firmware's `kern_guid` (lower-cased for blkid), requires exactly one match and
sets that disk and its partitions read-only. If the medium cannot be uniquely
identified, partitioning is refused (partman-base 237 aborts on a failing init hook).
[31tillyos-media-hide.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/partman/init.d/31tillyos-media-hide.sh)
runs after Debian's `30parted` and uses partman's own `CLOSE` to drop the medium
from partman's device list, because libparted still lists read-only disks and
`partman-cros` would otherwise try to change its flags. Kernel read-only
protection stays as a second safeguard.

## Kernel updates and rollback

The installed system uses Debian's `depthcharge-tools` 0.6.2-2 (source reviewed):

- `/etc/kernel/postinst.d/zz-depthcharge-tools` and
  `/etc/initramfs/post-update.d/depthcharge-tools` run `depthchargectl write` on
  every kernel or initramfs update.
- `write` never targets the currently booted slot (found by `kern_guid`). It
  writes the other slot and marks it highest priority, `tries=1`, `successful=0`.
- `depthcharge-tools.service` runs `depthchargectl bless` after a completed boot
  and marks the booted slot `successful=1`.
- If a new kernel fails to boot, Depthcharge uses up its single try and falls
  back to the previous slot, which is still marked successful.

Initially only one slot is populated; the first kernel update fills the second.
`tillyos test kernel-update` checks the bless/write/priority half in emulation. The
firmware fallback itself can only be tested on the device.

## Write the image (Windows, Rufus)

1. Download the CI artifact (or build locally) and verify it:
   `python tools/images.py download --run-id <run-id>`, then
   `python tools/images.py decompress build/images/github-<run-id>`.
   Decompression checks the raw SHA256 in `SHA256SUMS`.
2. In Rufus, select the external USB SSD/stick/microSD **by its exact model and
   size**, choose the raw `tillyos-magneton-debian13-installer-arm64.img`, and
   accept "DD image" mode if asked. This erases that external device only.
3. On the Chromebook (developer mode, USB boot already enabled for your earlier
   Debian image), connect the drive and press **Ctrl+U** at the developer screen.

## Physical test plan

Do these in order and record each result (Pass/Fail/Partial, with photos or log
excerpts) in [HARDWARE.md](../HARDWARE.md) with the image SHA256. Stop at the
first failure and report it.

**A. Boot and environment (non-destructive; back out before writing)**

1. Ctrl+U boots the external drive and d-i's "Select a language" screen appears
   on the internal display.
2. The built-in keyboard works in the menus.
3. Language, location and keyboard steps complete.
4. Wi-Fi: your network appears, WPA connection succeeds, the mirror check passes.
5. Continue to "Partition disks" and choose manual partitioning. Confirm the
   external installation drive is **not** listed and the eMMC is. **Do not
   write anything.** Press Go Back, switch to a shell with Alt+F2, and run
   `cat /run/tillyos-install-medium; lsblk -o NAME,SIZE,RO,TYPE,TRAN`.
   Expect the installation drive with RO=1 and `mmcblk0` with RO=0. Power off.

**B. Install to a spare external disk (erases only that spare disk)**

6. Attach a *second* external USB disk. Run the full install with your own
   hostname, user, password and time zone. Choose guided partitioning on the
   spare disk with the recipe **"tillyos"** (two ChromeOS kernel partitions and
   an ext4 root). In tasksel, choose a desktop (GNOME first; XFCE as alternative).
7. The install finishes without a bootloader (`depthcharge-tools-installer`) error.
8. Remove the installer drive. Ctrl+U boots the spare disk; you can log in with
   the account you created; NetworkManager connects over IPv4 and IPv6.
9. A cold boot (full power off) and a reboot both work.
10. Record: `uname -r`, `tr -d '\0' </proc/device-tree/model`,
    `sudo depthchargectl list`, `ls /dev/dri`, `glxinfo -B` (package `mesa-utils`),
    touchpad, brightness keys, battery (`upower -d`), Bluetooth and
    suspend/resume. No audio devices are expected.

**C. Kernel update and fallback (spare disk)**

11. `sudo apt update && sudo apt full-upgrade`; if no kernel update is pending,
    run `sudo update-initramfs -u`. `sudo depthchargectl list` should show the
    other slot with the highest priority, `tries=1`, `successful=0`.
12. Reboot, log in, and check `sudo depthchargectl list`: that slot is now
    `successful=1`.
13. Fallback: ask for exact commands for your partition numbers before
    deliberately breaking the non-booted slot to confirm firmware fallback.

**D. Internal eMMC.** Only after A–C pass, with a verified backup and recovery
media, and an explicit decision to replace the current internal installation.

## Known limitations

- Text installer only. Debian publishes a GTK depthcharge variant; it has not
  been evaluated.
- Netboot: no offline installation. If Debian moves trixie to a new kernel ABI,
  this pinned installer may no longer find matching module udebs on the mirror;
  the pin must then be updated and re-tested.
- Uses Debian's 6.12 kernel, not the Velvet 6.18 kernel of the previous image.
  Magneton behaviour (display, suspend, power, GPU) may differ and is untested.
- Audio is disabled in the installer and the target by policy.
- ChromeOS developer-key signing provides boot compatibility, not authenticity.
- Only the `tillyos` recipe (or manual partitioning that includes ChromeOS
  kernel partitions) produces a bootable target.

## Reuse decision and sources

- [Debian d-i depthcharge netboot images](https://deb.debian.org/debian/dists/trixie/main/installer-arm64/20250803+deb13u8/images/netboot/depthcharge/)
  are used rather than rebuilding d-i or writing a frontend.
- [partman-cros](https://packages.debian.org/trixie/partman-cros) 13,
  [depthcharge-tools-installer](https://packages.debian.org/trixie/debian-installer/depthcharge-tools-installer) 12 and
  [depthcharge-tools](https://packages.debian.org/trixie/depthcharge-tools) 0.6.2-2
  (its `boards.ini` contains a Magneton entry under Corsola/Steelix).
- Considered and not adopted: Cadmium (separate kernel/loader trees, no Magneton
  evidence), live-build (adds a live root to maintain; not needed for netboot),
  Calamares (no evidence that d-i is unsuitable).
- No third-party code was copied. Firmware keeps Debian's redistribution terms;
  the project GPL does not relicense it.

## Input evidence

- Debian trixie InRelease verified with gpgv and the Debian archive keyring
  (archive key B8E5F13176D2A7A75220028078DBA3BC47EF2265, stable-release key
  41587F7DB8C774BCCF131416762F67A0B2C39DE4). It binds the versioned
  images/SHA256SUMS (SHA256
  `5bef083e20b874b76404aa67a5dcfd21b601de1d9c40cbeb65463cd869f9ff4b`), which
  binds the compressed image.
- Compressed image SHA256 `5b2097555cbbcdc054a34c01735cb4c399b2b0b812e0e8070a369c103ac43481`;
  raw 999,997,440 bytes, SHA256 `16339082d1332a7156dd0100fa27a7b588f29e9df87c911a86cba63442f496cb`.
- Debian's own embedded command line is `kern_guid=%U --- quiet` (IPv6 is not
  disabled). TillyOS replaces it with the signed command line described above.
- Pins live in [installer.lock.json](../systems/chromebook_corsola/installer.lock.json).
  Update them only after authenticating Debian release metadata. A pin missing
  from the mirror fails; there is no fallback to "current".
