# TillyOS roadmap

Success: boot installation media on Lenovo IdeaPad Slim 3 Chromebook 14M868
(82XJ, Magneton, Corsola/MT8186), install ordinary Debian 13 ARM64 through a familiar
installer, create a personal account and reboot into a functioning system using
original Depthcharge firmware. Standard Debian owns the OS and desktop; this
project supplies the missing hardware and boot integration.

The current test Chromebook boots the diagnostic Debian Installer candidate's
internal installation. Its [first-boot baseline](docs/MAGNETON-FIRST-BOOT.md)
tracks hardware and integration gaps. Preserve the working installation and
recovery path for future physical tests. Earlier hardware observations live
in [HARDWARE.md](HARDWARE.md).

| Stage | Work | Exit evidence |
| --- | --- | --- |
| 1 | Remove unrelated boards, the Velvet-based image builder and Velvet kernel/tools/repositories | Done: repository contains only the d-i path; safe gate passes |
| 2 | Prototype official Debian Installer with Debian ChromeOS components; compare existing Chromebook solutions, live-build and Calamares | Reproducible installer kernel/initrd/DTB packaging; display, keyboard, storage and network access demonstrated; no replacement account wizard |
| 3 | Standard Debian installation and personal account | d-i locale, keyboard, network, hostname, name, username, password, timezone, disk and task selection; no default credentials or autologin |
| 4 | Integrate required kernel, DTBs, firmware and Depthcharge boot | Only necessary overrides; kernel/module ABI matched; signed images fit slots; unique root identity; audio enabled with reviewed UCM |
| 5 | Build bootable installation media with existing Docker/VM and native ARM64 Actions | Downloadable media, pinned inputs where available, manifest and SHA256; no generated images tracked |
| 6 | Validate on disposable virtual disks | Guided install, cancellation, invalid/busy targets and failure paths; GPT/kernel/root checks; baseline comparison; no real disks exposed |
| 7 | Test installer on physical Magneton | Verified identity, backup/recovery and exact-target approval; external installer boot, explicit disk confirmation, successful install and cold boots |
| 8 | Resolve hardware and OS integration | Measured GNOME/Wayland performance; graphics/video/network/IPv6/keyring/account/suspend/power results; attended headphone and low-volume speaker results |
| 9 | Reliable kernel updates and recovery | Debian package lifecycle, initramfs hooks, known-good slot, failed-update rollback and recovery tested in VM and on device |
| 10 | Maintainable installation images | Repeatable local/native CI builds, published test status, manifests/hashes and recovery instructions; release only when authorised |

## Releases

| Release | Status | Goal |
| --- | --- | --- |
| 0.5.0 | Beta (live testing), 2026-12-05 | First public image. Collect hardware test reports and installer logs from testers. |
| 0.5.x | Planned | Fixes from beta feedback, through APT updates, and new images when the installer needs them. |
| 1.0.0 | Planned | Stages 7–9 passed on a fresh installation. First stable release, without the `TILLYOSLOG` volume. |

## Current milestone: first Debian Installer image for physical testing

Deliver `tillyos-magneton-debian13-dvd-installer-arm64.img` (+ `.zst`, SHA256SUMS,
manifests and reports) built from official Debian 13 d-i with only the Magneton
overlay described in [DEBIAN-INSTALLER.md](docs/DEBIAN-INSTALLER.md).

