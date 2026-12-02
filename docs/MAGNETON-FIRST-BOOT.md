# Magneton installed-system baseline, 2026-12-02

Debian 13.8 ARM64, native GNOME Wayland on the internal eMMC. Device tree
model `Google Magneton board`, first compatible `google,steelix-sku393221`,
fallback `google,steelix-sku393218`, SoC `mediatek,mt8186`. Original Google
Steelix firmware `15194.384.0` is in developer mode. The DT identifies the board
and SKU, and firmware VPD reports `IP Slim 3 Chrome 14M868`. The 82XJ machine
type is owner-supplied. Running Debian kernel
`7.3.4+deb13-arm64` (package `7.3.4-1~bpo13+1`), Mesa
`25.0.7-2+deb13u1`, MediaTek firmware `20260916-1~bpo13+1`,
depthcharge-tools `0.6.2-2`. Checkout
`675def8f8e52f4839321483e8ce20a278d51b9cc` before changes. The owner installed
from the diagnostic candidate associated with raw SHA256
`31908407861a0cb6bfbbddd812a4806964de358ffe2e218d095b5dfff3c4ae8b`
in [HARDWARE.md](../HARDWARE.md). The source medium was unavailable for
rehashing in this session.

The installed system boots Debian and supports an accelerated desktop, package
management, password login and IPv4. CPU frequency scaling and physical update
and fallback are the priority gaps. No critical failure was observed in the
running session. This baseline covers the original installed candidate. The
repository changes below need their own build and validation.

## Hardware compatibility

| Component | Status | Evidence and remaining test |
| --- | --- | --- |
| CPU and RAM | Working with limitations | Eight online cores, six Cortex-A55 and two Cortex-A76; 7.7 GiB visible. PSCI idle reports WFI, retention and off states on both clusters. CPUFreq exposes zero policies. |
| Internal eMMC and ext4 | Working with limitations | 116.5 GiB MMC128 on MediaTek MSDC, 95 GiB free on ext4 root, UUID agrees with fstab. Zero ext4 error/warning counters and eMMC lifetime and pre-EOL fields `0x01 0x01` and `0x01`. In-service indicators only. No swap or ZRAM. |
| Depthcharge | Working with limitations | Both GPT headers and ChromeOS kernel entries present. `sfdisk --verify` clean. Slot 1 P=1/T=1/S=1, signed keyblock and body verified with the developer public key; bless service succeeded. Slot 2 P=0/T=0/S=0 has no verifiable image. Initramfs and kernel postinst hooks installed and enabled. |
| GPU and compositing | Working with limitations | Panfrost DRM render node, two shader cores. GNOME Shell, XWayland and Chrome processes hold Panfrost DRM handles. GLX direct hardware rendering, OpenGL 3.1 and ES 3.1 on Mali-G52 r1. EGL 1.5 initializes on Wayland, X11 and GBM, and the native Wayland gears client runs. Vulkan loader only exposes llvmpipe; PanVK rejects v7 with this Mesa. Frame timing and browser video offload await measurement. |
| Internal display | Working with limitations | MediaTek DRM/ANX7625/panel-eDP pipeline drives connected eDP at 1920×1080, 60 Hz. Backlight reads 577/1023. Hotkeys and full brightness range await testing. |
| USB host/gadget | Working with limitations | Two MediaTek xHCI hosts, USB 2/3 hubs and working USB enumeration of the integrated camera. MTU3 driver present. Physical transfer speed and each external port await testing. |
| USB-C | Requires physical testing | ChromeOS EC Type-C port reports sink role and device data role at inspection. IT6505 binds with an endpoint warning and no external DRM connector is registered. Check hot-plug, DisplayPort link, charging/PD and USB data with known-good equipment. |
| Wi-Fi | Working with limitations | SDIO 037a:7901 bound to `mt7921s`. MT7961 patch and WM firmware load, GB/DFS-ETSI, unblocked RFKill, power save on. 5 GHz HE 80 MHz, two streams, ~1201 Mbit/s negotiated link rate, not throughput. IPv4 functional; IPv6 lacks routing. Reconnect/roaming and Bluetooth coexistence await testing. |
| Bluetooth | Detected but not functionally tested | SDIO 037a:7961 bound to `btmtksdio`, hci0 powered, RFKill unblocked. Pair, reconnect and test alongside Wi-Fi. |
| Audio and microphone | Intentionally disabled | MT8186 audio controller and SOF kernel config present; ALSA has no cards. Sound blacklisted on command line and in modprobe config. PipeWire/WirePlumber active with Dummy Output; ALSA UCM 1.2.14-1 installed, Debian SOF firmware package absent. No playback, microphone, jack or codec function claimed. |
| Webcam | Detected but not functionally tested | Chicony 04f2:b7a4 UVC; `uvcvideo` enumerates MJPEG and YUYV and PipeWire sees a camera source. Capture and image quality await an owner-attended test. |
| Video/JPEG acceleration | Detected but not functionally tested | V4L2 advertises stateless H.264/VP8/VP9 decode via `mtk_vcodec_dec`, H.264 encode via `mtk_vcodec_enc`, JPEG encode via `mtk_jpeg`; SCP, SMI and IOMMU present. Codec execution and use by playback apps remain unverified. |
| Keyboard, buttons, lid and touchpad | Detected but not functionally tested | `cros_ec_keyb` and EC input devices, Synaptics TM3553-003 via I²C HID/RMI. Exercise layout, Chromebook top row, gestures, lid and power button. Installer keyboard worked in earlier test. |
| Embedded controller and TPM | Detected but not functionally tested | `cros_ec_spi`, EC keyboard, charger, hwmon and Type-C children. `tpm_tis_spi` reports Ti50 firmware. No TPM key operations or EC firmware changes. |
| Battery, charge and thermals | Working with limitations | SBS battery and EC charger sensors report. One unplugged sample at 70%, 101 cycles, 46.8/49.17 Wh (~95% reported health), 11.832 V × 0.349 A (~4.1 W instantaneous); this was not a controlled idle measure. Both charger inputs offline in the sample. Ten zones, ~30–48 °C. No sustained load, charging or throttle test. |
| Suspend and wake | Requires physical testing | `freeze mem disk`, selected `deep` with `s2idle` available, 15 wakeup devices. No suspend or resume performed. No swap-backed hibernation provision. |

