# Magneton hardware status

Target: Lenovo IdeaPad Slim 3 Chromebook 14M868 (Magneton, Corsola, MediaTek
MT8186, ARM64): Mali-G52 graphics, 8 GB RAM (7.7 GiB visible), 128 GB eMMC.

References: Linux `arch/arm64/boot/dts/mediatek/mt8186-corsola-magneton-sku39321{6,7,8}.dts`; Debian [depthcharge-tools](https://packages.debian.org/trixie/depthcharge-tools) board database.

This page is a one-line summary of where each component stands. Open work,
test results and investigation notes live in the linked GitHub issues: see
[Recording results](#recording-results). The detailed session records up to
0.5.0 are kept at commit `0e29cf15`:
[hardware log](https://github.com/macg4dave/TillyOS/blob/0e29cf15362bee536fdcbe3d5310f75f66d33014/HARDWARE.md),
[installed-system baseline](https://github.com/macg4dave/TillyOS/blob/0e29cf15362bee536fdcbe3d5310f75f66d33014/docs/MAGNETON-FIRST-BOOT.md)
and [hardware follow-up](https://github.com/macg4dave/TillyOS/blob/0e29cf15362bee536fdcbe3d5310f75f66d33014/docs/MAGNETON-HARDWARE-FOLLOWUP.md)
(suspend, audio, touchpad and Developer Mode investigations).

| Component | Current state (owner's Magneton, kernel 7.3.4) | Open issues |
|---|---|---|
| External boot | Diagnostic image booted with Ctrl+U and reached the Debian mirror over Wi-Fi (2026-12-02) | [#9](https://github.com/macg4dave/TillyOS/issues/9) |
| Internal eMMC boot | Offline installation, internal boot and login passed on Magneton with 1.1.0. | [#117](https://github.com/macg4dave/TillyOS/issues/117) |
| Installer display and keyboard | Diagnostic image completed an interactive install on the internal display; graphical frontend only tested in QEMU | [#9](https://github.com/macg4dave/TillyOS/issues/9), [#19](https://github.com/macg4dave/TillyOS/issues/19) |
| Installation-medium protection | Passed in emulation (run 46978570363); not run on hardware | [#10](https://github.com/macg4dave/TillyOS/issues/10) |
| Graphics | Panfrost accelerates OpenGL / GLES 3.1. Desktop sessions enable experimental PanVK on the Mali-G52 by default. GNOME Videos uses hardware H.264 decoding. Chrome, Chromium and Firefox ESR used software. | [#75](https://github.com/macg4dave/TillyOS/issues/75), [#106](https://github.com/macg4dave/TillyOS/issues/106), [#107](https://github.com/macg4dave/TillyOS/issues/107) |
| Wi-Fi | Works over IPv4; IPv6 disabled on the owner's network profile; installer speed fix unmeasured | [#8](https://github.com/macg4dave/TillyOS/issues/8) |
| Bluetooth | Audio pairing and Wi-Fi coexistence verified. Connection recovered after s2idle, manual reconnect passed after reboot, and the owner confirmed Bluetooth input pairing and use. | [#18](https://github.com/macg4dave/TillyOS/issues/18) |
| Keyboard and touchpad | Work; top-row mapping verified; touchpad data clean; device trial of speed 0 with tap-and-drag off felt too slow, so defaults were retained | [#19](https://github.com/macg4dave/TillyOS/issues/19), [#28](https://github.com/macg4dave/TillyOS/issues/28) |
| USB-C | The owner verified an external display, display hot-plug, charging through a hub, and downstream USB data on Magneton. | [#21](https://github.com/macg4dave/TillyOS/issues/21) |
| Audio | The owner verified speaker playback and GNOME Camera audio and video on Magneton. The +19 dB microphone default and level retention passed. Wired playback, automatic jack switching and headset capture passed with the profile shipped in `tillyos-basesystem` 2026.12.7.3. The mixer read UBSAN warning persists. | [#13](https://github.com/macg4dave/TillyOS/issues/13), [#14](https://github.com/macg4dave/TillyOS/issues/14), [#15](https://github.com/macg4dave/TillyOS/issues/15), [#32](https://github.com/macg4dave/TillyOS/issues/32) |
| Webcam | V4L2 capture and GNOME Camera recording work (with a per-app graphics workaround) | [#14](https://github.com/macg4dave/TillyOS/issues/14) |
| CPU frequency and SVS | `mediatek-cpufreq` loaded at boot; CPU-only SVS DKMS build stable under load; [paired battery samples](https://github.com/macg4dave/TillyOS/issues/30#issuecomment-7470005406) vary too much for an endurance estimate | [#8](https://github.com/macg4dave/TillyOS/issues/8), [#30](https://github.com/macg4dave/TillyOS/issues/30), [#31](https://github.com/macg4dave/TillyOS/issues/31) |
| Temperature sensors and thermal limits | With the upstream device tree, sustained heavy CPU load reached the 100 °C shutdown on Magneton. Built as `tillyos-kernel-magneton` builds it, the fix kept 300 s of all-core load at or below 87 °C and A76-only load at or below 81 °C. | [#101](https://github.com/macg4dave/TillyOS/issues/101) |
| Power modes | [Automatic](https://github.com/macg4dave/TillyOS/issues/94#issuecomment-7755547332) and all three fixed modes passed switching and s2idle resume on Magneton. At equal brightness, Balanced and Extreme used 6.8% and 16.3% less energy than Normal in a [45-second CPU test](https://github.com/macg4dave/TillyOS/issues/86#issuecomment-7747301520) | [#86](https://github.com/macg4dave/TillyOS/issues/86) |
| Suspend | s2idle resumes with the EC sleep timer disabled. Lid close/open passed on Magneton with `tillyos-basesystem` 2026.12.8.1, which disables touchpad wake. Deep suspend resets the machine. [Known issue — hibernation can fail to restore the session](https://github.com/macg4dave/TillyOS/issues/97). | [#12](https://github.com/macg4dave/TillyOS/issues/12), [#84](https://github.com/macg4dave/TillyOS/issues/84), [#30](https://github.com/macg4dave/TillyOS/issues/30) |
| Developer Mode screen | Stock 30 s delay; shorter delay needs Ti50 write-protect removal (owner decision) | [#27](https://github.com/macg4dave/TillyOS/issues/27) |
| Kernel update and rollback | Kernel update and reboot passed on Magneton with 1.1.0. Failed-slot fallback and recovery remain unverified. | [#117](https://github.com/macg4dave/TillyOS/issues/117), [#11](https://github.com/macg4dave/TillyOS/issues/11) |
| Boot warnings | Firmware and driver warnings at boot with no known effect; not tracked | [#33](https://github.com/macg4dave/TillyOS/issues/33) (closed) |

## Recording results

- **A test belongs to an issue.** Post the result as a comment on that issue:
  date, image SHA-256, kernel, the commands run, pass/fail, and redacted log
  excerpts. Testers can also use the
  [hardware test report form](https://github.com/macg4dave/TillyOS/issues/new?template=hardware-report.yml).
- **A new problem** gets a new issue
  ([bug report](https://github.com/macg4dave/TillyOS/issues/new?template=bug-report.yml)).
- **This page** changes only when a component's state changes: update its line
  and its issue links in the same commit.

Do not publish serial numbers, MAC addresses, network names or other personal
identifiers.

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