| Acceptance item | Evidence | State |
| --- | --- | --- |
| Debian kernel, udebs and modules share one ABI; Magneton DT drivers present | Validator ABI check; DT-compatible-to-module audit | 7.3.4 ABI validation passed; full DT driver audit recorded for the earlier 6.12 baseline only |
| Signed FIT, three Magneton DTBs, GPT kernel attributes, command line, medium protection | `tillyos installer validate`, `cargo test` | Done (structural) |
| Unattended install onto a throwaway virtual disk; medium unchanged | `tillyos test install`, `tillyos installer inspect-target` | Passed with guided swap, DKMS modules and the on-disk `/tmp` policy in native ARM64 run 46978570363 |
| Debian kernel update writes the other slot as a one-shot try | `tillyos test kernel-update` (emulated, no Depthcharge) | Passed with guided swap in run 46978570363: slot 1 blessed and preserved, slot 2 marked for one try |
| Native ARM64 Actions build running the same checks | `magneton-installer.yml` run | Run 46978570363 |
| External boot reaches d-i; display, keyboard, Wi-Fi, storage | Owner, physical test plan A | The 7.3.4 diagnostic image `31908407…` reached the mirror over Wi-Fi and installed to eMMC. Recheck the latest standard image and verify its medium protection on hardware |
| Graphical installer on the internal display; text fallback when X fails | Owner, physical test plan A (`dmesg \| grep tillyos:`); hook tests in `cargo test` | Hook, validator and emulated text-mode checks only. Physical graphical boot and the `--text` medium pending |
| Built-in F-keys reach a shell in d-i and a text login after installation | Owner, physical test plans A and B | F1–F10 kernel mappings verified on the existing Magneton installation with a local rule. Installer and freshly installed system console switching pending |
| Interactive install to a spare external disk, login, cold boot | Owner, physical test plan B | Spare external disk not tested. Diagnostic candidate installed to eMMC and observed running GNOME Wayland with password/keyring login |
| Kernel update and firmware fallback | Owner, physical test plan C | Emulated slot update passed on the earlier standard image. Physical update and fallback remain pending |

The owner verified CPUFreq and the patched CPU/CCI SVS driver on the existing
installation. Verify both policies after a fresh install, compare Wi-Fi on a
known-good dual-stack network, and test a kernel update and firmware fallback
with a recovery path. GNOME Wayland hardware acceleration is verified.
Performance, codec execution and suspend remain to be tested.

Treat the suspend session loss as critical. All `pm_test` stages pass. Deep
suspend wakes in firmware, but the machine is then reset or powered off
before Linux resumes. Stock s2idle is reset by the EC sleep-hang timer. With
that timer disabled, one s2idle cycle resumed and stayed up, so new
installations now use s2idle with the EC timeout set to infinite (hardware
follow-up, third pass). Before accepting it as the permanent policy, run an
attended `systemctl suspend`, lid close/open and key wake, and measure idle
drain; that measurement decides whether deep needs further work. Capture the
EC console on first read after any reset. Exit evidence: suspend/resume and
lid close/open keep the session, with no reset in the report.

Audio: the speaker works on the owner's installed system (2026-12-02) with two
pinned DKMS kernel fixes. Native ARM64 run 46978570363 verified their
registration and both module builds in emulation. Check attended speaker
playback and microphone capture after a fresh physical install. Confirm the
internal mic starts at +19 dB for a new account, preserves subsequent level
changes, and records audible speech in GNOME Camera with visible video playback.
Headphones are
deferred by the owner. Touchpad measurements found
clean hardware data, so no quirk is justified. The remaining work is the owner's GNOME settings trial.
Developer Mode already boots internally by default with external recovery
enabled. A shorter screen needs Ti50 CCD and write-protect removal, so it stays
an owner decision outside installer automation.
[Hardware follow-up](docs/MAGNETON-HARDWARE-FOLLOWUP.md)

Completed supporting work: the Rust wireless gate now checks the SDIO driver,
dependency chain, regulatory/WPA files and all three DT power links. The passive
hardware report records actual SDIO IDs, RFKill and link state and is delivered
as a standard `tillyos-tools` Debian package. These checks make the next physical
Wi-Fi investigation reproducible; they do not establish radio functionality.
The package inventory now includes installed packages on hold. Regenerating
installer kernel pins publishes the complete lockfile atomically.

### Local reliability validation (2026-12-04)

Partition extraction preserves existing output on a failed copy. The VM
installer uses per-run loopback ports and supplies network answers before
fetching the preseed. The DVD validator checks the pinned wireless authentication
package and its installer index entry. Image validation works outside a
checkout, Settings recognises GNOME Classic consistently, and the passive
hardware report tolerates an unreadable firmware console.

