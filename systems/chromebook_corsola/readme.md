# Magneton Debian Installer integration

TillyOS supports only the Lenovo IdeaPad Slim 3 Chromebook 14M868 (82XJ),
board Magneton, MediaTek MT8186 / Corsola, with its original Depthcharge
firmware. The directory name is kept for continuity; it does not imply support
for other Corsola devices.

- `installer.lock.json`: pinned official Debian d-i graphical depthcharge image
  (the text medium uses the same image with `DEBIAN_FRONTEND=newt`).
- `installer/kernel.lock.json`: generated pins for the Debian backports kernel
  udebs, replacing the official initrd's kernel modules while keeping its d-i
  userland, and for the same kernel's `linux-modules` package, from which only
  `reset-gpio` (Wi-Fi power sequence, not in any udeb) is added.
  Regenerate with `tillyos installer pin-kernel <abi>`.
- `installer/firmware.lock.json`: pinned Debian `firmware-mediatek` package.
- `installer/cursor.lock.json`: pinned Debian `adwaita-icon-theme` package; its cursors make the graphical installer's pointer larger.
- `installer/overlay/`: files appended to the d-i initrd: the graphical-to-text
  frontend fallback (`usr/lib/debian-installer.d/S63tillyos-frontend`), `preseed.cfg` (loads
  `partman-cros` and `depthcharge-tools-installer`, enables non-free-firmware,
  offers the `tillyos` recipe with an 8 GiB swap partition; no personal or disk
  answers), two
  installation-medium protection hooks, the hook that installs the pinned
  firmware package into the target, the hook that installs the upstream
  depthcharge-tools Steelix `dt-compatible` fix, and the hook that installs the
  reviewed MT8186 SOF UCM profile (`usr/share/tillyos/ucm2/PROVENANCE`) and
  registers the pinned sound card and CPU SVS kernel fixes in
  `usr/share/tillyos/dkms/` (each tree has a PROVENANCE) with Debian DKMS.
  The kernel hook enables trixie-backports for the target kernel and installs
  the kernel-only APT preference file.
  The keyboard rule maps the built-in top row to F1–F10 for text console
  access, and the keyboard hook copies that rule into the target.
  The `/tmp` hook masks `tmp.mount` in the target so `/tmp` stays on disk.
  `usr/lib/tillyos/medium.sh` identifies the booted medium for the hooks; on
  diagnostic media `S12tillyos-log` starts `diagnostic-volume.sh`. It mounts
  the medium's `TILLYOSLOG` partition and runs the static Rust snapshot
  writer until `99tillyos-log.sh` stops it before reboot.
- `basesystem/`: the Magneton hardware policy `tillyos-basesystem` installs, laid
  out at its installed paths: the `mediatek-cpufreq` module load, the schedutil
  rate limit, DAMON_STAT off, s2idle with the EC sleep-timeout unit, the internal microphone WirePlumber script and the
  Xorg display selection.
- `magneton-compatibles.txt`: root DT compatibles that identify Magneton, shared
  by the Rust tool and the shell diagnostics.

Audio is not blocked. Abnormal speaker noise was reported downstream; fix its
cause rather than hiding it, and test speakers attended at low volume.

See [the installer documentation](../../docs/DEBIAN-INSTALLER.md) and
[hardware status](../../HARDWARE.md).