## Prioritised findings

| Priority and classification | Observation and expectation | Cause, ownership and follow-up |
| --- | --- | --- |
| High · Chromebook-specific hardware integration | Zero CPUFreq policies. `CONFIG_ARM_MEDIATEK_CPUFREQ=m`; the module resolves in a dry-run and is absent from the running module list and initramfs. CCI pending with unable-to-start-governor despite `governor_passive` being loaded. SVS pending on OPP bank 3. Expected: CPU policies for both clusters and healthy dependent probes. | Missing module activation is the leading hypothesis. A synthetic modalias constructed from DT root compatibles resolves to `mediatek_cpufreq`. No live platform device publishes that alias, and the driver initialiser itself creates `mtk-cpufreq`. **Confirmed 2026-12-02 by an approved one-time load:** both clusters gain `schedutil` policies, CCI probes in `passive` mode and CPU cooling devices bind. SVS then fails separately. `mtk-svs` builds `"%s-thermal"` from `cpu-big`, but MT8186 names its zones `cpu-big0-thermal` and `cpu-big1-thermal`. This is a kernel/DT mismatch. ChromeOS 5.15 (`chromeos-5.15` `mtk-svs.c`) uses `cpu_big0`, `cpu_zone0` (little CPU 0) for both the little and CCI banks, and `mfg` for the GPU. A local build with the matching mainline names worked for the CPU banks. Its GPU bank output pinned every point at `vmin` (see HARDWARE.md), so a fix must also resolve or exclude the GPU bank before SVS is enabled. The installer now ships a DKMS tree (`tillyos-mtk-svs-7.3.4+cpu1`) with the zone fix and the GPU bank removed. **Done 2026-12-02:** after a clean boot the two-patch build left all 16 GPU OPPs unchanged and lowered 13 of 16 big-core OPPs (mean −19.1 mV). It passed 10 min of all-core stress, and the owner accepted the thermal overshoot. It is installed with DKMS on the owner's system. Remaining: report the zone mapping upstream. Remaining: a controlled idle and load power comparison, then persistent loading (modules-load.d in the target and installer) with tests. Installer LVTS and CPUFreq coverage is a separate gap recorded in HARDWARE.md. |
| High · Requires further investigation | Passwordless unrestricted sudo drop-in exists for the current user; `visudo -c` passed. Debian root account has a password configured. Expected: locally chosen account policy, no passwordless grant injected by TillyOS. | The overlay has no sudo grant; the test-only preseed locks root, while interactive Debian can offer an optional root password. Drop-in provenance unverified. Confirm with owner and repeat a clean interactive installation with stock prompts. No live authentication changes. |
| High · Chromebook-specific hardware integration | There is one verified, blessed slot and one empty slot. Upgrade and firmware rollback are release gates. | This is consistent with a first install. Prior ARM64 emulation verified writing the second slot as a one-shot try while preserving slot 1; this unit has not exercised either update or fallback. TillyOS owns end-to-end evidence. Use external recovery media and test with explicit permission. |
| Medium · TillyOS installer defect | The signed installed kernel contains `tillyos.log`, `loglevel=7` and `ignore_loglevel`. The installed system should boot with ordinary logging. | Confirmed inheritance through depthcharge-tools' fallback to `/proc/cmdline`. Debian's installer udeb invokes `depthchargectl build` with no explicit command line. Repository hook now supplies `/etc/kernel/cmdline` for first boot and future updates; target inspection checks the policy and rejects installer diagnostics. Rebuild and test before deployment. |
| Medium · Local network or environment issue | NM IPv6 method auto, never-default off, IPv6 enabled, autoconf on; link-local reachability configuration only, no global address or IPv6 default route. Public IPv6 returns network unreachable. | High confidence on the routing gap, lower confidence on cause. Installer earlier observed no RA within 500 ms. NM can manage RA in userspace, so kernel `accept_ra=0` alone is insufficient evidence. Compare router RA/prefix/DHCPv6 and run dual-stack tests on a known-good network. No OS IPv6 change. |
| Medium · Kernel or device tree issue | IT6505 endpoint warning with no DP connector. Internal eDP works. | The previous DT audit found its input DPI node disabled. Medium confidence this limits external DP. TillyOS owns an actual USB-C DP hot-plug test and upstream DT review if absent. |
| Low · Hardware limitation | PanVK v7 unavailable under supported Mesa defaults; Vulkan falls back to llvmpipe. | Mesa's driver emits an explicit compatibility guard. Keep Debian defaults and assess newer supported Mesa only against a measured workload. |
| Low · Requires further investigation | Firmware reports missing EL2 virtual timer interrupt; invalid RTC alarm, discarded EC/journal records, PMIC missing OF node warnings, dummy supply warnings for USB/HID/SPI, and SBS block-read/PEC fallback. | Boot, normal clock sync, battery reporting and USB/HID enumeration succeeded. Ongoing impact and exact errata unconfirmed. Recheck across controlled cold boots, suspend and peripheral tests before any kernel/DT change. No patch was removed on this evidence. |
| Low · External application issue | Wireless Extensions deprecation warning from a userspace thread. | Wi-Fi associates and transfers data. Identify the originating application if it recurs; no TillyOS configuration change justified. |

