# Magneton hardware and boot follow-up, 2026-12-02

Lenovo 14M868, Magneton SKU 393221, Debian 13.8 ARM64,
`7.3.4+deb13-arm64`, `Google_Steelix.15194.384.0`, Ti50. Native eMMC boot
works. See the [first-boot baseline](MAGNETON-FIRST-BOOT.md) for the image
hash and hardware inventory.

## Critical: deep suspend loses the session

In the previous boot, systemd-suspend froze the user slice and invoked suspend.
The kernel's final record was `PM: suspend entry (deep)` at monotonic 1670.220 s.
The journal contains no suspend exit, PID 1 shutdown sequence, panic or watchdog
reset for that attempt. Both the live and archived pstore directories are
empty. The earlier boot does have an orderly shutdown and a watchdog warning
during that shutdown, a separate event. The evidence establishes where the
failed attempt stopped producing logs. It cannot distinguish a resume hang,
kernel crash or platform reset after that point.

The live system reports `freeze mem disk` and `s2idle [deep]`. There is no
effective systemd sleep override. The EC keyboard, touchpad and Wi-Fi/USB
devices are present in the kernel wakeup inventory. Both MTU3 USB DT nodes
already have `wakeup-source`, consistent with the upstream USB wakeup fix
merged for v6.14. Older downstream Magneton testing reported immediate
wakeups even with that change. A separate Steelix report describes losing
the session and returning to the Developer Mode screen with different GBB
flags. ChromeOS
uses powerd to select suspend mode and its MT8186 EC implements host
S3 suspend/resume notifications and hang handling. These sources supply
comparison points; no successful Linux resume baseline for this SKU and
firmware was established. [MediaTek v6.14 DTS pull](https://lists.infradead.org/pipermail/linux-mediatek/2025-January/088053.html)
· [Prior Magneton results](https://github.com/velvet-os/imagebuilder/issues/228)
· [Steelix session loss report](https://github.com/velvet-os/imagebuilder/issues/429)
· [ChromeOS powerd](https://chromium.googlesource.com/chromiumos/platform2/+/e50c082443fa9ef11a5778e9ff46a1b823422027/power_manager/docs/suspend_resume.md)
· [MT8186 EC power sequence](https://chromium.googlesource.com/chromiumos/platform/ec/+/cb2ee202a12a40154b2ce9c7a522af6d22271c36/power/mt8186.c)

TillyOS owns the board integration investigation. Exact failing callback or
firmware transition is unknown. The Rust report now records available and
selected memory sleep modes and per-boot suspend counters. Counters reset at
boot; zero failures after a reset cannot confirm a successful resume.

With explicit approval and saved work, trial one `s2idle` cycle using a
temporary `/run/systemd/sleep.conf.d/` drop-in with `[Sleep]` and
`MemorySleepMode=s2idle`. Debian systemd reads this on invocation, so no
service restart or kernel rebuild is required. Check the effective config
with `systemd-analyze cat-config systemd/sleep.conf`. Record the boot ID for
local comparison, suspend journal, counter changes, wake source and whether
the original session survives. After an attended success, test lid close/open
under separate physical test conditions and measure idle drain before choosing
an installed default. Remove the trial drop-in and restore the previous
runtime mode after testing, or reboot to clear the temporary configuration.
A failed trial calls for previous-boot journal and pstore collection before
trying the next change.

## High: audio intentionally disabled

The installer and installed boot command lines block `snd,snd_sof_mt8186`
using both `module_blacklist=` and `modprobe.blacklist=`. The installed
`/etc/modprobe.d/magneton-audio-disabled.conf` also blacklists both and uses
`install … /bin/false`. A dry-run resolves `snd` to that install rule.
No ALSA cards are visible. PipeWire/WirePlumber running with Dummy Output
is the expected consequence.

The live DT describes the MT8186 DSP and MT6366 machine card, an RT1019P
speaker amplifier, RT5682S headset codec, digital microphone path, and
separate headset playback/capture and speaker/HDMI DAI links. The kernel has
the corresponding modular drivers. The installed `firmware-mediatek`
already provides `mediatek/sof/sof-mt8186.ri` and
`mediatek/sof-tplg/sof-mt8186.tplg`. Debian's `firmware-sof-signed` is absent.
Its trixie archive contains a similarly named board topology under
`intel/sof-tplg`; installing that package alone does not establish that the
MediaTek driver selects it. Debian `alsa-ucm-conf` 1.2.14 has no MT8186 profile.
ChromeOS Steelix uses the same codec family. ALSA UCM proposal #368 remains
open and its boot sequence includes speaker routing, so it is unsuitable as
a headphone-only safety measure. The prior downstream build still reported
abnormal noise on boot. No safe upstream resolution was confirmed.
[ChromeOS Steelix DT](https://chromium.googlesource.com/chromiumos/third_party/kernel/+/HEAD/arch/arm64/boot/dts/mediatek/mt8186-corsola-steelix.dtsi)
· [ALSA UCM proposal](https://github.com/alsa-project/alsa-ucm-conf/pull/368)
· [Downstream boot-noise report](https://github.com/velvet-os/imagebuilder/discussions/369)

Keep the existing speaker restriction. A headphone or microphone trial
requires an approved test image with evidence that the speaker amplifier
stays off from kernel probe through userspace and suspend/resume. Confirm
the card name, firmware and exact topology before selecting a UCM profile.
A muted desktop slider or leaving the UCM Speaker device unselected cannot
establish safety during early probe. No sound module was loaded for this
follow-up.

## High: touchpad works with poor reported feel

The device is Synaptics TM3553-003, I²C HID `06cb:cde1` revision `0100`,
bound to `i2c_hid_of` and `hid-rmi`. Kernel capabilities show 2034 × 1334
positions at 20 units/mm, five concurrent slots, pressure 0–255, and
touch-major/minor 0–15. Udev classifies it as a touchpad. Debian libinput
1.28.1 reports a 102 × 67 mm pointer/gesture device with adaptive and flat
acceleration, two-finger scrolling, clickfinger and disable-while-typing.
The libinput quirk query returned no applicable entries. GNOME Wayland has
tap-to-click, finger-based clicking, two-finger scrolling and
disable-while-typing enabled, with default acceleration profile and speed
+0.31. The earlier boot warning about a dummy `vddl` supply is a DT clue
with no demonstrated link to pointer quality.

A configuration or kernel defect remains unconfirmed. Compare GNOME
Settings → Mouse & Touchpad at midpoint speed versus the current setting,
then compare default versus flat acceleration if GNOME exposes it.
Evaluate one change at a time using slow cursor motion, fast swipes,
two-finger scrolling, typing with palms resting, taps and physical clicks.
An attended, touchpad-only libinput/evdev trace can measure report intervals,
jumps, contacts and rejected touches on a reproducible gesture. Raw ranges
alone do not justify pressure or palm thresholds. Any permanent quirk needs
measured evidence and a match scoped to Magneton and this device.
[Libinput pressure debugging](https://wayland.freedesktop.org/libinput/doc/latest/touchpad-pressure-debugging.html)

## Medium: Developer Mode timeout

Read-only inspection found FMAP at `0x20000`, GBB at `0x3f3000` within
`WP_RO`, and GBB v1.2 flags `0x00000000` on the AP SPI flash. The machine
is in Developer Mode and external boot has previously worked. Current
`dev_boot_usb` and `dev_default_boot` could not be read through Debian
`crossystem`. It invokes `flashrom -p host`, a programmer absent from Debian
flashrom 1.4.0. `wpsw_cur` emitted GPIO ioctl failures, so its value was
inconclusive. Hardware/software write protection and Ti50 CCD/RO verification
capabilities remain unverified. Do not infer them from the MTD node type
or use a Cr50 battery-disconnect procedure on this Ti50 machine.

| Bit | Effect in ChromiumOS sources |
| --- | --- |
| `0x01` | Timeout becomes two seconds instead of 30. This beats the normal timeout beeps at 20 and 20.5 seconds. Error beeps remain possible. |
| `0x08` | Force Developer Mode. The Corsola branch checks the bit when entering the return-to-verified-mode screen. |
| `0x10` | Allow external developer boot independently of the external-boot NV preference. |

The three bits sum to `0x19`. The Corsola 15194 firmware branch still
chooses the boot target from vboot's default-target policy, so `0x19`
does not itself select internal eMMC. The Developer Mode screen still
appears. With current firmware, the immediate internal-boot shortcut
(Ctrl+D or the internal-disk menu option) avoids waiting; Ctrl+U uses
external media when enabled. The shortcut and automatic timeout should
be confirmed on-device with known-good recovery media in reach.
[Gbb flag definitions](https://chromium.googlesource.com/chromiumos/platform/vboot_reference/+/main/firmware/2lib/2gbb.c)
· [Corsola delay constants](https://chromium.googlesource.com/chromiumos/platform/depthcharge/+/refs/heads/firmware-corsola-15194.B/src/vboot/ui.h)
· [Corsola boot actions](https://chromium.googlesource.com/chromiumos/platform/depthcharge/+/refs/heads/firmware-corsola-15194.B/src/vboot/ui/screens.c)

An optional future procedure should use established ChromiumOS vboot and
flash tools in a compatible environment with verified AP flash access,
board-specific Ti50 policy, a reviewed rollback path and independently
boot-tested recovery media. First verify the existing NV default target
and record the original flags. Any later change should preserve unrelated
bits, verify the result and test internal and external boot. Restoring
original flags requires the same approved flash access. No firmware write,
write-protection change or boot preference change was performed. TillyOS
should leave firmware configuration outside the unattended installer.
