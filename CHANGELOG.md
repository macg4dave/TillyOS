# TillyOS changelog

## Unreleased

- Fix a Magneton kernel setup error that left the base system unconfigured
  and caused subsequent APT and Software Centre installs to fail
  ([#115](https://github.com/macg4dave/TillyOS/issues/115)).

- Software Centre downloads up to two upstream release files at once.
  Each download shows the percentage, size, speed and estimated time left.

- Software Centre fits the updated banner to its original proportions.
  The catalogue drops Education, Games, Blender, FreeCAD and PrusaSlicer.
  Applications already installed stay on the computer.

- Restore the Software Centre icon. GNOME and Xfce now default to keeping
  the screen awake and unlocked when idle on battery and mains power.
  GNOME no longer switches to Power Saver automatically on low battery.

- Terminal toolkit adds Micro, eza, duf, tldr (tealdeer), Lazygit, Midnight
  Commander, zoxide, ShellCheck and Broot.
- Software Centre offers FileZilla, Flameshot, GNOME Tweaks, GNOME Sound
  Recorder, Foliate, Blanket and Timeshift as optional apps. Fullscreen
  now shows the whole Recommended banner.

- Tilly and Dusty appear above the Recommended apps in Software Centre.
  Screen readers announce size estimates on the install buttons.

- Software Centre downloads a verified set of 128 px Papirus icons once
  per user and reuses it offline.

- Software Centre opens once after initial desktop setup. Its Recommended
  page offers the former installer selection. Install all ten, choose a
  subset or close the window and return later.

- The installer works offline only. It no longer sets up Wi-Fi or Ethernet,
  checks a Debian mirror or downloads software, so installations no longer
  stall on a slow or dropped connection. It asks only what it needs: language,
  keyboard, hostname, accounts, time zone and disks.
- Every installation gets the same desktop, without a Software selection
  screen: GNOME and Xfce, with GDM as the login screen (LightDM is installed
  too), the SSH server, ShellMate and TillyOS Software Centre. The
  Recommended and Minimal profiles are gone: install Chrome, VS Code and
  other optional software in Software Centre after installation.
- Install or remove KDE Plasma in TillyOS Software Centre. GDM stays the login
  screen and lists the Plasma sessions.
- The installation medium carries only the Software Centre package of the
  app collections. The installer no longer runs a copy of `iw` and loads
  Wi-Fi authentication only on diagnostic media, whose installer SSH still
  needs a network.

- The graphical installer keeps complete progress messages at the edge of
  the log window and skips damaged lines. Closing a stage during a panel
  resize no longer triggers a GTK error.

- Image validation verifies the MediaTek firmware package for the installed
  system against its pinned checksum. The installer rejects ambiguous copies.

- The installer checks the DVD and log partition numbers against the boot
  disk before mounting them. Diagnostic logging recognises the exact kernel
  parameter and skips the shutdown delay if the writer has already exited.

- The installer keeps the default CPU governors if Magneton reports
  duplicate CPU thermal zones or an unreadable cooling state.

- Skipping network setup keeps ShellMate on the DVD version. Going back
  and choosing Skip also removes the installer's Debian mirror during
  software selection and restores it for first boot.

- Installer validation checks that the DVD and diagnostic filesystems fit
  their partitions. The image checksum command requires a verified raw or
  compressed installer image even when other files pass verification.

- Magneton thermal setup reuses legacy device-tree identifiers and preserves
  custom calibration references when the kernel's sensor layout differs.

- Installer image checks reject missing or duplicate partition IDs. Target
  inspection checks the root and swap entries in fstab and ignores comments
  and disabled entries.

- The installer recognises preseeded Debian mirrors with APT options and
  preserves custom Debian sources when an archive refresh fails.

- Installed systems download translations and the AppStream software
  catalogue again. Every installer since 0.5.0 meant to restore them at the
  end of the installation but did so after the new system was unmounted;
  updating `tillyos-basesystem` removes the leftover setting from existing
  installations unless it was changed. The installer also restores Debian's
  task list, which it filters for the Software selection.
- The installer image no longer carries a second copy of the TillyOS
  packages (about 50 MB, mostly wallpapers) in the installer's memory: they
  are installed from the DVD partition, which already had them.
- Installer tests now fail when the installer leaves installation-only APT
  settings behind, when the offline command-line tools or Software Centre
  are missing, when a hook logs that it skipped its work, or when a program
  the installer runs is not executable.

- The online installer installs the desktop from the DVD again instead of
  downloading newer copies of about 1,350 packages from Debian. It first
  checks that every offered desktop, KDE Plasma included, installs the
  same packages that way, and otherwise downloads Debian's updates as
  before. Debian's updates arrive after installation. Wi-Fi power saving is now
  turned off during installation as intended: the installer's `iw` was
  missing its execute permission.

- New versions are tested as numbered betas (`1.2.0-beta.1`, `beta.2`, …)
  before the stable release. Betas are pre-releases with installer logs on the
  USB stick, and the latest stable release stays the default download.

- Expand **Show installation details** to follow recent package activity
  inside the graphical installer. The open panel fills the screen down to
  the buttons. A line under the progress bar names the latest step and how
  long it has been running, and the kernel fix builds, module installs and
  initramfs updates are listed as steps, so long steps no longer look stuck.
- The online installer keeps the editable TillyOS hostname suggestion and
  sets up separate, preselected GNOME and Xfce choices before optional apps.
- During installation Magneton requests performance mode when CPU cooling
  is ready, disables Wi-Fi power saving for software downloads and keeps
  the display awake. Installed power settings are unchanged.

- The installer names each TillyOS setup step and shows which optional
  application it is installing. Press Ctrl+Alt+F4 in the graphical installer
  or Alt+F4 in the text installer to follow the live log.

- GNOME starts with a larger 48 px pointer and traditional touchpad
  scrolling, and the dash shows Chrome, Mailspring, VS Code, Terminal and
  Files. Applications you have not installed are left out until you
  install them. Settings you have already changed are kept.

- Choose Skip at network setup to install offline without waiting for Wi-Fi,
  DHCP, time synchronisation or a Debian mirror check.

- Choose Recommended or Minimal applications online. Recommended
  includes Chrome, Mailspring, LocalSend, Geany, Drawing, VLC, VS Code
  and terminal tools including Vim, jq and wget. Install other
  applications, including LibreOffice, in TillyOS Software Centre.

- TillyOS Software Centre is redesigned as a native app in the style of
  TillyOS Settings. It shows the applications TillyOS recommends as compact
  cards with their icons, in eight categories, each with its own Install
  or Remove button and progress. You can keep browsing while it works, and
  queued changes share one password prompt. Failures are explained in plain
  words, with the full output on request. It shows only applications built
  for your computer and follows the desktop's light or dark style.
  Removing an application never removes TillyOS, your desktop or other
  software that needs it.

- Download the installer as one compressed image. GNOME and Xfce install
  offline. With Debian reachable, Software selection also offers KDE Plasma
  and the application collections, including LibreOffice.

- End runaway applications before they freeze the desktop. TillyOS now
  installs systemd-oomd. It ends an application that keeps the desktop
  waiting on memory for 20 s, and one that leaks until half of all swap is in
  use. On Magneton a leaking test program was ended with zram full and at
  most 2 GiB on the eMMC, and the desktop kept responding throughout.

- Make the Xfce (Wayland) session work. The installer adds its compositor,
  labwc, with Xfce. Before, choosing that session in the login screen fell
  back to GNOME. Existing installations with Xfce can run
  `sudo apt install labwc`
  ([#110](https://github.com/macg4dave/TillyOS/issues/110)).

- Keep more of the file cache that applications start from on Magneton:
  swappiness is now 100 instead of 60, because swap goes to compressed RAM
  first and after that costs no more than reading files from the eMMC.
  Override it in `/etc/sysctl.d/60-tillyos-magneton-swap.conf`.

- The development tools start Docker when it is first used instead of at
  every boot, saving about 150 MB of memory and boot time on Magneton. Run
  `sudo systemctl enable docker.service` for containers that must start at
  boot.

- Keep the desktop usable when memory runs out on Magneton. Once the pages
  used in the last second no longer fit in RAM and compressed swap, the
  kernel ends the least important process (a browser's background tab is
  first) instead of freezing for minutes while it swaps to the eMMC. An empty
  `/etc/tmpfiles.d/tillyos-magneton-mglru.conf` restores the kernel default.

- With KDE Plasma installed next to GNOME or Xfce, KDE's calendar reminder
  daemon, KDE Connect and the Xwayland video bridge now start only in Plasma.
  This saves about 340 MB of memory in a GNOME session. To keep one of them
  in every desktop, copy its file from `/etc/xdg/autostart` to
  `~/.config/autostart`.

- Settings skips desktop appearance queries outside the first-run wizard
  and reads power profiles when the Power page opens.

- Install the GStreamer V4L2 decoders with Magneton hardware support on
  every desktop. GNOME Videos selects hardware H.264 decoding automatically.

- Magneton desktop sessions now enable experimental Mali-G52 Vulkan
  acceleration by default. Mesa considers PanVK non-conformant on this GPU.
  Run `env -u PAN_I_WANT_A_BROKEN_VULKAN_DRIVER PROGRAM` to use the previous
  driver selection for one application. GTK 4 applications keep drawing with
  OpenGL; run `GSK_RENDERER=vulkan PROGRAM` to try PanVK in one of them.

- Show battery health, charge cycles and current power use in TillyOS
  Settings → Power. On Magneton, **Limit charging to 80%** keeps a battery
  that is usually plugged in at 80%. GNOME Settings shows the same choice as
  Preserve Battery Health ([#108](https://github.com/macg4dave/TillyOS/issues/108)).

- Show CPU, memory and I/O stalls, per-core interrupt rates and MMC traffic
  in `tillyos-settings power measure`. It also reports the starting
  temperature and any thermal or profile limit on the CPU and GPU, and lists
  why a window should be repeated (charger, brightness or profile changes).

- Stop Magneton powering off under sustained heavy CPU load. The temperature
  sensors now use their factory calibration, and the CPU uses MediaTek's
  thermal limits, so it slows down smoothly instead of reaching the shutdown
  temperature. A fresh installation adds the calibration on its first boot
  ([#101](https://github.com/macg4dave/TillyOS/issues/101)).

- Retry the Magneton keyboard controller at boot if the built-in keyboard
  and battery fail to register.

- **Automatic power mode** adjusts to charging, battery level and workload.
  It is the default in TillyOS Settings unless you already chose a mode.
  Choose modes for plugged-in and battery use in **Automatic settings**.
  Automatic switches to Extreme at 10%. At 2%, Magneton requests an
  orderly shutdown by default in every power mode.

- Restore the selected power limits at boot on Debian systems where
  power-profiles-daemon starts after multi-user.target.

- **Power modes in TillyOS Settings: Normal, Balanced and Extreme.** A new
  Power page limits CPU speeds for longer battery life. Changes
  apply at once, are kept after a restart and after sleep, and follow the
  desktop's power menu even after rapid switches (Extreme shows as
  Power Saver). Choosing Extreme dims
  the screen once; the brightness keys work as usual. Board limits for
  Magneton ship in `tillyos-basesystem`
  ([#86](https://github.com/macg4dave/TillyOS/issues/86)).
- Power measurements flag brightness changes, report per-core use in JSON
  and omit estimates when battery discharge cannot be confirmed throughout.

## 1.0.0 (2026-12-10)

TillyOS 1.0.0 is the first stable release: Debian 13 (trixie) for the Lenovo
IdeaPad Slim 3 Chromebook 14M868 (codename Magneton, MediaTek MT8186, ARM64).
It brings everything from the [0.5.0 beta](https://github.com/macg4dave/TillyOS/blob/v1.0.0/CHANGELOG.md#050-beta-2026-12-08),
plus the fixes found by testing it on the Chromebook. Installing it erases
ChromeOS on the internal drive, so back up your files and make ChromeOS
recovery media first.

### What's new since 0.5.0

- **Closing the lid keeps the Chromebook asleep.** Wake from the touchpad is
  off, so a touch no longer wakes it in a bag. Opening the lid still wakes it
  ([#84](https://github.com/macg4dave/TillyOS/issues/84)).
- **Stable installation image.** No `TILLYOSLOG` diagnostic drive and no SSH
  login into the running installer: both were for beta testing only
  ([#24](https://github.com/macg4dave/TillyOS/issues/24)).
- **Signed checksums.** `SHA256SUMS` is signed with the TillyOS release key
  (`SHA256SUMS.gpg`, key attached to the release), and every file has a
  GitHub build provenance attestation. See
  [checking a download](https://github.com/macg4dave/TillyOS/blob/v1.0.0/docs/RELEASING.md#release-signing-key).
- Verified on the Chromebook since 0.5.0: speaker, microphone and wired
  headset, webcam, Bluetooth audio and input with Wi-Fi, USB-C external
  display, charging and USB data, and lid suspend and resume.

### Install

Follow the [installation guide](https://github.com/macg4dave/TillyOS/blob/v1.0.0/docs/INSTALL.md):
enable Developer Mode, write the image to a USB drive or SD card of at least
16 GB, start it with Ctrl+U and run the Debian Installer. No network is
needed. GNOME (default), Xfce and KDE Plasma are on the image.

### Upgrade from 0.5.x

You do not need to reinstall. A 0.5.x installation becomes 1.0.0 through
normal updates from Debian and the TillyOS APT archive. Connect to the
internet, then use the software updater or run:

```sh
sudo apt update
sudo apt full-upgrade
```

Restart afterwards. `apt policy tillyos-basesystem` should then show
2026.12.8.1 or later. The beta's installer SSH login and `TILLYOSLOG` drive
were on the USB image only, so nothing changes on the installed system.

### Known issues in 1.0.0

- **Hibernation can leave Magneton with a black screen.** Save your work
  and shut down before the battery runs out. See [#97](https://github.com/macg4dave/TillyOS/issues/97).

- **Kernel update fallback is untested on the Chromebook.** A kernel update
  boots the new kernel once from the other slot before keeping it. This works
  in emulation, but falling back to the previous kernel has not yet been
  tried on a Magneton. Keep ChromeOS recovery media
  ([#11](https://github.com/macg4dave/TillyOS/issues/11)).
- **Critically low battery can cut power without a clean shutdown.** Save
  your work and charge the Chromebook before the battery runs out
  ([#63](https://github.com/macg4dave/TillyOS/issues/63)).
- **Connected installations can log an APT error.** When installing with a
  network connection, an APT refresh can report the installation medium as
  unreachable. ShellMate still installs from the medium and the installed
  system's sources are correct
  ([#65](https://github.com/macg4dave/TillyOS/issues/65)).
- **The keyring can be unavailable in the first GNOME session.** Visual
  Studio Code and other apps may report that they cannot use the system
  keyring after the first login. Log out and in again, or restart
  ([#69](https://github.com/macg4dave/TillyOS/issues/69)).
- Suspend uses suspend-to-idle. Deep suspend resets the Chromebook.
- Vulkan uses software rendering. OpenGL is hardware-accelerated.
- The Developer Mode screen shows for 30 seconds at every start. Developer
  Mode boot signing provides compatibility, not verified-boot security.

### Project

- Stable releases sign `SHA256SUMS` in the Release workflow with a dedicated
  release key and attach the public key.
- Fixed release preparation when GitHub Actions supplies only the tested
  compressed installer image and its checksum manifest.

## 0.5.0 (beta, 2026-12-08)

The first public TillyOS release: a **beta for live testing** on real hardware.
It installs Debian 13 (trixie) on the Lenovo IdeaPad Slim 3 Chromebook 14M868
(codename Magneton, MediaTek MT8186, ARM64). Please read the
known issues below before installing, and
[report what you find](https://github.com/macg4dave/TillyOS/blob/v0.5.0/readme.md#reporting-problems).

### What's in it

- **Standard Debian Installer** (graphical, with Debian's text interface as a
  fallback), signed for the Chromebook's own firmware. Start it with Ctrl+U in
  Developer Mode. The Chromebook firmware is not replaced or modified.
- **Offline installation:** the USB image carries GNOME (default), Xfce,
  KDE Plasma, the SSH server and the TillyOS application collections. A network
  connection is optional and adds Debian's security updates.
- **Magneton hardware support by default** (`tillyos-basesystem`): Debian's
  7.3.4 backports kernel with Magneton DKMS fixes (USB-C display bridge, audio, CPU
  voltage scaling), MediaTek firmware, CPU frequency scaling, the MT8186 audio
  profile, keyboard top-row mapping and suspend to idle.
- **Guided `tillyos` partitioning** with swap, and A/B kernel slots: a kernel
  update is tried once from the other slot before it is kept (verified in
  emulation).
- **TillyOS Settings** with a first-run wizard: top row as media keys or function keys,
  Search key as Caps Lock, light or dark style and the Chromebook startup
  settings.
- TillyOS artwork, wallpapers and boot splash; [ShellMate](https://github.com/macg4dave/TillyOS/blob/v0.5.0/docs/SHELLMATE.md);
  and `tillyos hardware report`, a privacy-safe hardware summary for bug reports.
- **Updates** come from Debian and from the signed TillyOS APT archive, through
  the normal `apt upgrade` or software updater.
- **Beta diagnostics:** the USB image has a small `TILLYOSLOG` drive where the
  installer writes its logs, so a failed installation can be reported.

### Fixes and changes since the test images

- Suggest an editable `tillyos-<digits>` hostname during installation ([#64](https://github.com/macg4dave/TillyOS/issues/64)).
- Enable installer SSH only on media with the diagnostic log volume ([#24](https://github.com/macg4dave/TillyOS/issues/24)).
- Fix silent wired headphones on Magneton by opening both channels of the playback route when the jack is in use ([#15](https://github.com/macg4dave/TillyOS/issues/15)).
- Refresh only the TillyOS archive before installing ShellMate and defer APT translation downloads until after installation ([#65](https://github.com/macg4dave/TillyOS/issues/65)).
- Fix H.264 playback in GNOME Videos on Magneton by selecting the GTK video sink while retaining hardware decoding ([#75](https://github.com/macg4dave/TillyOS/issues/75)).
- Restore the kernel's default CPU frequency update rate on Magneton for a more responsive desktop ([#30](https://github.com/macg4dave/TillyOS/issues/30)).
- Fix black lines in GNOME Settings touchpad animations on Magneton by using software VP9 decoding and disabling video offload for GNOME Settings ([#66](https://github.com/macg4dave/TillyOS/issues/66)).
- Use less CPU in the background on Magneton: `tillyos-basesystem` stops Debian's DAMON_STAT memory statistics (about 8% of a CPU core) and disables ModemManager once, since the Chromebook has no mobile-broadband modem. Re-enabling ModemManager for a USB modem is kept.
- Fix the installation stopping at "Add Microsoft apt repository for Visual Studio Code?" when the extra collection is selected. VS Code now adds Microsoft's repository without asking, so it updates from it by default; a preseeded answer did not stop the question. This question was why the emulated installation test timed out ([#42](https://github.com/macg4dave/TillyOS/issues/42)).
- Ship the Ruby and Dusty Beanbag wallpaper at 1920×1080 ([#35](https://github.com/macg4dave/TillyOS/issues/35)).
- Use compressed RAM swap before the eMMC swap partition on Magneton ([#44](https://github.com/macg4dave/TillyOS/issues/44)).
- Write diagnostic installer snapshots with a static Rust tool. Files rewritten on every pass (uptime, dmesg, ps, modules) are overwritten in place, so cutting power or stopping the emulator keeps the TILLYOSLOG volume readable ([#34](https://github.com/macg4dave/TillyOS/issues/34)).
- Enable Microsoft's signed Visual Studio Code APT repository when `tillyos-apps-dev` is installed.
- `tillyos-basesystem` now ships the Magneton CPU frequency module load, suspend-to-idle policy with its EC sleep-timeout unit, internal microphone WirePlumber script and Xorg display selection, so package updates maintain them. The installer no longer copies them into `/etc` and `/usr/local`, and upgrading removes unmodified copies left by 0.5.0 installations ([#45](https://github.com/macg4dave/TillyOS/issues/45)).
- Enable automatic Debian security updates without prompting, including when installing from the DVD without a network connection ([#47](https://github.com/macg4dave/TillyOS/issues/47)).
- Decline Debian's package-usage survey during installation.
- Fix speaker playback failing after suspend on Magneton, which stopped videos in Chrome with "Audio renderer error": a DKMS build of the SOF core sets up suspended streams again with the DSP's older firmware ([#13](https://github.com/macg4dave/TillyOS/issues/13)).
- Stop reporting a failed SMART monitoring service on Magneton when no SMART-capable drive is attached ([#36](https://github.com/macg4dave/TillyOS/issues/36)).

### Known issues in 0.5.0

- This exact image has not yet completed a full installation on a Magneton.
  Earlier test images installed and booted from the internal drive, with
  graphics, keyboard, touchpad and Wi-Fi working.
- The graphical installer has been tested only in a virtual machine. If the
  screen stays blank, the installer should switch to its text interface.
- **SSH into the installer is on** while the installer runs (user `installer`,
  password `tillyos`). Anyone on the same network could log in to the
  installer. Install offline or on a network you trust. The installed system
  is not affected.
- Suspend uses suspend-to-idle; deep suspend resets the Chromebook. Closing and
  opening the lid works. Battery drain during suspend has not been measured.
- The Chromebook can lose power at a critically low battery without shutting
  down cleanly. Save your work and charge it before it gets that low
  ([#63](https://github.com/macg4dave/TillyOS/issues/63)).
- The speaker, including after suspend, and wired headphones work on the test
  Chromebook. Sound and the microphone still need checking on a fresh
  installation ([#14](https://github.com/macg4dave/TillyOS/issues/14)).
- Visual Studio Code may report that it cannot use the system keyring in the
  first session after installation. It cleared after a restart on the test
  Chromebook ([#69](https://github.com/macg4dave/TillyOS/issues/69)).
- Vulkan uses software rendering (OpenGL is hardware-accelerated).
- KDE Plasma's TillyOS theme and the offline desktop fixes need confirming on
  the device ([#5](https://github.com/macg4dave/TillyOS/issues/5)).
- Developer Mode boot signing provides compatibility, not verified-boot
  security.

### Project

- First public release. GitHub Issues now has issue forms for bugs, hardware
  test reports and feature requests, and Discussions is open for questions.
  Security problems can be reported privately. A security policy, code of
  conduct, support guide and pull request template are added.
- `tillyos release` treats any 0.Y.Z version as a beta. A beta keeps the
  `TILLYOSLOG` diagnostic volume and is published as a GitHub pre-release
  with a testing notice.
- Releases are built, tested in emulation and published by a GitHub Actions
  workflow on native ARM64 runners, with a build provenance attestation:
  check a download with `gh attestation verify <file> --repo macg4dave/TillyOS`.

## Development history up to 0.5.0

- Preserve previously published APT packages by aborting publication when the live package index is missing or empty ([#80](https://github.com/macg4dave/TillyOS/issues/80)).
- CI: the emulated installation test checks that apt-setup gave the installed system an entry for the DVD medium, instead of looking for `apt-cdrom-setup` in the installer's udeb status, which failed every installer run since 4 December even when the installation completed. A failed check now lists every problem at once ([#42](https://github.com/macg4dave/TillyOS/issues/42)).
- CI: the installer workflow runs `make test` beside the image build instead of before it, builds its packages with `DEB_BUILD_OPTIONS=nocheck` (the same Rust tests ran in `make test`), and builds the text medium only outside pull requests. The emulated installation and kernel update use `cache=unsafe` scratch disks and 4 GiB of guest RAM.
- Development: `tillyos dev test-image` keeps Cargo's home, the Cargo target directories and the Debian download cache in Docker volumes instead of the bind-mounted checkout, so builds on Docker Desktop no longer wait on Windows file access with most cores idle.
- Build TillyOS with Debian 13's Rust 1.96 (`rustc-web`) and move every Rust dependency to its latest release, including Slint 1.19 for TillyOS Settings. This fixes the RustSec advisories in `zip` and `quick-xml`. `tillyos-apps-dev` now installs `rustc-web` and `cargo-web`, which replace Debian's `rustc` and `cargo` ([#54](https://github.com/macg4dave/TillyOS/issues/54)).
- Updates for existing installations: a new workflow (`core-packages.yml`) publishes the TillyOS packages built from `debian/` to the signed TillyOS APT archive every installation already uses, so fixes reach installed systems through `apt upgrade`. It builds, lints (report only) and tests a `debian/changelog` version the archive does not have yet, then publishes it from `main`; the archive refuses changed contents under a published version. The kernel package stays with the hardware-gated kernel workflow, and Debian's own packages are never published.
- TillyOS Settings: changing the top row or Search key in the first-run wizard or the settings window no longer hides GNOME's Keyboard tile and top-bar icon. The extension refreshed when the udev rule changed, which happens before the keyboard is detached and re-attached. It then read the keyboard as missing, hid both, and nothing refreshed them again. The root command now rewrites `/run/tillyos-settings-keyboard` once the change has applied or failed, and the extension watches that instead.
- Installer: MT8186 CPU frequency scaling. The installer had no CPUFreq policies, because nothing loads `mediatek-cpufreq` (its node raises no uevent; the installed system already loads it through `modules-load.d`), and every CPU stayed at the firmware's boot clock. On Magneton, Wi-Fi ran at about 80 KB/s with a strong signal on a network where other devices are fast, and installing every desktop took over half an hour. The initrd now carries `mediatek-cpufreq` and `mtk-cci-devfreq` from the pinned kernel, and `debian-installer-startup.d/S35tillyos-cpufreq` loads them on MT8186 and logs the scaling driver. Not yet measured on the device (issue #6).
- Installer: fixed two finish-install hooks that never worked. `05tillyos-office.sh` and `08tillyos-kernel-policy.sh` read `dpkg-query` output through `$(in-target …)`, but Debian's `in-target` sends a command's output to the syslog unless given `--pass-stdout`. So the Office hook never installed LibreOffice for the Office collection, and the kernel policy hook failed every time, leaving Debian's kernel metapackages and the temporary backports pin installed (seen on Magneton). The hook tests mocked `in-target` as printing to stdout; the mock now behaves like Debian's, a new test rejects `$(in-target …)` without `--pass-stdout` in any installer hook, and the VM installation test fails when any TillyOS hook returns an error, not only the Software selection hook.
- Installer: finish-install no longer downloads AppStream data and icons (over 30 MB with every desktop); the installed system fetches them at its first update. On Magneton's Wi-Fi they took about 7 of finish-install's 10 minutes. Slow Magneton Wi-Fi: issue #6.
- Development: the DVD build downloads missing pinned files 8 at a time, each still checked against its pin, so the first build after a re-pin no longer waits on one download after another.
- Installer: SSH into the installer is on by default. The preseed loads Debian's `network-console` (already on the medium) with the fixed password `tillyos` for the user `installer`. The password opens only the running installer, never the installed system. The "Start SSH" note is preseeded, so the local installation carries on. The VM installation test fails unless `network-console` was loaded.
- Installer: the DVD medium now carries each offered desktop as an online Debian installation installs it, recommendations included. It carried only the desktop tasks' own recommendations, so a KDE Plasma installation lacked `kio-extras` (no wallpaper previews in System Settings), `sddm-theme-debian-breeze` (SDDM fell back to its built-in theme, without the TillyOS background), `plasma-nm`, `powerdevil`, `kscreen`, `bluedevil`, `xdg-desktop-portal-kde` and about 25 more, because APT skips missing recommendations silently. The image build now fails if the medium lacks a recommendation of anything a desktop installs. Needs a re-pin (`tillyos installer pin-dvd`); device checks in issue #5.
- KDE Plasma and SDDM: `tillyos-branding` adds `login/background-nologo.svg`, the background SDDM's Debian Breeze theme reads, and shows the TillyOS logo there in place of Debian's. It packages every all-SVG TillyOS wallpaper for Plasma, and a Plasma update script gives a desktop still showing Plasma's default a random TillyOS SVG wallpaper, once per user; a wallpaper the user chose is kept. `tillyos-wallpapers` packages the illustrated wallpapers for Plasma too.
- Development: the remaining release and packaging scripts and their package regression suites now run through Rust. The installed `tillyos-apps` command is also built in Rust.
- Development: nothing is built under ARM64 emulation any more. The installer image (`make test-image`, `make release`, `make installer-build`) builds in the native development container, so its downloads, checksums and APT checks run at full speed; Compose's `DEV_PLATFORM` is removed; the ARM64 CLI for Magneton hardware tests is cross-compiled. Emulation remains only where ARM64 code runs: the QEMU installation tests and the ARM64 package install tests.
- Magneton kernel release testing, audio loopback and verdicts now use `tillyos magneton` on the controller and test device. Repository checks reject the retired scripts if they reappear.
- Development: pinned Debian downloads (official d-i image, firmware, kernel, DVD packages) are cached in `build/downloads`, so `build/images` holds only built images. `make test-image` keeps only the newest test image and clears work directories left by interrupted builds. The test-image and release scripts are now Rust (`tillyos dev test-image`, `tillyos release`), running natively on Windows or Linux with no Git Bash.
- Installer: "Configure the package manager" now uses only the DVD medium. On Magneton, with Wi-Fi up, the step quit to the main menu and nothing could be installed afterwards. The preseed now turns off apt-setup's network mirror and update services, so the step takes the same path with or without a network, the path the emulated installation test exercises. A new `finish-install.d/09tillyos-debian-sources.sh` gives the installed system Debian trixie, trixie-updates and trixie-security (`/etc/apt/sources.list.d/debian.sources`) for later updates. The exact failing command was not logged; the diagnostic log now covers the whole installation so a repeat can be read.
- Installer: fixed "Configure the package manager" failing on Magneton, which also left the Software selection unable to run. Since the DVD medium was added, `dvd-medium.sh` mounts it at `/cdrom` early. Debian's `cdrom-detect` (1.114) then sees `/cdrom` mounted and exits before its last step, which queues `apt-cdrom-setup` (and `apt-mirror-setup`, `eject-udeb`, `trixie-support`) for anna. Without `apt-cdrom-setup` apt-setup had no generator for the medium; with the mirror turned off it wrote no sources at all and failed. The hook now queues those udebs itself with `anna-install`, as cdrom-detect does.
- Development: rewrote `tillyos test install` to install the way the Chromebook does. It booted with `auto=true priority=critical` and a preseed URL, and passed as soon as the VM powered off, so it never saw the failing package-manager step. It now boots the signed command line with only the serial console and `cros_secure`, at d-i's default priority from the medium's own `preseed.cfg`, with the test's personal and disk answers appended to that file in an extra initrd archive (no preseed server). After power-off it reads the target's `/var/log/installer` and fails unless `dvd-medium.sh` mounted the medium, no main-menu step failed, `apt-setup-udeb`, `apt-cdrom-setup` and `pkgsel` were loaded, tasksel ran and the chosen tasks are installed. Unit tests replay the Magneton failure.
- Diagnostic installer log: the package-manager failure repeated on Magneton after the preseed change, but `syslog.txt` was empty because power was cut while the file was being copied. The writer now copies each file beside the old one and renames it into place, keeps a rotated `syslog.0`, and adds `udebs.txt` (the installer components anna loaded) and `answers.txt` (only the apt-setup, pkgsel, tasksel, cdrom and mirror answers, never passwords or the Wi-Fi passphrase).
- Installer Software selection offers only GNOME (default), Xfce, KDE Plasma, the SSH server (checked) and the TillyOS collections. Debian's Cinnamon, MATE, LXDE, LXQt, GNOME Flashback and web server tasks are removed. Standard system utilities, including the SSH client, are always installed without a checkbox. The DVD now carries Xfce and KDE Plasma and the three desktop tasks' recommendations (`gnome`, `xfce4-goodies`, `kde-standard`), so every offered choice installs offline: 2,160 Debian packages, 2.05 GB with udebs.
- Diagnostic installer logs now cover the whole installation instead of stopping at partitioning. The medium guard leaves the `TILLYOSLOG` partition (and the whole-disk device) writable while the log writer runs, and still makes the kernel and package partitions read-only and hides the disk from partman. A new last finish-install hook, `99tillyos-log.sh`, stops the writer before the reboot. Each `boot-N` folder also gets `partman.txt`, the target's `apt-term.txt`, `apt-history.txt` and `apt-sources.txt`; files are rewritten only when they change.
- ShellMate 4: follow its downstream packaging contract. Ship the `PACKAGED` note (so `shellmate_doctor` and ShellMate's own installer know APT manages it) and the release `COMMIT`, install the four directly runnable modules executable, and take `Recommends`/`Suggests` from upstream's `dependencies.tsv`. ShellMate is now GPL-3.0-or-later. The workflow verifies each release tarball's GitHub build-provenance attestation (upstream release workflow, matching tag) and the build only uses that exact file; `COMMIT` must match the resolved commit. The package test runs ShellMate's own test suite against the installed package and checks the `PACKAGED` contract.
- Add ShellMate (docs/SHELLMATE.md) to every installation as the Debian package `shellmate`, built from the latest stable upstream release with packaging kept in `shellmate/` (no copy of the upstream source, no pinned version). A daily workflow resolves the release to a tag and commit and skips versions already published. It checks the release tarball against upstream's `SHA256SUMS`, builds and lints the package, tests it on ARM64 and publishes it to the signed TillyOS archive; a failed run publishes nothing. The package diverts Debian's `/etc/bash.bashrc` unchanged to `/etc/bash.bashrc.distrib` and loads ShellMate after it, before `~/.bashrc`, only for interactive, non-POSIX shells of UID 1000 and above. Users turn it off with `~/.config/shellmate/disabled`, administrators make it opt-in in `/etc/default/shellmate`, and a personal ShellMate install takes precedence. Home directories are never modified, and removal restores Debian's file. New `tillyos-archive` package (in the installer set) adds the archive to APT with its key for that source only; a new `finish-install.d` hook installs `shellmate` from it, non-fatally, and target inspection requires it. The archive publish step is now a shared workflow, and `build-archive.sh` keeps packages published by the other workflow (and bypasses the Pages cache), so the application collections and ShellMate publish independently.
- Add optional application collections (`apps/`, docs/APPS.md): a separate `tillyos-apps` Debian source package, outside the installer set, with the metapackages `tillyos-apps`, `tillyos-apps-full`, `-internet`, `-media`, `-office`, `-tools`, `-dev` and `-extra`. Collections recommend their applications, so one can be removed or missing without affecting the rest. All standard applications come from Debian 13 and were checked to exist for arm64. `tillyos-repo-google-chrome` and `tillyos-repo-vscode` opt in to the vendors' APT repositories, matching how `google-chrome-stable` and `code` configure them so the two never conflict. The `tillyos-apps` command reports per-application status (separating unsupported applications from missing package lists) and installs Flathub-verified apps for arm64. A new workflow builds and lints the packages on an ARM64 runner, tests installation, upgrade and removal from a signed archive, and publishes that archive to GitHub Pages once a signing key is configured.
- TillyOS Settings: add an Advanced page (not in the first-run wizard or the top-bar menu) with the two Chromebook firmware startup settings that are not write-protected: Start From (internal storage or USB/SD by default on the developer-mode screen) and USB Drives and SD Cards (whether the screen may start them). Choosing USB as the default allows USB starts, and forbidding USB starts makes internal storage the default, so the firmware is never left with a default it refuses. Both live in vboot's RW_NVRAM log. Debian's flashrom lacks ChromiumOS's `host` programmer, so `crossystem` cannot reach the flash on ARM; the helper reads and writes the RW_NVRAM region through `linux_mtd`, parsing the FMAP and nvdata v1 records itself (CRC-8 checked against Magneton's own records) and appending a record as the firmware does. The startup screen delay is left out: it is in write-protected flash, which on Ti50 needs CCD opened in person. New polkit actions: `firmware-status` (read, no password for the active user) and `firmware` (change, `auth_admin_keep`). `tillyos-settings` now depends on `flashrom`. Reading verified on Magneton; no firmware write has been made yet.
- TillyOS Settings: add a first-run wizard and an Appearance page. At each user's first login an XDG autostart entry runs `tillyos-settings first-run`, which steps through a welcome, every settings page this computer can use (pages for missing hardware are skipped) and a closing step. It is the same window and the same page components as TillyOS Settings, so each new setting appears in both; `docs/SLINT.md` sets the rules. Finishing or closing it writes `~/.config/tillyos/first-run-done`, which the autostart entry also checks. The new Appearance page (wizard only; the settings window leaves light and dark to GNOME Settings) sets GNOME's light or dark style (`org.gnome.desktop.interface color-scheme`) per user, and the window follows it at once. Per-user `gsettings` access is now one shared module, also used by the top-bar switch. Not yet looked at on screen or tested at a fresh login.
- Wallpapers: the new Ruby and Dusty PC picture replaces "PC Build" (renamed to `ruby-and-dusty-pc-build.png` per the style guide); "Dusty: Lounge" and the light "Dusty: Study" were removed, so the list and image index no longer point at missing files. `tillyos-wallpapers` now has 18 entries (28 files).
- The installer now installs every TillyOS package (branding, wallpapers, Plymouth theme, TillyOS Settings and tools) on every installation, with no opt-out. `make packages` builds them into `build/packages`; the installer build fails early unless each is present once at the `debian/changelog` version, stages them in the initrd and records their hashes; the validator checks the staged set and target inspection checks they are installed. A new `finish-install.d` hook installs them with `apt-install` after tasksel, so their Debian dependencies come from the mirror. The GNOME Keyboard menu extension is on by default through a GSettings vendor override, so no logout is needed after installation. Physical install test pending.
- Add TillyOS Settings (`crates/tillyos-settings`), a Slint app for Chromebook hardware settings. The first setting switches the top row between media keys and F1–Fn without a reboot. It finds the top row from sysfs `function_row_physmap` and the device-tree keymap, so it is not limited to Magneton, writes the installer's udev rule with an explicit keycode for every key, and re-attaches the keyboard (driver unbind/bind): libinput keeps the key list it read at session start and dropped the media keycodes until the keyboard was re-attached. The window runs as the user; the change runs as root through `pkexec` with one fixed command, under a polkit action (`org.tillyos.settings.keyboard`) that needs no password from the user at the machine, like GNOME Settings' keyboard panel. New `tillyos-settings` Debian package with the polkit action, a menu entry and icon. A GNOME Shell extension (`tillyos-settings@tillyos.org`, GJS, GNOME 48) adds a Keyboard tile with Function Keys and Search as Caps Lock to the Quick Settings menu, and a top-bar icon while either is on; it reads state with the new `tillyos-settings keyboard status` and changes it through the same pkexec commands. The app's "Keyboard Menu" switch turns it on per user. Verified on Magneton: F-keys and media applied and read back from udev; the window follows GNOME's libadwaita design. Slint is pinned to 1.13, the last release that builds with Debian 13's Rust 1.85; the workspace moved to Cargo's resolver 3 so dependencies stay compatible. Slint rules are in docs/SLINT.md. A second setting turns the Search key (the Chromebook key where Caps Lock usually is; Super by default) into Caps Lock. It remaps every matrix position the keymap gives the Search keycode (two on Magneton). Both settings share one rule file, so changing one keeps the other; each switch was verified on Magneton.
- Suspend to idle on Magneton: new installations get `MemorySleepMode=s2idle` and `tillyos-cros-ec-sleep-timeout.service`, which `systemd-suspend.service` requires. The service sets the ChromeOS EC sleep timeout to infinite. In s2idle the MT8186 EC never sees an S3 transition, so its sleep-hang timer woke the host after 10 s and then reset the AP. With the timer disabled, one s2idle cycle resumed and stayed up. Deep suspend still resets the machine and is no longer selected. Lid close and idle drain await attended tests.
- Base the installer on Debian's graphical (GTK) Depthcharge image, keeping Debian's text frontend as fallback. Debian already chooses text mode without a framebuffer; a new d-i hook also switches to it when X fails to start, instead of leaving a blank screen, and logs the chosen frontend. `tillyos installer build --text` builds the same image with `DEBIAN_FRONTEND=newt` on the signed command line, for devices where X hangs. Add `speakup-modules` from the graphical initrd; leave out its `sound-modules`, whose stock MT8186 drivers have no working Magneton audio and would raise mixer levels next to the unprotected speaker amplifier. The validator requires both frontends and Xorg. The installer cache is now keyed by image hash. Physical test pending.
- Add TillyOS branding as three removable Debian packages: `tillyos-branding` (desktop-base theme pack and vendor logos, icons, default TillyOS Iris and Amethyst wallpapers, dark-style wallpaper and purple accent defaults), `tillyos-wallpapers` (the abstract TillyOS collection and the Ruby and Dusty illustrations) and `tillyos-plymouth-theme` (static logo splash, selected manually). They use only desktop-base alternatives, GSettings vendor overrides and standard paths; user choices are kept and removal restores Debian. `/etc/os-release` and the Debian Installer are unchanged. Package lifecycle tests run in a disposable container in CI.
- Keep `/tmp` on the root filesystem in new installations by masking Debian 13's tmpfs `tmp.mount`. On 8 GB of RAM, large temporary files had pushed the desktop into the OOM killer. Target inspection requires the mask.
- Add a swap partition (8 GiB where the disk allows, at least 1 GB) after the root partition in the guided `tillyos` recipe. Target inspection requires it to be Linux swap and enabled by UUID in fstab. Magneton has 8 GB RAM and no swap, and memory pressure killed applications.
- Enable MT8186 SVS for the CPU and CCI banks through a DKMS build of the v7.3.4 driver. One patch maps the banks to the DT thermal zones ChromeOS 5.15 uses; a TillyOS-only patch leaves out the GPU bank, whose readings on Magneton pinned every OPP at 600 mV. Stock 7.3.4 SVS fails to probe on MT8186. Verified on Magneton after a clean boot: GPU voltages unchanged, big-core OPPs 6–37.5 mV lower, and 10 min of all-core stress without errors.
- Load `mediatek-cpufreq` at boot on the installed system through a `modules-load.d` policy: udev never autoloads it, so Magneton ran with no CPUFreq policies, the little cluster fixed at 2.0 GHz, no CCI devfreq and no CPU thermal cooling. Target inspection checks the installed policy. SVS stays inactive because upstream MT8186 thermal-zone names do not match the driver.
- Remove the Magneton audio block from the installer and installed system (signed command lines, modprobe policy and its validator and target checks): audio defects are now fixed, not hidden. Install the reviewed MT8186 SOF UCM profile from alsa-ucm-conf PR #814 into the target, with provenance and BSD-3-Clause licence, until Debian ships it. Speaker playback still awaits an attended physical test.
- Report coreboot-console facts in `tillyos hardware report` (schema 5): per-boot reset cause, firmware boot mode, GBB flags and TF-A suspend wakes. Passive and root-free, with no raw log text. This shows when a previous boot woke from deep suspend and was then reset, as on the 2026-12-02 Magneton failure. Record second-pass suspend, audio, touchpad and Developer Mode evidence; none of these issues is resolved yet.
- Report the selected and available memory sleep modes and per-boot suspend counters in the passive hardware report. Record the Magneton deep-suspend failure, blocked audio, touchpad findings and optional stock Depthcharge boot settings.
- Migrate the QEMU menu smoke test to Rust and add diagnostic USB/FAT log readback, fresh-volume checks, strict timeout handling and original-image checksum preservation; keep target disks and networking absent.
- Require driver-declared firmware to contain regular-file data at the kernel's firmware path; reject empty files, directories, dangling links and misleading suffix matches.
- Preserve an external tool's failure status and stderr when it closes piped input early, instead of hiding its diagnostic behind a broken-pipe error.
- Make Compose's VM architecture follow `DEV_PLATFORM`, matching the compiled tools on ARM64 hosts; remove unused inherited builder environment variables and the obsolete development cache mount (existing Docker volumes are preserved).
- Refuse diagnostic or unknown media before creating emulated installation disks: that test requires immutable standard media, while diagnostic logging intentionally writes FAT.
- Reject a FIT with any unhashed payload, even when other payloads have valid hashes; retain hash recomputation and algorithm checks.
- Replace the shell hardware report with Rust `tillyos hardware report`, correct the missing SDIO Wi-Fi diagnostics and add privacy-tested SDIO/RFKill/link-state inventory; package the command as `tillyos-tools` using Debian's standard tools.
- Validate the Magneton SDIO wireless driver and its complete kmod dependency chain, executable WPA support, signed regulatory database and all three DTB host/power-sequence links; publish a separate wireless prerequisite report without claiming physical Wi-Fi success.
- Use a pinned Debian 7.3.4 backports kernel and matching MediaTek firmware with trixie Debian Installer; keep the installed kernel on backports, preserve speaker protection and hide the unused data partition from Windows.
- Make `main` the TillyOS development branch (merged from magneton-testing); stop tracking Velvet OS upstream.
- Remove the Velvet-based preconfigured image builder, Velvet kernel/tools/APT repository pins, the legacy custom eMMC installer, local VM build and upstream-comparison tooling. The installer is now solely the official Debian Installer with a Magneton overlay; history remains in Git.
- Retarget the Windows downloader to the installer artifact on `main`; rewrite installer, development and testing documentation with Rufus steps and a physical test plan.
- Rename the project and GitHub repository to TillyOS; retain the upstream reference and attribution.
- Remove unsupported release/architecture overlays, unused package helpers, unrelated display samples and obsolete boot paths; keep the working Magneton baseline and safety tooling.
- Replace the multi-device issue template and obsolete upstream TODO lists with the Magneton-only project direction.
- Record user-reported physical external/internal Debian boot and eMMC installation; initial installer permissions and partition handling were defective.
- Rework Corsola partition synchronisation, busy-target checks, command packaging and IHAVEABACKUP confirmation; updated-image verification is in progress.
- Add a persistent local ARM64 system VM workflow and image catalogue, sharing the native build/validation pipeline; local execution verification is in progress.
- Extend the resumable candidate downloader with ordered parallel ranges and latest-success discovery.
- Produce a native ARM64 Corsola/Trixie candidate with signed-kernel/DTB/filesystem checks and an independently validated virtual installation; publish only a temporary workflow artifact with checksums and manifests.
- Add Windows artifact report/range download tools and offline integrity/extraction tests; physical boot/install and persistent firmware policy remain unverified.
- Add Debian development container, native ARM64 candidate workflow, shared build/preflight/validation tools, dynamic loop lifecycle and verified Corsola downloads. Candidate execution and physical validation remain separate gates.
- Audit the Corsola build path, upstream solutions and isolated VM safety gates; record build and audio-default blockers.
- Reject empty/unknown architecture and unsupported i686 Ubuntu in the shared build guard; add 18 safe regression cases to make test.
- Add Magneton development rules, roadmap, hardware matrix and installation planning.
- Add a safe local check/test interface, passive hardware report and diagnostic smoke checks.
- Align GitHub Actions with the local test gate; document test tiers and handoff.
- No custom Debian image, firmware modification or installer change has been released.
