# Magneton hardware and boot follow-up, 2026-12-02

Lenovo 14M868, Magneton SKU 393221, Debian 13.8 ARM64,
`7.3.4+deb13-arm64`, `Google_Steelix.15194.384.0`, Ti50. Native eMMC boot
works. See the [first-boot baseline](MAGNETON-FIRST-BOOT.md) for the image
hash and hardware inventory.

Second, on-device diagnostic pass, same day and installation, checkout
`2852500`. Read-only except for one installation. With owner approval, Debian
`cargo`, `rustc`, `rustfmt`, `rust-clippy` and `libinput-tools` were installed.
Three short touchpad recordings were attended by the owner. Each section has a
**Second pass** block. No suspend, module load, audio, firmware or boot-slot
operation was performed.

| Issue | Observation at the second pass | Classification | State at the second pass |
| --- | --- | --- | --- |
| Native internal boot | Working | — | Owner-observed |
| Suspend/resume | Session lost; firmware log shows deep suspend, wake, then AP reset | Chromebook-specific hardware integration (kernel/firmware resume path); cause unproven | Open, critical |
| Audio | No sound | TillyOS policy (deliberate block); upstream UCM missing | Open, by design until speaker-safe tests |
| Touchpad | Works; owner reports poor feel | Hardware/kernel data clean; libinput/GNOME policy | Settings trial pending |
| Developer Mode screen | Works; 30 s delay | Stock firmware behaviour; change needs Ti50 WP removal | Optional, outside TillyOS automation |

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

### Second pass: the firmware saw the wake, then the AP was reset

The coreboot memory console (`/sys/firmware/log`, world-readable through
`memconsole_coreboot`) survives these resets and held three boot records.
After the failed boot's `jumping to kernel`, MediaTek TF-A logged entry to
system suspend (`suspend: dram total blocked`, SPM wake-source dump). Then:
`wake up by R12_EINT_EVENT_B, timer_out = 0`, an external interrupt
(lid, key, power button or EC). The next line is a new bootblock reporting
`WDT: Status = 0x0` and `WDT: Last reset was cold boot`. Linux had suspended,
the SPM reached deep suspend and woke on a real event, and then the AP was
reset before Linux logged any resume message. An ordinary `reboot` also
reports `cold boot` here, so that string does not identify who reset the AP.
It rules out a MediaTek TOPRGU watchdog *status* only. The suspend had been
requested from the desktop; logind recorded no lid event.

`tillyos hardware report` (schema 5) now derives this without root or raw
text: `firmware_log.previous_boot` showed `firmware_wake_count: 1`,
`last_wake_source: R12_EINT_EVENT_B`, `reached_kernel: true`; the current
boot shows zero wakes. Use it before and after every suspend test.

Further findings:

- Debian's kernel has `CONFIG_PSTORE_CONSOLE` unset. Ramoops therefore keeps
  only oops/panic dumps (`max_reason=2`), never the console of a failed
  resume. None was stored. `kernel.panic=0`, so a panic would have hung
  rather than rebooted.
- The ChromeOS EC console was not preserved. Reading
  `/sys/kernel/debug/cros_ec/console_log` drains the kernel's copy of the EC
  log, which held entries from before this boot. A first read was interrupted
  and its output lost. After the next failure, make the **first** read
  `sudo timeout 3 cat /sys/kernel/debug/cros_ec/console_log > ec-console.txt`
  (the file blocks; `timeout` is required). EC uptime (~4.2 h) exceeded the
  AP's, so the EC itself was not reset.