## Debian integration and network evidence

- `journalctl -k -b` scanned from start of boot, 728 entries at capture.
  Warning-level and subsystem messages checked against driver binding, firmware,
  interrupt/IOMMU setup and deferred-probe state. Kernel taint 0, no firmware
  load failure or kernel oops/stall observed. Two SDIO CMD52 errors precede
  successful enumeration. MediaTek IOMMU uses translated domains with strict
  invalidation and display/codec clients assigned. The two unresolved deferred
  probes are CCI and SVS. GICv3 reports 480 shared peripheral interrupts and
  redistributors for all eight cores. KVM disabled GICv2 emulation because
  there is no GICV resource. No custom kernel patch is indicated by these data.
- NetworkManager manages Wi-Fi, ifupdown declares loopback, networkd and
  systemd-resolved are inactive. IPv4 default route and DNS A/AAAA resolution
  work. Gateway received 5/5 pings (3.8 ms mean), a short GitHub ICMP sample
  received 3/4. HTTPS certificate verification succeeded for Debian, GitHub
  and VS Code Marketplace. Debian, GitHub and a public Marketplace extension
  query returned HTTP 200. The Marketplace root returned HTTP 404.
  Interface MTU 1500; five-hop IPv4 tracepath still reported 1500 when it hit
  the hop limit. Full end-to-end PMTU and extension installation unverified.
