# TillyOS Debian Installer for Magneton

TillyOS's installer is the **official Debian 13 ARM64 Debian Installer**
(graphical frontend, with Debian's text frontend as fallback) for Depthcharge,
with a small Magneton overlay. Debian supplies the
kernel, installer, partitioning, account creation, package selection and the
installed system's boot/update tooling. TillyOS adds only what Magneton needs.

Physical installation of the released image is tracked in
[#8](https://github.com/macg4dave/TillyOS/issues/8). Use the
[physical test plan](#physical-test-plan) below, and keep your current
installation and recovery media until it passes.

## What is in the image

| Component | Source | Notes |
| --- | --- | --- |
| Installer userland | Debian d-i `20250803+deb13u8` cdrom/gtk/depthcharge image (Debian's offline installer flavour; graphical, also contains the newt and text frontends) | Pinned in [installer.lock.json](../systems/chromebook_corsola/installer.lock.json); original kernel modules and udeb records removed |
| Kernel, module udebs and device trees | Debian trixie-backports `7.3.4-1~bpo13+1` | ABI `7.3.4+deb13-arm64`; 29 udebs pinned in [kernel.lock.json](../systems/chromebook_corsola/installer/kernel.lock.json), including Magneton `sku393216/7/8` DTBs |
| Wi-Fi power-sequence reset driver | Debian `linux-modules-7.3.4+deb13-arm64` (same kernel build) | Pinned in kernel.lock.json; only `reset-gpio.ko.xz`, which no Debian udeb ships, is copied unchanged into the initrd ([third physical boot record](https://github.com/macg4dave/TillyOS/blob/0e29cf15362bee536fdcbe3d5310f75f66d33014/HARDWARE.md#tillyos-d-i-image-third-physical-boot-734-2026-12-02)) |
| Firmware | Debian backports `firmware-mediatek 20260916-1~bpo13+1` | SHA256-pinned in [firmware.lock.json](../systems/chromebook_corsola/installer/firmware.lock.json); copied into the installer initrd and installed in the target |
| Installer cursor | Debian `adwaita-icon-theme 48.1-1` | SHA256-pinned in [cursor.lock.json](../systems/chromebook_corsola/installer/cursor.lock.json); only its cursors are copied into the initrd, and the graphical frontend uses them at 48 px instead of X's 16 px core cursor |
| Installer banner | TillyOS [banner masters](../images/banners/) | Rendered at build time over Debian's `logo_debian.png` and `logo_debian_dark.png` ([BRANDING.md](BRANDING.md#decisions)) |
| Package archive (DVD) | Debian trixie and trixie-backports, every TillyOS package | Partition 2 is an ISO 9660 Debian archive with the base system, standard utilities, GNOME and Xfce, the SSH server and client, laptop and English tasks, backports kernel, headers and DKMS toolchain, firmware, all installer components, every TillyOS package, the app collections and ShellMate. Debian packages are SHA256-pinned in [dvd-packages.lock.json](../systems/chromebook_corsola/installer/dvd-packages.lock.json) by `tillyos installer pin-dvd` ([dvd.rs](../crates/tillyos/src/dvd.rs)) |
| ChromeOS partitioning | Debian `partman-cros` (from the medium) | Overlay offers a `tillyos` recipe: two 512 MB kernel slots, an ext4 root and swap of up to 8 GiB (at least 1 GB on small disks) |
| Target boot and kernel updates | Debian `depthcharge-tools-installer` / `depthcharge-tools` | Signed with the public ChromeOS developer keys, as Debian does |
| Audio UCM | TillyOS overlay | Installs the MT8186 SOF profile from alsa-ucm-conf PR #814 with the Magneton digital mic receiver setting |
| Internal mic gain | `tillyos-basesystem` WirePlumber script | Uses the ChromeOS Magneton calibration of +19 dB for the internal mic when the user has no saved input level |
| GNOME Camera | Camera desktop launcher | Uses software VP8 playback and avoids DMA-BUF graphics offload in Camera on Magneton. The launcher appears when Debian installs GNOME Camera |
| Sound card kernel fixes | Debian `dkms` + pinned upstream sources | Registers the IT6505 audio series (v9, unmerged), the 7.3.6 stable `snd-soc-mtk-common` fixes and a SOF core fix that keeps the speaker working after suspend with the DSP's SOF 2.0 firmware before the kernel is installed, so DKMS builds them for 7.3.4 before the first boot image. Other kernels build nothing and have no sound card |
| CPU SVS | Debian `dkms` + v7.3.4 `mtk-svs` with two TillyOS patches | Gives the MT8186 CPU and CCI banks the DT thermal zones ChromeOS uses and leaves the GPU bank out, because its readings on Magneton were invalid. SVS then trims CPU voltages per chip. Other kernels build nothing and keep stock SVS, which fails to probe |
| Built-in keyboard | TillyOS udev rule | The ten keys after Esc send F1–F10 in physical order in d-i and in the installed system |
| CPU thermal limits and sensor calibration | `tillyos-kernel-magneton` kernel hooks in `/usr/share/kernel/post{inst,rm}.d` run `tillyos hardware magneton-dtb`; a udev rule starts `tillyos-magneton-dtb.service` when the efuse appears | Copies the kernel's MediaTek DTBs to `/boot/dtbs/VERSION`, which depthcharge-tools prefers, and changes only the Magneton ones. The CPU thermal zones get MediaTek's MT8186 power allocator limits (58 °C switch-on, 82 °C control, 103 °C critical, 1500 mW), and udev selects `power_allocator` for them. LVTS and SVS read thermal calibration from efuse 0x1bc instead of the upstream cells, which miss it, but only if that machine's efuse holds a valid block there. The installer cannot read the efuse, so the service adds the calibration on the first boot, after depthcharge-tools has marked the boot good, and writes a new boot image only when the trees changed ([#101](https://github.com/macg4dave/TillyOS/issues/101)) |
| CPU frequency scaling | `tillyos-basesystem` `modules-load.d` policy | Loads Debian's `mediatek-cpufreq` at boot in the installed system; udev cannot autoload it. Gives both CPU clusters `schedutil` policies, CCI devfreq and CPU thermal cooling. The installer loads it itself at startup (`S35tillyos-cpufreq`) |
| DAMON_STAT | `tillyos-basesystem` `tmpfiles.d` policy | Stops the memory-access statistics Debian's kernel starts at boot. Nothing on the desktop reads them and its `kdamond` thread used about 8% of a core. An empty `/etc/tmpfiles.d/tillyos-magneton-damon.conf` keeps it running |
| Thrashing protection | `tillyos-basesystem` `tmpfiles.d` policy | Sets the multi-gen LRU's `min_ttl_ms` to 1000, the kernel documentation's value for desktops without oomd. When pages used in the last second no longer fit in RAM and zram, the OOM killer ends the process with the highest `oom_score` instead of the desktop freezing while it thrashes the eMMC swap. An empty `/etc/tmpfiles.d/tillyos-magneton-mglru.conf` keeps the kernel default (off) |
| Runaway memory use | `tillyos-basesystem` depends on Debian's `systemd-oomd` and adds two drop-ins | Debian's defaults end the app with the most memory pressure in a user session after 20 s above 50%. TillyOS also turns on swap-based killing (`ManagedOOMSwap=kill` on the root slice) at 50% of swap, so a leak is ended once zram is full and about 2 GiB has reached the eMMC, instead of filling the 8 GiB swap partition. Override in `/etc/systemd/oomd.conf.d` and `/etc/systemd/system/-.slice.d` |
| Swappiness | `tillyos-basesystem` `sysctl.d` policy | Sets `vm.swappiness` to 100 (Debian: 60), the kernel's value for swap that costs the same as file I/O. zram swap costs less and the eMMC swap partition the same as the files beside it, so reclaim no longer favours application memory over the page cache. Override in `/etc/sysctl.d/60-tillyos-magneton-swap.conf` |
| ModemManager | `tillyos-basesystem` postinst | Magneton has no mobile-broadband modem. Disabled once, at installation and on upgrade from 0.5.0; `systemctl enable --now ModemManager` for a USB modem is kept |
| Suspend to idle | `tillyos-basesystem` sleep policy and `tillyos-cros-ec-sleep-timeout.service` | Selects s2idle, because deep suspend ends in an EC power-off on Magneton, and turns off the EC sleep-hang timer before each suspend so the EC does not reset the AP |
| Compressed RAM swap | `tillyos-basesystem` and Debian's `systemd-zram-generator` | Uses Zstandard compression, with a zram device sized to half of RAM up to 4 GiB. The disk swap partition is available at a lower priority. The settings are a drop-in (`zram-generator.conf.d/50-tillyos-magneton.conf`), because Debian's package owns the main file. Local settings go in a later-sorting file in `/etc/systemd/zram-generator.conf.d/` |
| `/tmp` on disk | TillyOS hook (`systemctl mask` link) | Masks Debian 13's tmpfs `tmp.mount` in the target, so `/tmp` lives on the root filesystem instead of taking RAM. Undo with `systemctl unmask tmp.mount` and a reboot |
| Medium protection | TillyOS overlay (two partman hooks) | Installation medium is made read-only and hidden from partitioning |

The hostname prompt offers an editable `tillyos-<digits>` suggestion even
when DHCP or DNS supplies a name. An explicit hostname takes precedence.
The software screen lists GNOME and Xfce as separate checked choices.
The shared desktop task runs automatically. The installer applies these
defaults before asking about optional applications. There are no predefined
users, passwords or autologin.

Media layout: GPT; partition 1 is a 256 MiB ChromeOS kernel partition (priority 1,
tries 1, successful 1) holding Debian's signed FIT with the TillyOS initrd;
partition 2 is the package archive (ISO 9660, volume `TILLYOS_13_ARM64`), with
GPT bit 63 set so Windows does not assign it a drive letter. The image is sized
to its contents and the build refuses anything over 15,000,000,000 bytes, so it
always fits a "16 GB" USB stick or SD card. No UEFI or GRUB boot path.

"DVD" is only the name: the image is written to a USB stick or SD card like any
other disk image. **No network is needed.** An early preseed command
([dvd-medium.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/dvd-medium.sh))
finds the package partition on the disk the firmware booted (by `kern_guid`),
mounts it at `/cdrom` and records it for Debian's `cdrom-detect`, as a USB
"hybrid" disk. debootstrap, anna and apt-setup then use it as Debian's own
DVDs are used. Because `/cdrom` is already mounted, Debian's `cdrom-detect`
exits before queuing `apt-cdrom-setup`, `apt-mirror-setup`, `eject-udeb` and
`trixie-support` for anna, so the hook queues them with `anna-install`.
Without `apt-cdrom-setup`, "Configure the package manager" has no source for
the medium and fails, and the Software selection cannot run.

The installer takes packages **only** from the medium, with or without a
network: the preseed answers "Use a network mirror?" with no and selects no
update services, so "Configure the package manager" adds just the medium.
(On Magneton on 2026-12-04 this step quit to d-i's main menu and nothing
could be installed afterwards: `apt-cdrom-setup` had not been loaded, see
above.) Near the end,
[09tillyos-debian-sources.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/finish-install.d/09tillyos-debian-sources.sh)
gives the installed system `/etc/apt/sources.list.d/debian.sources` with
Debian trixie, trixie-updates and trixie-security from `deb.debian.org` and
`security.debian.org`, and Debian's own hook then disables the medium's
`cdrom:` entry. Updates and other languages come from there after installation.

The installer installs and enables `unattended-upgrades` from the DVD without
prompting. The installed system can fetch Debian security updates once it is online.
The installer declines Debian's package-usage survey.

The builder resolves GNOME and Xfce separately with recommendations enabled.
The [temporary APT preferences](../systems/chromebook_corsola/installer/overlay/usr/share/tillyos/installer/held-back.pref)
exclude selected extras such as LibreOffice. The builder checks each desktop
against the finished archive. While tasksel runs, a
[second preference](../systems/chromebook_corsola/installer/overlay/usr/share/tillyos/installer/prefer-medium.pref)
takes every package the DVD has from it, even when Debian's archive has a
newer update, so only packages missing from the medium are downloaded.
Before tasksel, the installer has APT plan every offered task in the
installation language, KDE Plasma included, with and without that
preference. It keeps the preference only when both plans install the same
packages, so a package only Debian's archive has never fails or is left out
for want of a newer version than the DVD has. The installer removes both
preferences after tasksel. It installs each selected application separately so failed downloads can
be retried in TillyOS Software Centre.

### Wireless validation

The three Magneton device trees in the 7.3.4 FIT share one installer initrd.
It carries the MediaTek eMMC and SDIO host, USB, display and I²C HID drivers,
the Chrome EC keyboard driver and the MT7921S Wi-Fi driver. The installed
kernel supplies Panfrost, the MT8186 audio DSP and SDIO Bluetooth drivers.
Driver coverage is checked against OF aliases for enabled nodes, built-in
aliases and bus-specific aliases such as SDIO. The
[7.3.4 driver audit](https://github.com/macg4dave/TillyOS/issues/25#issuecomment-7447510933)
records the exact image and the comparison with the installed kernel.

Current wireless gate: validation requires the SDIO-specific `mt7921s`,
`mtk-sd` and `reset-gpio` modules, uses Debian kmod with `--show-depends`
against the image's indexes to check their complete dependency chains, and
resolves the driver's supported SDIO alias and `auxiliary:reset.gpio`. It also
checks nonempty `regulatory.db` and its signature. It verifies executable
`wpa_supplicant` in the initrd or in the DVD's pinned `wpasupplicant-udeb`,
including the installer package index entry on DVD. On DVD it also requires
the preseed's `anna/choose_modules` to load `wpasupplicant-udeb`: without
`wpa_supplicant`, netcfg offers only a WEP key, with no WPA/WPA2 choice and
so no DHCP over Wi-Fi. Installer media with a diagnostic log volume
enable Debian's `network-console`. Once the network is up,
`ssh installer@<address>` (password `tillyos`) opens the running installer.
Standard media without that volume leave installer SSH off. The installed
system uses its own accounts and SSH settings.

In all three Magneton DTBs the validator checks the enabled four-bit SDIO host, interrupt
capability, power-sequence phandle and the power sequence's `reset-gpios`
(no `resets`). With 7.3.4, that `reset-gpios` binding needs `reset-gpio`;
without it the first 7.3.4 image found no network card on Magneton.
Results are in `reports/validation/wireless.json`. The alias is upstream driver
support, not a physical measurement of this Chromebook's SDIO identifiers.
RFKill state, enumeration, scanning and connection still require physical logs.

## Build

```
docker compose build dev packages
docker compose run --rm -T packages
docker compose run --rm -T dev make installer-build OUTPUT=build/images/tillyos-installer
```

On x86-64 hosts, use `cross-packages` instead of `packages`: it cross-builds
the ARM64 Debian packages natively. Nothing in the build runs under ARM64
emulation.

### TillyOS packages

Every installation gets every TillyOS package, with no opt-out and no
question: `tillyos-branding`, `tillyos-wallpapers`, `tillyos-plymouth-theme`,
`tillyos-settings`, `tillyos-tools` and `tillyos-archive`, that is every binary package in
[debian/control](../debian/control). `make packages` builds them into
`build/packages`. The installer build stops at once unless each is there
exactly once at the `debian/changelog` version with matching Debian control
metadata, puts them in the DVD pool, lists their names in the initrd
(`/usr/share/tillyos/installer/packages`) and records their SHA-256 in
`reports/source.json`; the validator checks the list and that the medium's
index offers each package at that version.
[07tillyos-packages.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/finish-install.d/07tillyos-packages.sh)
installs them by name with `apt-install` at the end of the installation,
after tasksel has installed the desktop, from the DVD medium with their Debian
dependencies. The app collections (`make apps-packages`) and ShellMate (`make
shellmate-package`) are also on the medium. ShellMate installs offline. The
collection packages describe applications downloaded during online installation.
The GNOME Keyboard menu is enabled at first login.
The Plymouth theme is installed but not selected (its own gate is in the
[roadmap](../ROADMAP.md)).

`tillyos-archive` adds the signed [TillyOS archive](APPS.md#the-tillyos-apt-archive)
to the target's APT sources. Then
[08tillyos-shellmate.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/finish-install.d/08tillyos-shellmate.sh)
installs [ShellMate](SHELLMATE.md) from it at its current version. That step
is not fatal: without the archive the installation finishes with plain Bash.
Target inspection requires `shellmate` and its `/etc/bash.bashrc` diversion.

Debian's **Software selection** screen offers only:

- Debian desktop environment, with GNOME (the default) and Xfce;
- SSH server (checked);
- KDE Plasma when Debian is reachable.

With a connection, the [pre-pkgsel hook](../systems/chromebook_corsola/installer/overlay/usr/lib/pre-pkgsel.d/10tillyos-apps.sh)
asks about [optional software](APPS.md) before desktop selection.
Standard utilities, laptop and language tasks remain automatic.
The installed system receives the TillyOS archive
from the finish-install package hook.

The `tillyos installer build` command ([crates/tillyos](../crates/tillyos/src/media.rs))
acquires the pinned Debian image (see [input evidence](#input-evidence)), replaces
its kernel modules and udeb status records with the pinned backports udebs,
runs `depmod`, appends the overlay with standard `cpio` and compresses with xz
CRC32. Debian's `depthchargectl build --board arm64-generic` builds the FIT
and signs with the public developer keys and the TillyOS command line (below).
Installer downloads use HTTPS with curl's configuration file disabled.
Curl still honours proxy settings supplied through the environment.
Staging follows overlay and firmware symlinks. A dangling link or directory
cycle stops the build and identifies the source path.

Outputs: `tillyos-magneton-debian13-dvd-installer-arm64.img`,
`.img.zst`, `SHA256SUMS` and `reports/` (source identity, input pins, initrd file
list, d-i udeb status, host tool versions, FIT description, kernel verification,
validation JSON). Every build passes `tillyos installer validate`
([validate.rs](../crates/tillyos/src/validate.rs)) before it is published.
The three Magneton DTBs must cover all supported SKU compatibles, and
each must be referenced by its matching FIT boot configuration.
Native ARM64 CI builds and tests the same way; see [DEVELOPMENT.md](DEVELOPMENT.md).

### Signed kernel command line

`kern_guid=%U console=tty0 dpms=false consoleblank=0 --- quiet`
(defined once in [policy.rs](../crates/tillyos/src/policy.rs)).

- `dpms=false` disables Xorg display power management and `consoleblank=0`
  keeps text consoles awake. Both apply only during installation.
- `console=tty0` is required. Magneton's DTB sets `stdout-path = "serial0:115200n8"`;
  without an explicit console Linux makes that internal UART the system console,
  d-i runs there, and the screen shows only a blinking cursor. This was seen on
  the physical Chromebook with the first images (see [HARDWARE.md](../HARDWARE.md)).
  The post-base hook writes the target's `/etc/kernel/cmdline` before
  depthcharge-tools builds the first kernel image. Debian's update hooks reuse
  that file. It provides the internal console and quiet logging. The boot tools add the root and slot identifiers.
- The validator rejects media whose signed command line lacks any required
  parameter.

### Installer power settings

The installer loads the LVTS thermal driver from the pinned kernel package.
On Magneton it uses the same 58 °C and 82 °C passive trips as the installed
system and keeps Debian's 100 °C critical shutdown. Both CPU clusters request
the highest frequency allowed by thermal throttling only when all five CPU
zones have sensors below 82 °C, cooling devices and the power allocator.
Otherwise the kernel keeps its default CPU governors. Before the online
package checks, the installer uses the DVD's `iw` to turn off wireless power
saving. These choices expire on reboot.

### Graphical installer and text fallback

The medium is built from Debian's graphical (GTK) Depthcharge image, which
also contains Debian's text frontends. Debian chooses the frontend at
startup and TillyOS adds one hook:

- Debian (rootskel `S60frontend`) uses the text frontend when the installer
  console is not a virtual terminal (a serial console), when there is no
  framebuffer, or with less than 534 MB of memory. Magneton's signed
  `console=tty0` makes the internal display the installer console.
- Otherwise Debian starts Xorg (rootskel-gtk `S62Xorg`) and selects the
  graphical frontend even if X fails. TillyOS's
  [S63tillyos-frontend](../systems/chromebook_corsola/installer/overlay/usr/lib/debian-installer.d/S63tillyos-frontend)
  then checks that Xorg is running and its display socket exists. If either is
  missing it switches to newt (or plain text) instead of leaving a blank
  screen. The chosen frontend is logged to the kernel log as
  `tillyos: installer frontend <name>`.
- If X hangs rather than exits, no hook can help: build the text medium with
  `tillyos installer build --text <dir>`
  (`make installer-build INSTALLER_FLAGS=--text OUTPUT=...`). It is the same
  image with `DEBIAN_FRONTEND=newt` on the signed command line, before `---`,
  so it applies only to the installer. Depthcharge has no boot menu for
  choosing parameters, so this is a separate medium.

The graphical initrd is larger: the signed kernel body is 204,779,520 bytes
(first graphical build, 2026-12-03), inside the medium's 256 MiB kernel
partition and Corsola Depthcharge's 512 MiB kernel load area (`KERNEL_START=0xD0000000`,
`KERNEL_SIZE=0x20000000`). The build fails if the image does not fit the
partition.

Debian's graphical initrd also includes `sound-modules` (for speech
synthesis). TillyOS does not include it: those stock MT8186 drivers give no
Magneton audio without the DKMS fixes, and d-i's alsa-utils startup raises
mixer levels next to the unprotected RT1019P amplifier. Installer speech
synthesis is therefore unavailable until the fixed drivers are in the
installer and an attended test has passed. `speakup-modules` (console screen
reader) is included.

The validator requires the graphical frontend, Xorg, `S62Xorg` and both text
frontends in every medium.

### Installation details

Below the graphical progress bar, **Latest step** names the most recent
package or TillyOS step and, after 20 seconds, how long ago it started.
Building the kernel fixes during **Installing TillyOS packages and hardware
support** takes several minutes on Magneton.

Select **Show installation details** below the graphical progress bar to
follow package operations. The open panel uses the free height below the
progress bar, down to the buttons. Scroll up to pause following and back
down to resume. The panel remembers its open state across stages in the
same frontend. **Hide installation details** collapses it.

The build compiles [a GTK 2 module](../systems/chromebook_corsola/installer/progress-log.c)
for ARM64. It recognises the progress bar and read-only entry in Debian's
cdebconf frontend. It displays selected events from the last 64 KiB of
syslog, omitting raw messages, repository URLs and credentials. TillyOS
maintainer scripts announce long steps with `TillyOS: <step>` lines, which
the panel shows only when they contain no `/`, `:` or `@`. Use the console
for the full log.

### Text consoles

The ten built-in top-row keys after Esc act as F1–F10. The installer shows
the current TillyOS setup step and names each optional application while it
installs. Console 4 follows `/var/log/syslog`. A large download can run
for several minutes between log entries.

| Installer | Live log | Shell | Return to installer |
| --- | --- | --- | --- |
| Graphical | Ctrl+Alt+F4 | Ctrl+Alt+F2 | Alt+F5 |
| Text | Alt+F4 | Alt+F2 | Alt+F1 |

From GNOME, press **Ctrl+Alt+F3** for a text login.
On the installed system, removing
`/etc/udev/rules.d/99-magneton-function-keys.rules` and rebooting restores the
original media keys.

### Diagnostic image

`make installer-build` includes the 128 MiB FAT32 `TILLYOSLOG` volume by
default for graphical and text test builds. With the CLI, use
`tillyos installer build --debugvol <dir>` and add `--text` for the text
frontend. Release builds set `DEBUGVOL=` and ship with two partitions.

`tillyos installer build --diagnostic <dir>` builds the same media with two
additions, for diagnosing problems on the device. It keeps the graphical
frontend, so once X starts it covers the kernel messages on the text console;
the log partition still receives them.

- The signed command line has `loglevel=7 ignore_loglevel` instead of `quiet`
  (every kernel message prints over the installer screen) and `tillyos.log`.
- A third partition: 128 MiB FAT32, Microsoft basic data type, label
  `TILLYOSLOG`, which Windows mounts like a USB stick partition.

`tillyos.log` makes [S12tillyos-log](../systems/chromebook_corsola/installer/overlay/usr/lib/debian-installer-startup.d/S12tillyos-log)
start [diagnostic-volume.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/diagnostic-volume.sh)
in the background. It waits for `TILLYOSLOG` on the same disk as the booted
medium (identified by `kern_guid`, with the helper shared with the medium guard;
another disk's `TILLYOSLOG` is ignored) and creates a `boot-N` folder.
The static ARM64 Rust writer refreshes that folder every 3 seconds with
`syslog.txt` (installer and kernel messages), `dmesg.txt`,
`modules.txt`, `ps.txt`, `blocked.txt` (kernel stacks of processes stuck in
uninterruptible sleep), `uptime.txt`, `partman.txt`, and from the target
`apt-term.txt`, `apt-history.txt` and `apt-sources.txt`, syncing after each
copy (files are rewritten only when they change). It covers the whole
installation: when partitioning starts, the medium guard leaves the log
partition writable and protects the rest of the medium (see below), and
[99tillyos-log.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/finish-install.d/99tillyos-log.sh),
the last finish-install hook, stops the writer (final copy, unmount) before
the reboot. d-i itself also saves the complete installer logs to
`/var/log/installer` in the installed system.

The validator identifies the variant from the exact signed command line and
requires the log partition (FAT32, label `TILLYOSLOG`) whenever log capture is
enabled. `reports/build-report.txt` identifies the variant. The installed system uses its
own command-line file, so verbose logging and the logging marker stay on the
installer medium.

`tillyos test smoke` boots the test image from virtual USB storage and verifies
log readback. `tillyos test install` boots standard or graphical `--debugvol`
media with FAT logging disabled in the guest so it can check that the medium
stays byte-identical.

Reading the logs: after a failed attempt, plug the drive into Windows and open
the `TILLYOSLOG` drive. Windows may offer to format the other (Linux)
partitions: choose **Cancel**. Copy the newest `boot-N` folder.

## Installation-medium protection

[01tillyos-media.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/partman/init.d/01tillyos-media.sh)
runs before partman scans disks. It finds the partition whose PARTUUID equals the
firmware's `kern_guid` (lower-cased for blkid), requires exactly one match and
sets that disk and its partitions read-only. If the medium cannot be uniquely
identified, partitioning is refused (partman-base 237 aborts on a failing init hook).
While the diagnostic log writer is running on this medium, its `TILLYOSLOG`
partition and the whole-disk device stay writable (a read-only disk makes
every partition read-only); the kernel and package partitions are still
read-only and partman still never sees the disk. Media without log capture
are unchanged.
[31tillyos-media-hide.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/partman/init.d/31tillyos-media-hide.sh)
runs after Debian's `30parted` and uses partman's own `CLOSE` to drop the medium
from partman's device list, because libparted still lists read-only disks and
`partman-cros` would otherwise try to change its flags. Kernel read-only
protection stays as a second safeguard.

## Kernel updates and rollback

The installer and initial target kernel use Debian trixie-backports. Owner logs
from the 6.12.117 image show netcfg blocked in MT7921S startup; that kernel lacks
upstream fix `fbce6136da0a` (firmware freeze during startup). The 7.3.4
diagnostic image also needed the separately bundled `reset-gpio` module before
its Wi-Fi card appeared. With both changes it reached the Debian mirror on
Magneton. The [fourth physical boot record](https://github.com/macg4dave/TillyOS/blob/0e29cf15362bee536fdcbe3d5310f75f66d33014/HARDWARE.md#tillyos-d-i-image-fourth-physical-boot-and-emmc-install-2026-12-02)
identifies the tested image.

During installation, the DVD supplies the pinned Debian backports kernel.
Before reboot, the `tillyos-kernel-magneton` package takes over its exact image,
modules and header dependencies. The installer removes Debian's generic
kernel metapackages and switches to the TillyOS APT policy. The policy accepts
kernel builds from the signed TillyOS archive and keeps previous images and
modules available for Depthcharge. Ordinary Debian packages continue to
update from their configured sources. Use `apt upgrade` to allow dependencies
for a new kernel ABI to be installed. With `apt-get`, use
`apt-get upgrade --with-new-pkgs`.

Regenerate the kernel pin deliberately with `tillyos installer pin-kernel <abi>`.
It verifies Debian's InRelease using `gpgv` and the archive keyring, then verifies
the installer package index hash and resolves the module set and dependencies.
Each selected udeb must declare a version and a valid `.udeb` filename.
It also verifies the `main/binary-arm64` index and pins `linux-modules-<abi>`,
which must have the udebs' version; the build copies only
`EXTRA_INSTALLER_MODULES` ([policy.rs](../crates/tillyos/src/policy.rs)) from it
and fails if a udeb starts shipping one of them (then remove it from the list).
The command replaces the lockfile atomically after generating the complete
replacement. Review the generated lock, rebuild and repeat emulated and physical
tests.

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

See [Magneton kernel releases](MAGNETON-KERNEL-RELEASE.md) for the physical
release gate and how to migrate an existing installation.

## Write the image (Windows, Rufus)

1. Download the CI artifact (or build locally) and verify it:
   `cargo run --locked --bin tillyos -- image download --run-id <run-id>`, then
   `cargo run --locked --bin tillyos -- image decompress build/images/github-<run-id>`.
   Decompression checks the raw SHA256 in `SHA256SUMS`.
2. Use the standalone Rufus download from [rufus.ie](https://rufus.ie/), rather
   than the Microsoft Store build. The Store build cannot use Windows VDS to
   delete existing partitions before rewriting the image
   ([upstream explanation](https://github.com/pbatard/rufus/issues/2947)).
   In Rufus, select the external USB SSD/stick/microSD **by its exact model and
   size**, choose the raw `tillyos-magneton-debian13-dvd-installer-arm64.img`, and
   accept "DD image" mode if asked. This erases that external device only.
3. On the Chromebook (developer mode, USB boot already enabled for your earlier
   Debian image), connect the drive and press **Ctrl+U** at the developer screen.

If rewriting fails with `Access is denied`, preserve any diagnostic logs first
and close Explorer windows, terminals and applications using that drive. Keep
the Rufus log, including whether VDS was available. Windows restricts raw disk
writes into mounted volumes unless they are locked or dismounted
([Microsoft documentation](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-writefileex)).
The installer-data partition's no-drive-letter flag does not prevent filesystem
mounting; diagnostic media also expose the separate FAT32 `TILLYOSLOG` volume.
Switching Rufus builds is a diagnostic step, not a verified fix for every access
denial. Do not accept Windows format prompts or change ChromeOS kernel types or
boot attributes to make the drive look like an ordinary Windows disk.

## Physical test plan

Do these in order. Post each result (Pass/Fail/Partial, with photos or log
excerpts and the image SHA256) as a comment on the GitHub issue for that test
(fresh installation [#8](https://github.com/macg4dave/TillyOS/issues/8), installer display [#9](https://github.com/macg4dave/TillyOS/issues/9), medium protection
[#10](https://github.com/macg4dave/TillyOS/issues/10), kernel update [#11](https://github.com/macg4dave/TillyOS/issues/11)), and update the component's line in
[HARDWARE.md](../HARDWARE.md) if its state changed. Stop at the first failure
and open a [bug report](https://github.com/macg4dave/TillyOS/issues/new?template=bug-report.yml).

**A. Boot and environment (non-destructive; back out before writing)**

1. Ctrl+U boots the external drive and the graphical d-i "Select a language"
   screen appears on the internal display. If the text installer appears
   instead, open the shell (step 2) and record `dmesg | grep tillyos:` and
   `tail -n 50 /var/log/Xorg.0.log`. If the screen stays blank, boot the
   `--text` medium and report it.
2. The built-in keyboard and touchpad work in the graphical installer.
   Ctrl+Alt+F2 opens the installer shell and Alt+F5 returns to it (text
   medium: Alt+F2 and Alt+F1). Record `dmesg | grep tillyos:`; expect
   `tillyos: installer frontend gtk`.
3. Language, location and keyboard steps complete.
4. At **Network setup**, choose **Continue** for Wi-Fi or Ethernet, or
   **Skip** to install offline. Both paths ask for a hostname. You can
   connect from Settings after installation.
5. Continue to "Partition disks" and choose manual partitioning. Confirm the
   external installation drive is **not** listed and the eMMC is. **Do not
   write anything.** Press Go Back, switch to a shell with Alt+F2, and run
   `cat /run/tillyos-install-medium; lsblk -o NAME,SIZE,RO,TYPE,TRAN`.
   Expect the installation drive with RO=1 and `mmcblk0` with RO=0. Power off.

**B. Install to a spare external disk (erases only that spare disk)**

6. Attach a *second* external USB disk. Run the full install with your own
   hostname, user, password and time zone. Choose guided partitioning on the
   spare disk with the recipe **"tillyos"** (two ChromeOS kernel partitions, an
   ext4 root and an 8 GiB swap partition). Software selection lists only
   GNOME, Xfce, SSH server and, online, KDE Plasma. Choose a
   desktop (GNOME first; Xfce and KDE as alternatives).
7. The install finishes without a bootloader (`depthcharge-tools-installer`) error.
8. Remove the installer drive. Ctrl+U boots the spare disk; you can log in with
   the account you created; NetworkManager connects over IPv4 and IPv6.
9. A cold boot (full power off) and a reboot both work.
10. Record: `uname -r`, `tr -d '\0' </proc/device-tree/model`,
    `sudo depthchargectl list`, `ls /dev/dri`, `glxinfo -B` (package `mesa-utils`),
    touchpad, top-row F1–F10 and Ctrl+Alt+F3 console access, brightness through
    desktop settings, battery (`upower -d`), Bluetooth and
    suspend/resume. Audio: `aplay -l` lists `sof-mt8186_rt1019_rt5682s`; test
    headphones first and speakers attended at low volume. In a new GNOME
    account, check that the internal mic starts at +19 dB (about 207% on the
    PulseAudio scale), then change its level and verify it is saved across a
    login. Record speech in GNOME Camera from the application menu and confirm
    the clip has visible video and intelligible audio.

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

Open installer work is tracked in issues labelled [`area: installer`](https://github.com/macg4dave/TillyOS/issues?q=is%3Aissue+is%3Aopen+label%3A%22area%3A+installer%22).

- The graphical frontend has been tested only in QEMU (virtio-gpu), not with
  Xorg on Magneton's MediaTek display driver; see the physical test plan.
- No installer speech synthesis (no sound drivers in the installer; see above).
- The installer installs only what the medium carries, in English. Other
  languages, recommendations beyond the tasks' own and Flathub apps come
  from Debian's archive after installation.
- The package set is resolved from an empty system with APT; a package only a
  rare answer needs may still be missing offline. The emulated installation
  test runs with no internet to catch these.
- Uses Debian's pinned 7.3.4 backports kernel. An earlier diagnostic image
  demonstrated display, keyboard, Wi-Fi and installation to eMMC. The latest
  overlay needs a fresh physical install. Suspend uses s2idle; lid close and idle drain are untested.
  See the [hardware evidence](../HARDWARE.md).
- Attended speaker tests passed with locally applied DKMS fixes on the owner's
  installation. The installer now registers those fixes. Speaker and microphone
  testing on a fresh installation remains pending.
- ChromeOS developer-key signing provides boot compatibility, not authenticity.
- Only the `tillyos` recipe (or manual partitioning that includes ChromeOS
  kernel partitions) produces a bootable target.

## Reuse decision and sources

- [Debian d-i graphical depthcharge cdrom image](https://deb.debian.org/debian/dists/trixie/main/installer-arm64/20250803+deb13u8/images/cdrom/gtk/depthcharge/)
  is used rather than rebuilding d-i or writing a frontend. It is Debian's
  offline flavour (`cdrom-detect`, `cdrom-retriever`), so the medium's package
  archive works the way Debian's DVDs do. The graphical
  [netboot image](https://deb.debian.org/debian/dists/trixie/main/installer-arm64/20250803+deb13u8/images/netboot/gtk/depthcharge/)
  was used until 2026-12-04 and needed a network for every installation. The text-only
    [netboot/depthcharge](https://deb.debian.org/debian/dists/trixie/main/installer-arm64/20250803+deb13u8/images/netboot/depthcharge/)
  image was used until the graphical frontend was added; the text medium now
  reuses the graphical image with a different command line, so only one Debian
  image is pinned.
- Depthcharge load limits: `src/image/Kconfig` and `configs/config.corsola` in
  [chromiumos/platform/depthcharge](https://chromium.googlesource.com/chromiumos/platform/depthcharge/).
- [partman-cros](https://packages.debian.org/trixie/partman-cros) 13,
  [depthcharge-tools-installer](https://packages.debian.org/trixie/debian-installer/depthcharge-tools-installer) 12 and
  [depthcharge-tools](https://packages.debian.org/trixie/depthcharge-tools) 0.6.2-2
  (its `boards.ini` contains a Magneton entry under Corsola/Steelix).
- Considered and not adopted: Cadmium (separate kernel/loader trees, no Magneton
  evidence), live-build (adds a live root to maintain; d-i's own offline flavour is enough),
  Calamares (no evidence that d-i is unsuitable).
- The overlay contains upstream Linux sources for its DKMS modules and upstream
  ALSA UCM files. The respective overlay directories include provenance and
  licensing notices. Firmware retains its original redistribution terms.

## Input evidence

- Backports kernel pins record the SHA256 of the archive-signed installer index.
  `linux-modules-7.3.4+deb13-arm64` `7.3.4-1~bpo13+1` (86,036,480 bytes, SHA256
  `df2a118b535e735230717512a9fe4d30b0c24a3c6e68470d5d13e9a08ddfd29a`) is pinned
  from `main/binary-arm64/Packages.xz` (SHA256
  `b9c43ae62b72b06a230ac9168333277be62ba4fb7445c0a502bd465f77e78547`), verified
  against trixie-backports InRelease (2026-12-02). Re-pinning on 2026-12-03
  (to add `speakup-modules`) found the same package under a newer index
  (SHA256 `14a37f316c1446a38a33b02a969f5ebce6466d158070f86623ac8142117c732f`).
  Its `reset-gpio.ko.xz`
  (SHA256 `0365d5f51dfeee4a149acecc9c299b6e3800c335738b24bc0fd640b69d8875c4`,
  GPL, `alias auxiliary:reset.gpio`, no dependencies) is byte-identical in the
  initrd.
  The firmware pin was updated to `20260916-1~bpo13+1` because the new MT7921
  driver declares MT7902 firmware absent from `20250410-2`; the unchanged
  validator rejected that combination. The replacement package digest was
  checked against `non-free-firmware/binary-arm64/Packages.xz`, whose SHA256
  was verified against trixie-backports InRelease with Debian's archive keyring
  (2026-12-02). Firmware copyright notices remain copied into the initrd.

- Debian trixie InRelease verified with gpgv and the Debian archive keyring
  (archive key B8E5F13176D2A7A75220028078DBA3BC47EF2265, stable-release key
  41587F7DB8C774BCCF131416762F67A0B2C39DE4). It binds the versioned
  images/SHA256SUMS (SHA256
  `5bef083e20b874b76404aa67a5dcfd21b601de1d9c40cbeb65463cd869f9ff4b`), which
  binds the compressed image.
- Graphical image `cdrom/gtk/depthcharge/arm64-generic.disk.img.gz`:
  compressed SHA256 `0c5ecf455f4aab5df61347680e322dfae34c67a968444c5288bda20de1643d34`
  (listed in that SHA256SUMS, checked 2026-12-04); raw 999,997,440 bytes,
  SHA256 `dbd47d8f83c34acb5a842d0f3dc2ba3c091eeb062d7c6e7cf204142fd8de2550`.
  Its initrd adds `cdrom-detect`, `cdrom-retriever`, `load-cdrom` and the
  ISO 9660 modules to the graphical netboot set; its data partition is an
  empty FAT volume and is not used.
- Previous graphical image `netboot/gtk/depthcharge/arm64-generic.disk.img.gz`:
  compressed SHA256 `e8881dec52580d4f87185b93d3528c10ac8f1f0b0c8c215ee12c50ea29f1aa98`
  (listed in that SHA256SUMS, checked 2026-12-03); raw 999,997,440 bytes,
  SHA256 `6be9205ca684415ac23024ac4cb4f39af0686614d79ba89f5b0f4920052606b7`.
  Its initrd has the gtk, newt and text cdebconf frontends, Xorg with the
  modesetting and fbdev drivers, and Debian 6.12 kernel udebs (replaced).
- Previous text image `netboot/depthcharge/arm64-generic.disk.img.gz`:
  compressed SHA256 `5b2097555cbbcdc054a34c01735cb4c399b2b0b812e0e8070a369c103ac43481`;
  raw SHA256 `16339082d1332a7156dd0100fa27a7b588f29e9df87c911a86cba63442f496cb`.
- Debian's own embedded command line is `kern_guid=%U --- quiet` (IPv6 is not
  disabled). TillyOS replaces it with the signed command line described above.
- Pins live in [installer.lock.json](../systems/chromebook_corsola/installer.lock.json).
  Update them only after authenticating Debian release metadata. A pin missing
  from the mirror fails; there is no fallback to "current".