- Kernel 7.3.4 sources: PSCI `SYSTEM_SUSPEND` calls
  `pm_set_suspend_via_firmware()`, so `cros_ec` sends the EC
  `HOST_SLEEP_EVENT_S3_SUSPEND` for `deep`. For `s2idle`, Debian's
  `CONFIG_ACPI=y` makes `cros_ec` send `S0IX_SUSPEND`. In the referenced
  ChromeOS EC source, the shared command records the S0ix event and can return
  success. The MT8186 handler starts and completes sleep tracking for the S3
  events. After an attended s2idle trial, record `last_resume_result` from EC
  debugfs alongside session continuity and the wake log. The installed EC
  firmware's behaviour needs that physical check.
  [Shared host sleep command](https://chromium.googlesource.com/chromiumos/platform/ec/+/cb2ee202a12a40154b2ce9c7a522af6d22271c36/power/host_sleep.c)
  · [MT8186 event handler](https://chromium.googlesource.com/chromiumos/platform/ec/+/cb2ee202a12a40154b2ce9c7a522af6d22271c36/power/mt8186.c#649)
- The EC's MT8186 power sequencer
  ([`power/mt8186.c`](https://chromium.googlesource.com/chromiumos/platform/ec/+/cb2ee202a12a40154b2ce9c7a522af6d22271c36/power/mt8186.c))
  resets the AP on an AP watchdog signal (`AP_EC_WDTRST_L`) once it is no
  longer suspended. It forces shutdown if AP reset stays asserted for one
  second during S3→S0. Either path matches the observed sequence. Neither is
  proven without the EC console.
- `mtk_wdt` stops the watchdog across suspend only when userspace opened it.
  The kernel device is `inactive` and systemd's runtime watchdog is off.
  Whether firmware left the hardware watchdog running (`WDOG_HW_RUNNING`,
  pinged by the kernel and not stopped on suspend) was not read. That needs a
  register read and is the cheapest hypothesis to confirm or exclude next.
- PSCI 1.1 with `SYSTEM_SUSPEND`, OSI unsupported. Fifteen wakeup devices,
  including the touchpad (`2-002c`, enabled) and EC keyboard.

Classification: Chromebook-specific hardware integration in the kernel or
firmware resume path. Not a TillyOS installer defect and not standard Debian
policy. No upstream fix was identified; the search found no public MT8186
mainline resume result for this SKU.

Next, each step one attempt, only with the owner's approval at the time, and
with work saved (a failure ends the session):

1. Before: `tillyos hardware report`, `journalctl -b` boot ID, and
   `echo 1 | sudo tee /sys/power/pm_print_times /sys/power/pm_debug_messages`.
2. `pm_test=devices`: `echo devices | sudo tee /sys/power/pm_test`, then
   `systemctl suspend`. The kernel suspends every driver and resumes after
   about five seconds without entering firmware. Restore with
   `echo none | sudo tee /sys/power/pm_test`. Pass narrows the fault to
   platform, firmware or EC. Fail points at a named driver callback in the
   journal.
3. If step 2 passes: `platform`, then `processors`, then `core`, one per approved attempt.
4. One `s2idle` cycle through the `/run/systemd/sleep.conf.d/` drop-in above.
5. After any reset: the EC console first-read above, then
   `journalctl -b -1 -k`, then `tillyos hardware report`.

**Result, step 2 (2026-12-02, boot `3dabecde…`, audio still blocked):**
`pm_test=devices` passed in 5.9 s. `suspend_stats` went to success 1, fail 0,
and every device suspend/resume callback returned 0. Devices suspended in 210
ms and resumed in 233 ms; the slowest was `wiphy_resume`, 0.2 s. The only error
line, `mtk-ccifreq cci: failed to add devfreq device: -517`, is the existing
CCI deferred probe. The fault therefore lies below the ordinary device
callbacks: late/noirq callbacks, PSCI `SYSTEM_SUSPEND`/TF-A/SPM resume, or the
EC. Steps 3–5 were not run: the session's permission policy refused the
`platform` attempt.

### Third pass (2026-12-03): s2idle works with the EC sleep timer disabled

Same installation, kernel `7.3.4+deb13-arm64` with the SVS, IT6505 and
sound-card DKMS modules loaded, charger connected. Owner-approved. Each
step wrote `/sys/power/state` directly, with `pm_print_times` and
`pm_debug_messages` on.

- A second field failure: on boot `f225d0fe…`, a lid close at 08:53 ended in
  `PM: suspend entry (deep)`, and the EC had also been reset when the
  machine came back.
- `pm_test` `platform`, `processors` and `core` passed (5.7–5.8 s each,
  `suspend_stats` success 1→3, fail 0). Late/noirq callbacks, CPU hotplug,
  SVS re-init and syscore are clean, so the deep failure is below Linux's
  PSCI call.
- **s2idle as shipped fails.** Debian's `CONFIG_ACPI=y` makes `cros_ec` send
  `HOST_SLEEP_EVENT_S0IX_SUSPEND`. The MT8186 EC has no S0ix state, and the
  AP never asserts its S3 signal in s2idle, so the EC's sleep-hang timer
  expires. The host woke after 9.9 s from IRQ 29, not from the 20 s RTC
  alarm. `cros_ec` then warned `EC detected sleep transition timeout. Total
  sleep transitions: 0`, and the AP was reset about 20 s later. In the
  referenced EC source, the soft hang arms a hard-hang timer that calls
  `chipset_reset(CHIPSET_RESET_HANG_REBOOT)`. Its counters reset only on an
  S3→S0 transition, which s2idle never makes.
  [host_sleep.c](https://chromium.googlesource.com/chromiumos/platform/ec/+/cb2ee202a12a40154b2ce9c7a522af6d22271c36/power/host_sleep.c)
- **s2idle with `suspend_timeout_ms` = 65535** (`EC_HOST_SLEEP_TIMEOUT_INFINITE`,
  written to `/sys/kernel/debug/cros_ec/suspend_timeout_ms`) passed. It
  suspended for 19.2 s and woke on the RTC (IRQ 217). The EC reported no
  warning and `last_resume_result` 0. The boot ID was unchanged 105 s after
  resume.
- Deep suspend remains broken. In `power/mt8186.c` the EC forces shutdown
  (`CHIPSET_SHUTDOWN_WAIT`) if AP reset stays asserted for one second during
  S3→S0. That matches a firmware wake followed by the machine being off, but
  it is not proven: the 16 KB EC console had been overwritten by USB-PD
  messages when it was read.
- Incident: the session that ran the tests resent an interrupted suspend
  command after each reset, causing two unintended s2idle attempts. The
  test runner now needs a separately written, single-use arming token.

The installer now installs `MemorySleepMode=s2idle` and
`tillyos-cros-ec-sleep-timeout.service`, which `systemd-suspend.service`
requires. A failed timeout write therefore refuses the suspend instead of
letting it end in a reset. The same files are installed on the owner's
system. Still required before this is the accepted policy: an attended
`systemctl suspend` and lid close/open through logind, a keyboard wake, and
an idle-drain measurement. s2idle saves less power than deep, so the drain
figure decides whether deep needs further work.

## Audio before the block was removed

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

### Second pass: what blocks audio and what a safe trial needs

**Installed-system state (2026-12-02, owner-approved):** the modprobe block is
removed, the PR #814 profile is installed, and `/etc/kernel/cmdline` is
`console=tty0 quiet`. `depthchargectl build` produced a signed image with
`kern_guid=%U console=tty0 quiet root=UUID=<current root>`. It has **not**
been written: the session's permission policy refused `depthchargectl write`.
Blessed slot 1 still carries the block, so audio stays off until slot 2 is
written and booted. That write also drops the inherited diagnostic arguments.

**After booting the unblocked kernel (slot 2, blessed):** every sound module
loads (SOF firmware 2:0:0, ABI 3:22:1), but no card registers. `aplay -l`
shows none, and the card stays in `devices_deferred` with
`sound: mt8186_mt6366: I2S3: codec dai not found`. Root cause, a kernel/DT
mismatch: the Corsola DT lists the IT6505 DP bridge (`dp-bridge@5c`) and the
RT1019P as the two I2S3 codecs. Kernel 7.3.4's `ite-it6505.c` leaves all its
audio code `__maybe_unused` and registers no `hdmi-codec` DAI, so ASoC waits
forever. The module block had hidden this defect. Dropping the IT6505 from the
DT link is no workaround: the I2S3 init calls `snd_soc_component_set_jack()`
on codec 0, which the RT1019P does not implement.

Upstream fix, unmerged: Daniel Golle, "drm/bridge: it6505: DP audio support +
shared-DAI hw_params fix". Patch 12 adds audio; patch 13 accepts hw_params
without an encoder (the shared Steelix I2S3). v6 has Angelo Del Regno's
Reviewed-by and Tested-by on Steelix (sound card, speakers, mic, headset).
Latest is v9 (2026-11-19). `CONFIG_DRM_ITE_IT6505=m`,
`CONFIG_SND_SOC_HDMI_CODEC=m` and no `MODULE_SIG_FORCE`, so the
patched driver can be built as a DKMS module until the series is merged.
[v6 thread](https://ratatoskr.run/lkml/2026/07/17317680/t) ·
[v9](https://ratatoskr.run/dri-devel/2026/11/17988475/t#m17988475)

**Speaker working, 2026-12-02 (kernel `7.3.4+deb13-arm64`, eMMC slot 1).**
The pinned series is built with DKMS from `usr/share/tillyos/dkms/tillyos-it6505-7.3.4+v9` in the installer overlay.
- *Hang during the first attempt:* the patched `ite_it6505` was swapped with
  `rmmod`/`modprobe` under the running display. The card registered, then the
  system froze without an oops, and the owner powered it off. Do not hot-swap
  the bridge driver. Load it from boot instead: DKMS module, then a rewrite of
  the slot.
- *Corrupted card name, with the module loaded from boot:* the card
  registered, but its name was freed memory (`@\x84i\xc4 Headset Jack`), so
  UCM found no profile. Cause: `mtk_soundcard_common_probe()` stores the
  devm-allocated `sof-…` topology name in the static card. The card defers
  until the IT6505 DAI appears, and each deferral frees that name. Fixed
  upstream in v7.3.6 (stable `bf389db13cf8`, plus `0bba01d40e43` for the
  deferred rebind). Debian ships at most 7.3.5. The pinned fixes are in
  `usr/share/tillyos/dkms/tillyos-mtk-soundcard-7.3.4+7.3.6fix`. An unpatched build of
  that source has the same `.text` as Debian's module.
- *Result:* the card is `sof-mt8186_rt1019_rt5682s`, and PipeWire offers
  "Speaker" through the UCM profile.
  1. Raw ALSA on `hw:0,26`: 440 Hz at −30 dBFS for 2 s, with the UCM speaker
     controls set by hand.
  2. `pw-play` of `Front_Center.wav` at volume 0.30 (missed by the owner) and
     at 1.00.

  The owner heard clean output each time they listened, with no noise.
  `EN_SPKR` (GPIO 150) went high only during playback and dropped once
  PipeWire suspended the device. No oops or hang occurred.
- The installer registers both with DKMS (`08tillyos-audio.sh`). The native
  ARM64 candidate workflow verified registration and both built modules on
  the emulated target.
- *Not yet done:*
  - Verify speaker playback after an attended fresh physical install.
  - Sustained loud playback is untested.
  - Microphone and headphones are untested; the owner deferred headphones.
  - WirePlumber triggers `UBSAN: shift-out-of-bounds` in
    `soc_mixer_reg_to_ctl` (`soc-ops.c:117`, shift 16777216) on one control
    read. The control is not yet identified.

**Speaker failed after s2idle, 2026-12-05 (same kernel release).** On the
installed Steelix SKU 393221 with the bridge and sound-card DKMS fixes
registered, the kernel logged s2idle entry at 06:20 and resume at 13:27.
From 13:29 through 13:58, the speaker PCM (device 26) repeatedly failed to
prepare. The MT8186 SOF firmware rejected IPC `0x30010000` with `-22` while
setting up `AFE1.OUT`; PipeWire reported `set_hw_params: Invalid argument`.
The speaker and microphone nodes were still listed. ALSA reported the
speaker PCM in `SETUP` with stereo S16_LE at 48 kHz while SOF debugfs still
reported firmware boot complete. The boot loaded SOF firmware
`2:0:0-475be` and topology ABI `3:22:1`. Neither of the two earlier retained
boots logged suspend or the `AFE1.OUT` failure. IPC `0x30010000` requests
creation of a DSP topology component. The next trace needs to show what
happened to that component across suspend and resume.
[Linux SOF IPC command definitions](https://github.com/torvalds/linux/blob/master/include/sound/sof/header.h)

This is one observed resume. A playback test before and after an attended
s2idle cycle on the same boot is still needed to determine whether suspend
triggers the failure and whether playback activity at suspend matters.

Restarting PipeWire and WirePlumber at 14:07 reproduced the DSP failure
during card probing, leaving Dummy Output as the only sink. A one-second
direct ALSA test with digital silence also failed. Unbinding the sound card
and DSP separately then left the DSP unable to bind. The probe reported
`of_reserved_mem_device_init failed` and `-EBUSY`. The upstream MT8186
driver's removal path does not release the reserved memory assignment.
The live ALSA card was unavailable after the rebind attempt. Use a fresh
boot to recover the card before further suspend testing.
[MT8186 SOF driver](https://github.com/torvalds/linux/blob/master/sound/soc/sof/mediatek/mt8186/mt8186.c)
  - Hostless_LPBK logs "atomic but Primary Codec is nonatomic" when capture
    starts.
  - The DKMS `BUILD_EXCLUSIVE_KERNEL` pins mean a Debian kernel update loses
    audio until both fixes reach Debian's kernel.

Installer finding: Debian Installer copied module-style kernel arguments into
the target. `/etc/modprobe.d/blacklist.local.conf` held `blacklist modprobe`,
from `modprobe.blacklist=…` parsed as a parameter of a module named
`modprobe`, and `local.conf` held `options tillyos log=tillyos.log`. Both are
no-ops. The first cannot recur without the block; the second recurs only for
diagnostic media.

**Update, same day:** the owner removed the block so that audio defects are
fixed rather than hidden. The repository no longer carries any of the three
layers below, and it installs the reviewed PR #814 profile into the target
(`08tillyos-audio.sh`). The staged order below still applies to physical
testing.

The block had three layers, all deliberate TillyOS policy:

1. The signed installed command line
   (`systems/chromebook_corsola/installer/overlay/usr/share/tillyos/target-kernel-cmdline`)
   and the installer command line carry `module_blacklist=snd,snd_sof_mt8186`
   and `modprobe.blacklist=…`. Changing them needs a new signed kernel image
   written to a Depthcharge slot.
2. `/etc/modprobe.d/magneton-audio-disabled.conf` installed by
   `05tillyos-audio.sh`: `blacklist` plus `install … /bin/false`.
3. The installer validator rejects a kernel with `snd` built in.

Nothing else is missing for probe. `firmware-mediatek` ships
`mediatek/sof/sof-mt8186.ri` (SHA256 prefix `5d048aff6b2a0d91`) and
`mediatek/sof-tplg/sof-mt8186.tplg` (`4a10a6ef9620aab6`), the exact names in
`snd-sof-mt8186.ko`. The DT `mediatek,adsp` phandle selects SOF. All codec,
AFE, SOF and machine modules exist as `.ko` files. The SOF card is
`sof-mt8186_rt1019_rt5682s` (UCM directory `sof-mt8186_rt10`).

Speaker amplifier facts:

- RT1019P has no I²C control, gain or protection. Its only control is
  `sdb-gpios = <&pio 150 0>` (`EN_SPKR`). The live pin is unclaimed,
  configured as an output and driven **low**, so firmware leaves the amp off.
  Read it with `sudo grep -E 'gpio-150|EN_SPKR' /sys/kernel/debug/gpio` and
  the `pinconf-pins` line for pin 150.
- `rt1015p.c` (7.3.4) requests the GPIO `GPIOD_OUT_LOW`. It raises it only
  on DAPM power-up of the speaker widget, holding 300 ms on first enable for
  the amplifier's self-calibration, and lowers it on power-down.
- The machine driver's `Speakers Switch` pin defaults to on. The speaker
  shares I2S3 with HDMI (`spk-hdmi-playback-dai-link`). So any stream that
  completes that path powers the amp, including a sound server opening raw
  PCMs while probing a card that has no UCM profile.

The downstream noise report placed the noise at boot. It disappeared once
GNOME/PipeWire started, and its root cause was never found. Probing raw PCMs
without UCM is a plausible mechanism. That is a hypothesis to measure, not
a finding.

UCM: Debian `alsa-ucm-conf` 1.2.14 has nothing for MT8186.
[alsa-ucm-conf PR #814](https://github.com/alsa-project/alsa-ucm-conf/pull/814)
(Daniel Golle, 2026-07-18, open) supersedes #368 as the candidate. Its author
reports speaker, headphones, both microphones and jack detection on Steelix
with Debian and PipeWire. The speaker is enabled only in the `Speaker`
device's `EnableSequence`: AFE `I2S3_CH1/CH2 DL2_CH1/CH2` interconnects plus
`Speakers Switch`. `BootSequence` touches only RT5682S routing. The patch was
reviewed here; it is not merged or installed.

Safe trial order. Each stage needs explicit approval and records `EN_SPKR`
throughout:

1. Headphones and microphones only, speaker path never selected: profile
   from #814 present before the modules can load, then a one-off boot without
   the command-line block from a separately signed slot (blessed slot 1
   untouched, rollback by default). Sample `EN_SPKR` from module load
   through PipeWire start, headphone playback and plug/unplug.
2. Only if it stays low throughout: an attended low-volume speaker test.
3. Then suspend/resume with audio loaded (after suspend itself works).

The permanent change, once stages 1–2 pass, is to replace the block with the
reviewed UCM, pinned until Debian ships it upstream, and keep the validator's
built-in check.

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

### Second pass: measured, the input data is clean

Identification: the HID descriptor has only a boot mouse plus Synaptics
vendor RMI reports, with no digitizer or precision-touchpad collection. So
`hid-rmi` with RMI4 function F11 is the only multitouch path, as on ChromeOS.
I²C bus 2 runs at 400 kHz. The fallback `elan,ekth3000` node is
`fail-needs-probe`. Evdev: clickpad (`INPUT_PROP_BUTTONPAD`), X/Y fuzz 0,
pressure 0–255, contact width 0–15, tool type, five slots. Libinput 1.28.1
applies no quirk. Its `ModelChromebook` quirk has no code path in this
release, and ChromeOS has no Corsola-specific CMT touchpad configuration.

Owner-attended `libinput record` captures, touchpad node only:

| Recording | Result |
| --- | --- |
| Slow one-finger strokes, 10 s | 814/883 frames 7–8 ms apart (~130 Hz). About 4% of intervals 14–22 ms (occasional missed report). 0.0–2.4 mm per frame, one sub-0.3 mm reversal, no jumps. Pressure while moving mostly 40–70 |
| Light taps, 10 s | 7 taps of 86–115 ms, first-frame pressure 47–55, ≤0.1 mm movement |
| Two-finger scroll, 10 s | `BTN_TOOL_DOUBLETAP` and two tracked slots in 661 frames |

Libinput's default pressure thresholds without a quirk are 12%/10% of range
(≈30/25 here), well below every measured contact. Its tap limits are 180 ms
and small motion; every tap satisfied them. A pressure, size or palm quirk is
therefore **not** justified, and no kernel, DT or firmware defect was found.

The remaining factors are standard libinput/GNOME policy:

- GNOME touchpad speed is `0.3106…`, not the default `0`. Something or
  someone changed it.
- With tap-and-drag enabled (the GNOME default), libinput 1.28.1 sends a
  tap's button *release* only after the drag timeout
  (`evdev-mt-touchpad-tap.c`, `TAP_EVENT_RELEASE`). Applications that act on
  release therefore respond late to every tap.
- Adaptive acceleration differs from ChromeOS's gestures library by design.

Owner options, one at a time, each reversible:

```bash
gsettings set org.gnome.desktop.peripherals.touchpad speed 0          # restore: 0.31063829787234032
gsettings set org.gnome.desktop.peripherals.touchpad tap-and-drag false  # restore: true
gsettings set org.gnome.desktop.peripherals.touchpad accel-profile flat  # restore: default
```

These are per-user desktop preferences, not hardware integration. TillyOS
should not ship them as defaults. Only a reproducible defect would justify
an upstream libinput quirk. `libinput debug-gui` (in `libinput-tools`) shows
touches live for further checks.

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

### Second pass: current settings read without crossystem

- Firmware: RO `Google_Steelix.15194.92.0` (bootblock built 2023-06-09);
  active RW `Google_Steelix.15194.384.0` (romstage built 2026-02-25),
  `mainfw_type developer`, `recovery_reason 0`, Ti50 `RW_A 0.23.322`.
- GBB flags `0x00000000` by three routes: the firmware log
  (`GBB flags are 0x0`), the report's `firmware_log.*.gbb_flags`, and
  `futility gbb --get --flags` on a read-only `GBB` dump.
- NV boot preferences read with
  `sudo flashrom -p linux_mtd --fmap -i RW_NVRAM -r nv.bin` (read only).
  RW_NVRAM is at `0x57b000`. The latest 16-byte vboot v1 record has `DEV`
  byte `0x01`. Decoded against vboot `2nvstorage_fields.h`:
  `dev_boot_usb=1`, `dev_boot_signed_only=0`, `dev_boot_altfw=0`, default
  target `0` (internal disk). No disable-dev request.
- Write protection: the SPI status register reports protection of
  `0x000000–0x3fffff` in **hardware** mode, and the GBB (`0x3f3000`) lies
  inside it. `crossystem wpsw_cur` printed `0`, which conflicts with that; it
  is the same field that previously failed with GPIO ioctl errors. Do not
  treat WP as off.
- Debian's `crossystem` cannot read or write NV settings, because it calls
  `flashrom -p host`, a programmer Debian's flashrom 1.4.0 lacks. This is a
  Debian packaging limitation.

Assessment of the requested behaviour:

| Goal | Today | Needs |
| --- | --- | --- |
| Boot TillyOS internally by default | Already set (default target internal) | Nothing |
| External boot for recovery | Already enabled (`dev_boot_usb=1`) | Nothing; Ctrl+U |
| ~2 s screen, no timeout beeps | 30 s; beeps at 20 s; Ctrl+D skips | GBB `0x01` |
| Prevent accidental return to verified mode | Requires the menu item and confirmation | GBB `0x08` |
| Keep external boot after an NV reset | NV only | GBB `0x10` |

On Ti50 the GBB can only be written after opening CCD with `gsctool` (not
packaged in Debian; normally run from ChromeOS, physical presence for up to
about five minutes) or a SuzyQ cable. Then hardware WP must be disabled and
`AllowUnverifiedRo` set so AP RO verification accepts the change.
[MrChromebox: Ti50 has no battery-disconnect WP method](https://docs.mrchromebox.tech/docs/firmware/wp/disabling.html).
Those steps lower the device's security permanently until reversed. They
were not verified on Magneton and are not a "simple, safe" procedure.
Established tools cover the write once WP is off: Debian
`futility gbb --set --flags=0x19` on a `GBB` dump, and
`flashrom -p linux_mtd --fmap -i GBB -w`. A TillyOS firmware tool is not
justified. Recommendation: keep `0x0` and use Ctrl+D. Treat `0x19` as an
expert, owner-performed option documented here, never installer automation.
