# Magneton hardware and test matrix

Target: Lenovo IdeaPad Slim 3 Chromebook 14M868 (Magneton, Corsola, MediaTek MT8186, ARM64). The installed-system test observed Mali-G52 graphics, 7.7 GiB visible memory and 116.5 GiB usable eMMC capacity.

References: Linux `arch/arm64/boot/dts/mediatek/mt8186-corsola-magneton-sku39321{6,7,8}.dts`; Debian [depthcharge-tools](https://packages.debian.org/trixie/depthcharge-tools) board database.

The owner reports successful external USB SSD boot, internal eMMC installation
and native internal Debian boot on 2026-12-01. These are user-reported
observations, not independently collected diagnostic results.

| Component | Previous Velvet-based image (owner-reported) | TillyOS d-i image | Test |
|---|---|---|---|
| Board and memory | Not recorded | Magneton SKU 393221, eight CPU cores and 7.7 GiB visible RAM | Device tree, lscpu, free -h |
| External boot | Booted from USB M.2 SSD | **Observed (2026-12-02):** 7.3.4 diagnostic image `31908407…` booted from removable media and reached the Debian mirror | Ctrl+U reaches d-i language screen |
| Internal eMMC boot | Installed and booted after retries and a reboot | **Observed (2026-12-02):** booted signed and blessed slot 1 into GNOME. Slot 2 empty | Cold boot, kernel update and rollback |
| Display, keyboard in installer | n/a | **Observed (2026-12-02):** diagnostic image `31908407…` completed interactive d-i on the internal display; current standard image and top-row console switching remain pending | Physical test plan A1–A3 |
| Installation-medium protection | n/a | Emulated pass: native ARM64 run 46978570363, standard medium byte-for-byte unchanged; physical not run | Physical test plan A5 |
| Panfrost GPU | Not recorded | Mali-G52 hardware GL 3.1 and GLES 3.1 verified | Desktop workloads and video playback |
| Wayland / Vulkan | Not recorded | GNOME Wayland and XWayland use Panfrost; Vulkan exposes llvmpipe | Measure desktop performance |
| Video decoding | Not recorded | V4L2 hardware codec capabilities enumerated | Decode and encode known samples |
| Wi-Fi, Bluetooth | Not recorded | **Installer pass (2026-12-02, `reset-gpio` candidate `31908407…`).** Installed Wi-Fi works over IPv4. No IPv6 default route. Bluetooth adapter powered | Compare IPv6 networks; reconnect, pair and test coexistence |
| Keyboard, touchpad, USB-C | Not recorded | Synaptics TM3553-003 (`hid-rmi`, F11) works; owner reports poor feel. **Measured 2026-12-02:** ~130 Hz, smooth motion, taps and two-finger tracking clean; no quirk or kernel defect indicated. EC Type-C detected | Owner trial of GNOME speed 0 and tap-and-drag off; keys, USB data/PD and display hot-plug |
| Audio | Disabled by policy | **Speaker works (2026-12-02, owner's installed system, local DKMS modules only).** Kernel 7.3.4 plus DKMS `ite-it6505` (upstream v9 series) and `snd-soc-mtk-common` (7.3.6 stable fixes). Card `sof-mt8186_rt1019_rt5682s` with the UCM profile. Owner heard clean output via raw ALSA at −30 dBFS, then via PipeWire at volume 1.00. `EN_SPKR` high only during playback. Native ARM64 run 46978570363 verified DKMS registration and both built modules on the emulated target. See [follow-up](docs/MAGNETON-HARDWARE-FOLLOWUP.md) | A fresh physical install with attended speaker playback; sustained loud playback; mic, headphones (deferred by owner); UBSAN `soc-ops.c:117` on a mixer read |
| Webcam | Not recorded | Direct V4L2 capture worked on the owner's install. The owner confirmed GNOME Camera recording and playback with a per-process graphics workaround. | [Microphone and webcam follow-up](#microphone-and-webcam-on-the-owners-install-2026-12-03) |
| Battery, suspend and thermals | Not recorded | Battery and ten thermal zones report. Zero CPUFreq policies at boot: `mediatek-cpufreq` is never autoloaded and the little cluster sat at 2.0 GHz. **Approved one-time `modprobe mediatek-cpufreq` (2026-12-02, kernel 7.3.4+deb13):** `mtk-cpufreq` policies for CPUs 0–5 (0.5–2.0 GHz) and 6–7 (0.774–2.05 GHz) with `schedutil`. CCI devfreq starts in `passive` mode, and the little and big CPU zones bind `cpufreq-cpu0` and `cpufreq-cpu6`. SVS still fails because the driver requests `cpu-big-thermal` and the DT names `cpu-big0/1-thermal`. Two 60 s battery samples under desktop load (4.32 W before, 5.09 W after) are uncontrolled and inconclusive. An interleaved A/B test (A: pinned pre-driver clocks; B: `schedutil`) was invalidated when the charger was connected. Battery saving is therefore unmeasured. **90 s all-core load (on AC):** the big cluster held at its 85 °C passive trip by stepping down from 2.05 GHz to 1.73–1.92 GHz, peaking at 88.3 °C. The little cluster stayed at 2.0 GHz, about 76 °C. 15 s after the load, the little cluster was at 500 MHz. The policy file is installed on the owner's system for the next boot. **A/B on battery (2026-12-02, partial: one 5 min A block, 72 s of B):** near-idle desktop at full backlight drew 4.20 W pinned and 4.23 W with `schedutil` (sd about 0.3 W), so there was no measurable difference. The little cluster ran 2.3 °C cooler. **Attended SVS test (2026-12-02, approved):** a local `mtk-svs` build with the zone names ChromeOS 5.15 uses (cpu-big0, cpu-little0, cpu-little0 for CCI) bound, and all five banks completed init02. Big-core OPPs dropped 6–37 mV (mean −19 mV); little cores and CCI were unchanged. In a 90 s all-core load it was stable with no kernel errors, and the big cores held 2.05 GHz for 30 s, then 1.923 GHz at 85 °C. **The GPU bank is not credible:** every VOP equals `vmin` (0x20, 600 mV), and its OPPs dropped by up to 200 mV (850 MHz: 800 → 600 mV). The GPU was capped at 299 MHz for the rest of that boot. **Two-patch DKMS build (`tillyos-mtk-svs-7.3.4+cpu1`, GPU bank removed), after a clean boot:** the GPU OPPs were unchanged (0/16), and big-core OPPs were the same as before (13/16 lower, mean −19.1 mV, max −37.5 mV); calibration VOPs were identical across boots. **10 min all-core stress** (on battery, then charging from about 3.5 min): no kernel, CPU or SVS errors. Little cores averaged 1.99 GHz and big cores 1.78 GHz. The big zones mostly held 84–87 °C, but `step_wise` twice released the cluster while hot, peaking at 90.4 °C and 96.8 °C (above the 95 °C hot trip, below the 100 °C critical trip). The owner accepted this. Installed with DKMS on the owner's system; the initramfs rebuild wrote slot 2 (next boot, one try), with slot 1 as the fallback. Physical confirmation on the next boot is pending. **Suspend fails (owner-reported, 2026-12-02):** firmware log shows deep suspend, EINT wake, then AP reset before Linux resumed. **2026-12-03:** `pm_test` platform, processors and core pass. Stock s2idle is reset by the EC sleep-hang timer. s2idle with the EC timeout set to infinite resumed and stayed up (RTC wake); details in the [follow-up](docs/MAGNETON-HARDWARE-FOLLOWUP.md#third-pass-2026-12-03-s2idle-works-with-the-ec-sleep-timer-disabled). Deep is still broken | Attended `systemctl suspend`, lid close/open and key wake; idle drain; deep resume cause |
| Developer Mode screen | Not recorded | Works with the stock 30 s delay. GBB `0x0`; NV default internal, external boot enabled; GBB inside hardware-WP range | Confirm Ctrl+D and Ctrl+U; `0x19` needs Ti50 CCD/WP removal (owner decision) |
| Kernel update / rollback | Not recorded | Not run | Physical test plan C |

The full ordered procedure is in
[the installer test plan](docs/DEBIAN-INSTALLER.md#physical-test-plan).

On 2026-12-05, the installed Magneton resumed from s2idle after about seven
hours. Wi-Fi reconnected within three seconds. Speaker playback later failed
at the MT8186 audio DSP and needs a controlled before-and-after playback test.
See the [speaker follow-up](docs/MAGNETON-HARDWARE-FOLLOWUP.md).

The [installed-system baseline](docs/MAGNETON-FIRST-BOOT.md) records the
diagnostic candidate's native GNOME login, verified eMMC boot, Panfrost
acceleration and IPv4. It also records the missing CPUFreq policies, the IPv6
routing gap, and the remaining physical tests.
The [hardware follow-up](docs/MAGNETON-HARDWARE-FOLLOWUP.md) records the
deep-suspend failure, audio restrictions, touchpad measurements and stock
Depthcharge options.

## Microphone and webcam on the owner's install (2026-12-03)

Magneton SKU 393221, Debian 13 ARM64, kernel `7.3.4+deb13-arm64`, Mesa
`25.0.7-2+deb13u1`. Development checkout at `47cdeaf` with unrelated local
changes. Installed image SHA256 was unavailable for this check.

- The owner reports Chrome could not see a microphone. PipeWire 1.4.2 and its
  PulseAudio interface both exposed the internal microphone as default, with
  WirePlumber 0.5.8 using the SOF UCM capture PCM 27. A temporary headless
  Chrome profile (158.0.8127.107), with capture permission granted for a local
  test page, enumerated an audio input and opened a live default audio track
  via `getUserMedia({ audio: true })`. Audio levels and the owner's regular
  Chrome profile and affected site remain unverified.
- The owner reports a visible GNOME Camera (Snapshot 48.0.1) preview, with
  audible mic audio and black video on playback. GStreamer 1.26.2 captured
  eight 640×480 frames directly from the Chicony UVC device (`/dev/video1` in
  this boot). The frames remained non-black after a software VP8
  encode/decode round trip (8-bit grayscale range 19–61).
- The owner's follow-up clip contained 126 decodable 1920×1080 VP8 frames
  (software-decoded grayscale range 4–82 after downscaling) and about 7.8 s
  of mono Vorbis audio (peak −56.8 dBFS). The owner also reported slow live
  preview. GStreamer's default VP8 decoder was `v4l2slvp8dec`. During
  playback Snapshot logged NV12 DMA-BUF import failures at 1920×1088,
  Panfrost offset/stride alignment errors and GTK subsurface assertions.
- A one-process test with
  `GST_PLUGIN_FEATURE_RANK=v4l2slvp8dec:NONE GDK_DISABLE=dmabuf,offload snapshot`
  selected software VP8 in an independent GStreamer decode test. Snapshot
  emitted none of the buffer errors during a second recording test, and
  the owner confirmed video recorded and played back in that session. That
  clip decoded to 66 frames and again had quiet audio (peak −53.7 dBFS).
  A short direct capture from the internal microphone over PipeWire's
  PulseAudio interface also had low levels (peak −90.3 dBFS in an
  uncontrolled room sample). An attended spoken sample on that source peaked
  at −44.9 dBFS at unity gain. A second spoken sample peaked at −27.6 dBFS
  with a temporary +20 dB input gain. No audio was saved by the level tests.
  A separate spoken sample at unity with `MTKAIF_DMIC Switch` enabled peaked
  at −39.2 dBFS. The speech level and distance were uncontrolled, and the
  switch was restored after the test. The
  [ChromeOS Magneton SOF profile](https://chromium.googlesource.com/chromiumos/overlays/board-overlays/+/d8b0d1e4980db7de263b47c055035595106f81cd/overlay-corsola/chromeos-base/chromeos-bsp-corsola/files/magneton/audio/ucm-config/sof-mt8186_rt1019_rt5682s.1mic.magneton/HiFi.conf)
  enables that switch and provides CRAS with a mic sensitivity calibration.
  With +20 dB applied to the owner's internal mic, a third Snapshot clip's
  audio peaked at −31.2 dBFS (maximum 100 ms RMS −41.0 dBFS). This was a
  session adjustment. A fresh install and the owner's regular Chrome profile
  still need application-level capture verification.
- After restoring 100% input gain, direct ALSA capture on SOF PCM 27
  (`arecord`, S16_LE, stereo, 48 kHz) showed a silent left channel in speech
  blocks, right-channel peak −35.7 dBFS, and downmixed peak −41.7 dBFS.
  Opening a fresh capture with `MTKAIF_DMIC Switch` enabled carried speech on
  both hardware channels (left peak −37.7, right −38.6, mono −38.2 dBFS in
  the measured speech blocks). The source profile now switches the MT8186
  receiver to DMIC mode along with the codec. The owner’s running system was
  set to the same mixer state at unity input gain. Fresh-install verification
  remains pending.
- The owner still could not hear their voice in Sound Recorder at 100% mic
  gain. A direct capture with the ChromeOS codec PGA setting (4 on each
  channel) peaked at −28.3 dBFS left and −34.1 dBFS right. The spoken samples
  were uncalibrated, so the difference does not establish the PGA's effect.
  The PGA was restored to 0 on both channels.
- ChromeOS's Magneton profile specifies −25 dBFS/Pa intrinsic sensitivity
  for PCM 27. CRAS subtracts that value from its −6 dBFS target to set
  **+19 dB** of baseline software capture gain for this node. This is
  separate from the codec PGA. The stock board's `dsp.ini` defines playback
  processing. See the pinned CRAS
  [gain calculation](https://chromium.googlesource.com/chromiumos/third_party/adhd/+/613a7db3998674ffc8c8e25b360763b8bac6c803/cras/src/server/cras_alsa_io.c)
  and [target constant](https://chromium.googlesource.com/chromiumos/third_party/adhd/+/613a7db3998674ffc8c8e25b360763b8bac6c803/cras/src/server/cras_system_state.h).
- ChromeOS 5.15 (`d122701f36d033afff76d06429a4fefd099a0b77`) and
  upstream Linux v7.3 both select one-wire codec mode. Their
  `mt6358_dmic_enable()` and `mtk_adda_ul_event()` source excerpts were
  byte-identical. The active Debian DT confirms one-wire mode. This
  comparison covers those enable routines. A matched raw PCM 27 capture
  from stock ChromeOS and Debian on the same Magneton, using a fixed
  external acoustic level, remains necessary to quantify any additional
  loss in the platform or SOF path. Stock ChromeOS firmware and topology
  binaries were unavailable for this comparison.
- On the owner's installed system, the corrected UCM profile was installed
  and the mic receiver switch was enabled in the running session. The
  internal input was set to +19 dB (207% in the PulseAudio interface),
  matching ChromeOS's baseline calibration. WirePlumber saved the gain
  against the internal mic route. The previous UCM file was backed up under
  the owner's local data directory. GNOME Camera's user desktop entry now
  applies the verified software VP8 and graphics settings when launched.
  Removing that user desktop entry restores the packaged launcher.
  A new clip with both fixes decoded to 65 non-black VP8 frames and about
  4.2 s of audio (peak −16.4 dBFS, maximum 100 ms RMS −25.4 dBFS).
  The gain and Camera settings apply to the owner's account. Fresh installer
  verification and the regular Chrome profile remain open.

## Read-only baseline commands (native Debian)

Run `tillyos hardware report` from the `tillyos-tools` Debian package, or
`make hardware-report` from the development checkout. It is a passive inventory;
review before sharing. Schema v5 is JSON. It includes the actual SDIO vendor/device IDs and bound driver,
MT7921S/MTK SD host modules, RFKill hard/soft state, wireless link state, kernel,
Mesa/firmware/boot-tool/UCM/NetworkManager/regulatory package versions and coarse
DNS/IPv6 counts. It also records CPUFreq policy count, thermal zones, battery
capacity estimates, selected/available sleep modes, per-boot suspend counters, coreboot-console
facts (per-boot reset cause, boot mode, GBB flags and TF-A suspend wakes),
kernel taint and a boolean for installer logging options.
Null means unavailable/not installed; down interfaces may have
unavailable carrier state. It excludes SSIDs, MAC/IP/DNS addresses, serials,
raw logs, credentials and filesystem identifiers. No root access, network probe,
driver loading, radio unblock or interface activation occurs. Inventory presence
does not establish graphics, Wi-Fi or boot functionality.
Run as a normal user except where permissions require sudo. Some tools are optional; record missing tools rather than interpreting them as hardware failures.

```bash
tr -d '\000' </proc/device-tree/model; echo
uname -a
cat /etc/os-release
lscpu
free -h
lsblk -o NAME,SIZE,TYPE,MODEL,RM,TRAN,MOUNTPOINTS
findmnt /
ls -l /dev/dri
glxinfo -B
vulkaninfo --summary
sudo dmesg | grep -Ei 'panfrost|drm|mt8186'
```

Record date, image SHA256, kernel, Mesa, firmware, result and relevant redacted logs for every test. Do not publish serial numbers, MAC addresses or other personal identifiers.

## TillyOS d-i image: first physical boot, 2026-12-02

Owner report, image source `b5cb20a` (raw SHA256
`52507d86fc723a15793014ea7505218d938b31bd4c1696c8389a25e294fe7c1c`) written to
external USB media with Rufus and booted with Ctrl+U:

- Depthcharge accepted the signed kernel and Linux booted (console shows
  `[6.464053] it6505 3-005c: can not get extcon device!`).
- Afterwards the internal display showed only a blinking cursor for a long time;
  Alt+F4 did nothing; no reboot.

Diagnosis: the `it6505` line is the external USB-C DisplayPort bridge. Its only
source (`dpi@1400a000`) is disabled in the Magneton DTB, and Linux 6.12 and 6.18
both treat the missing `extcon` property as fatal for that bridge only, so it is
not the failure. The Magneton DTB sets `stdout-path = "serial0:115200n8"` and the
signed command line had no `console=`, so Linux made the internal UART the system
console and Debian Installer ran there. Fix: signed command line now starts with
`console=tty0` (validator and target inspection require it).

## TillyOS d-i image: second physical boot, 2026-12-02

Owner report, image source `1d3aad7` (raw SHA256
`38b0889cfd3c7b177afd3703c163100887fc21027b7c2debe938427cdd6b4b72`), same media
route:

- **Pass:** the `console=tty0` fix works. Debian Installer appears on the
  internal display; the built-in keyboard selects language and country.
- **Fail:** right after the country question a progress box with a red bar
  appears briefly, then the screen stays on the blue d-i background. The owner
  cannot switch to a console. It does not reboot.

The owner's diagnostic logs (`installer_output/boot-1/`, private and ignored)
locate the stall in netcfg bringing up wlan0: MT7921S reports message
`000046ed` timeout at 29.4 seconds. netcfg holds rtnl_lock in mt7921_start;
mt76-sdio-txrx is blocked in mmc_wait_for_req_done and the reset worker is stuck.
An earlier source investigation found upstream startup firmware-freeze fix
`fbce6136da0a` absent from Debian 6.12.117. The owner reports Wi-Fi works on
their existing 6.18 installation. These observations motivate the pinned
7.3.4 backports candidate; they do not prove that candidate fixes the device.

Next physical evidence: repeat plan A with the new diagnostic candidate, record
display/keyboard and Wi-Fi behaviour through network setup, and copy the newest
TILLYOSLOG boot-N folder. No physical installation is needed for this test.
The last original log snapshot was uptime 73 seconds; why logging stopped is
unresolved. Audio remains disabled and the internal installation is preserved.

## TillyOS d-i image: third physical boot (7.3.4), 2026-12-02

Owner report, diagnostic image from clean source `31cfdd3` (raw SHA256
`9e8737af57cbaff218172031e456aa72de005f334795f7752886f2286086d08c`), same
media route. Logs: `TILLYOSLOG` `boot-1`, uptime 1050 s; private copy in the
ignored `installer_output/diagnostic-31cfdd3/`.

- **Pass:** the 7.3.4 kernel boots d-i on the internal display and reaches
  network detection. eMMC (`mmc0`, 117 GiB) and USB probe normally. The
  earlier netcfg stall did not occur, but wlan0 never appeared, so whether
  7.3.4 fixes that stall is still untested.
- **Fail:** d-i reports no network card and offers its driver list. Choosing
  `mt7921s` loads the driver (syslog 12:50:00) but finds no device.
- The top-row keys gave the owner no way to press Alt+F2, so no console
  commands were run; the diagnostic log was the only evidence.

Root cause (kernel log):
`platform wifi-pwrseq: deferred probe pending: pwrseq_simple: reset control not ready`
and `platform 11240000.mmc: deferred probe pending: platform: supplier wifi-pwrseq not ready`.
The Magneton `wifi-pwrseq` node has `reset-gpios` and no `resets`. With 7.3.4,
`pwrseq_simple` gets that GPIO through the reset framework, which needs the
`reset-gpio` driver (`auxiliary:reset.gpio`). Debian builds it as a module
(`CONFIG_RESET_GPIO=m`), but no installer udeb ships it (trixie-backports
7.3.4 or unstable 7.3.6 `Contents-udeb-arm64`, checked 2026-12-02). The
power sequence therefore never completes, the SDIO host never probes and the
card is never seen. The 6.12 log above, where wlan0 appeared, did not have this
dependency. The installed system receives the full `linux-modules` package,
which contains the driver; this has not been tested on hardware.

Fix: the installer copies `reset-gpio.ko.xz` unchanged from the pinned
`linux-modules-7.3.4+deb13-arm64` package, and validation requires it (see
[Debian Installer integration](docs/DEBIAN-INSTALLER.md)). Next physical
evidence: boot the new diagnostic candidate, check that a network card is
detected, and record scan/WPA/mirror results plus the newest `boot-N` folder.
Look for `mmc1` card enumeration and `mt7921s` firmware messages in `dmesg.txt`.

## TillyOS d-i image: fourth physical boot and eMMC install, 2026-12-02

Diagnostic candidate with `reset-gpio` (uncommitted change on `31cfdd3`, raw
SHA256 `31908407861a0cb6bfbbddd812a4806964de358ffe2e218d095b5dfff3c4ae8b`).
Logs: `TILLYOSLOG` `boot-1`, up to uptime 183 s (logging stops when partitioning
protects the medium, as designed); private copy in the ignored
`installer_output/diagnostic-resetgpio/`. The owner designated this a test
laptop and installed to the internal eMMC with the guided `tillyos` scheme.

- **Pass (log):** `mtk-msdc 11240000.mmc: allocated mmc-pwrseq`, then
  `mmc1: new UHS-I speed SDR104 SDIO card`; mt7921s loads
  `WIFI_MT7961_patch_mcu_1_2_hdr.bin` and WM firmware (build 20260224);
  wlan0 authenticates and associates about 54 s after boot; DHCPv4 lease;
  choose-mirror selects trixie; installer components download.
- **Pass (owner-reported):** installation completed and the installed system
  booted from eMMC. Not yet recorded: `depthchargectl list`, login, network
  on the installed system, kernel update.
- No router advertisement arrived within netcfg's 500 ms rdisc6 window, so
  netcfg used IPv4 only; this depends on the local network and is not an
  IPv6 result.
- Two `msdc_track_cmd_data: cmd=52 ... host->error=0x2` lines appear during
  SDIO enumeration, before the card is detected; enumeration then succeeds.
  They are not counted as a failure.
- **Gap:** the installer has no CPU thermal or frequency-scaling driver.
  `mtk-svs` defers on `failed to get lvts device`; `lvts_thermal`
  (`mediatek,mt8186-lvts`) and `mediatek-cpufreq` exist only in Debian's full
  `linux-modules` package, not in any installer udeb. During installation the
  CPU therefore runs without kernel thermal zones or DVFS. The installed system
  receives the full package. There, LVTS zones work, but `mediatek-cpufreq` is
  never autoloaded. A one-time load on 2026-12-02 brought up both policies, CCI
  devfreq and CPU cooling (see the battery row). The installer now installs a
  `modules-load.d` policy for it.

## Built-in top row and text consoles, 2026-12-02

On the existing Debian 13 ARM64 installation (kernel `7.3.4+deb13-arm64`),
the built-in `cros_ec` keyboard reported media keycodes at the ten top-row
scancodes. After applying a local udev rule, a kernel keymap readback reported
F1–F10 in order. The installer now carries a Magneton-scoped rule for the same
mapping and copies it into the installed system. Physical verification still
needs Alt+F2 and Alt+F1 on rebuilt installer media, then Ctrl+Alt+F3 from GNOME
on a fresh external-disk install. See the
[physical test plan](docs/DEBIAN-INSTALLER.md#physical-test-plan).

## Previous image: user-reported installation, 2026-12-01

The owner booted the existing candidate from an external USB M.2 SSD, installed
Debian onto internal eMMC and booted native internal Debian on the physical Lenovo
Magneton. Installation warned that old partitions were in use; it took repeated
attempts and a reboot. The installer lacked executable permission. Exact warning
text and command history are unavailable, so the physical warning's precise cause
is not proven. Do not treat retries or a reboot as an accepted installation method.

That Velvet-based image and its custom installer have been removed from this
repository in favour of the Debian Installer (they remain in Git history). This
report does not verify GPU acceleration, audio, suspend, video decoding, networking, recovery,
firmware persistence or kernel update/rollback. No agent performed physical writes.