The Debian gate passed 184 tests. Windows CLI and Settings tests, installer
ShellCheck and Debian package smoke checks passed. The rebuilt standard DVD
passed structural validation with 140 FIT hashes, 1,560 modules and all three
Magneton device trees. Physical installation and recovery gates remain above.

## Hardware readiness and user experience (2026-12-03)

The existing Magneton installation supports desktop experience work in parallel
with hardware validation. General installation readiness still requires
physical evidence on the current installer and recovery path.

- **Observed on Magneton:** USB installer boot and interactive eMMC install
  with the diagnostic image, signed eMMC boot, GNOME Wayland with Panfrost
  OpenGL, Wi-Fi over IPv4, keyboard and touchpad, attended speaker playback,
  webcam capture and CPU frequency scaling. The CPU-only SVS trial held up
  under load, with two temperature overshoots and no proven battery savings.
- **High severity:** deep suspend resets the AP on wake. s2idle (now the
  installed default) resumed in one direct test; lid close and idle drain
  are not yet tested. Physical kernel update, failed-slot fallback, external recovery and a fresh installation
  with the current overlay are release gates.
- **Known limitations:** Vulkan uses software rendering. GNOME Camera
  playback worked with an application-local software decode workaround and
  corrected microphone routing and gain on the owner's installation. Those
  defaults still need a fresh-install test.
- **Coverage pending:** verify IPv6 on a known-good dual-stack network,
  Bluetooth pairing, headset and jack detection, USB-C display and PD,
  hardware video acceleration in representative apps, and post-reboot SVS.
  Required Wi-Fi and SOF firmware is identified in the current build inputs.
  Recheck loaded firmware and deferred probes on the fresh installation.

See the [hardware matrix](HARDWARE.md) and [installer test plan](docs/DEBIAN-INSTALLER.md#physical-test-plan)
for the underlying evidence and outstanding tests.

Branding is packaged and tested in containers ([Branding](docs/BRANDING.md)).
Exit evidence for this stage:

- the packages installed on a test Magneton show the default light and dark
  wallpapers, the GDM logo and the accent colour;
- removal returns Debian's theme and keeps user preferences (the installer
  installs every TillyOS package by default since 2026-12-03, with no
  opt-out);
- Plymouth has its own activation gate: measure boot time and signed
  slot-image size, check password prompts and text fallback, and verify
  recovery on Magneton.

## TillyOS Settings (Chromebook hardware settings)

`crates/tillyos-settings`, a Slint app in the GNOME style ([docs/SLINT.md](docs/SLINT.md)).

- Done (2026-12-03): top row as media keys or F1–Fn, Search key as Caps Lock,
  no password at the machine (polkit), Debian package, GNOME top-bar
  Keyboard menu (Shell extension; first load after the next login).
- Next: boot-screen delay (GBB `0x01`, 2 s or 30 s). Needs a one-time Ti50
  CCD unlock with power-button presses; the app must warn before each
  press and show the prompts. Password once, kept a few minutes
  (`auth_admin_keep`).
- TODO: KDE Plasma integration: a System Tray / Plasma widget in QML with
  the same toggles, calling the same `tillyos-settings keyboard` commands as
  the GNOME extension (see the desktop-integration rule in docs/RUST.md).

## Ongoing engineering requirement: incremental Rust migration

Rust is the primary language (
[docs/RUST.md](docs/RUST.md)). This is not a separate rewrite stage: each
Python or substantial shell component moves to Rust when it next needs a
functional change, and the old version is removed in the same change. The Cargo
workspace and native ARM64/x86-64 formatting, Clippy and test gates are established.
Installer construction/validation, passive hardware reports and QEMU smoke/install/
update tests now use Rust. The audit in docs/RUST.md lists the remaining scripts;
the Debian Installer milestone keeps priority and no migration is scheduled on its own.