- GDM active, GNOME Wayland and XWayland running. PAM logged login-keyring
  unlock; the GNOME keyring daemon owns `org.freedesktop.secrets`. No keyring
  contents read. Polkit active, user D-Bus operational, home owned by the
  session user with mode 0700. No active GDM autologin setting found. Locale
  en_GB.UTF-8, keyboard gb, Europe/London, time synchronised.
- System and user failed-unit lists empty and systemd reports running.
  `dpkg --audit` printed no findings; `apt-get -s check` succeeded. Cached APT
  sources include trixie, updates, security and backports plus desktop-app
  repositories. Both apt timers enabled. No cached upgrade candidates at
  inspection; no package-list refresh was performed. The installed kernel
  metapackage selects backports via the TillyOS pin. No nftables tables were
  listed and neither firewalld nor UFW was active.
- Commands included `vbutil_kernel --verify`, `cgpt show`, `depthchargectl list`,
  `sfdisk --verify`, `lsinitramfs`, `modprobe -n -v`, `journalctl -k -b`,
  sysfs/proc inventory, `glxinfo -B`, `eglinfo -B`, `es2_info`,
  `vulkaninfo --summary`, V4L2 format queries, `iw`, `nmcli`,
  `openssl s_client`, bounded ping/tracepath and HTTPS. Diagnostic binaries
  were extracted as the normal user from Debian packages into the ignored
  build directory. No changes deployed to the running installation.
- Checked open TillyOS and upstream depthcharge-tools issues and searched
  Debian's bug tracker and Linux sources for the observed failures. There was
  no matching open issue found in those searches.

## Next physical tests

1. Confirm provenance of the passwordless sudo drop-in and record the chosen
   interactive Debian root policy. Any account or sudo change requires approval.
2. With permission to load the frequency driver, compare start state, each
   policy/governor, CCI/SVS probes and power under equivalent conditions. Test
   sustained idle power and USB-PD/dedicated charging separately.
3. Use a known IPv6-capable network to check RA, SLAAC, routes, DNS, DHCPv6 if
   available, IPv6 HTTPS and PMTU. Reconnect and pair Bluetooth while measuring Wi-Fi.
4. Check external USB and DP alt-mode, brightness and top-row keys, touchpad
   gestures, lid and power switches, webcam capture and known codec samples.
   Keep the speaker block in place. Audio and microphone validation depend on
   a separately approved speaker-safe plan.
5. Build fresh standard and diagnostic candidates, verify their hashes and
   installed command lines, and exercise update and recoverability on
   disposable media. Physical slot writes, kernel updates and any
   reboot/suspend need exact authorisation and an identified recovery path.

References: [Debian depthchargectl man page](https://manpages.debian.org/trixie/depthcharge-tools/depthchargectl.1.en.html),
[MediaTek CPUFreq driver](https://github.com/torvalds/linux/blob/master/drivers/cpufreq/mediatek-cpufreq.c),
[MediaTek MT8186 DT](https://github.com/torvalds/linux/blob/master/arch/arm64/boot/dts/mediatek/mt8186.dtsi).
