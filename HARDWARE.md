# Magneton hardware and test matrix

Target: Lenovo IdeaPad Slim 3 Chromebook 14M868 (Magneton, Corsola, MediaTek MT8186, ARM64). Expected Mali-G52 graphics; 8 GB RAM and 128 GB eMMC are reported configuration details, not verified by this repository.

References: Linux `arch/arm64/boot/dts/mediatek/mt8186-corsola-magneton-sku39321{6,7,8}.dts`; Debian [depthcharge-tools](https://packages.debian.org/trixie/depthcharge-tools) board database.

The owner reports successful external USB SSD boot, internal eMMC installation
and native internal Debian boot on 2026-12-01. These are user-reported
observations, not independently collected diagnostic results.

| Component | Previous Velvet-based image (owner-reported) | TillyOS d-i image | Test |
|---|---|---|---|
| Board and memory | Not recorded | Not run | Device tree model, lscpu, free -h |
| External boot | Booted from USB M.2 SSD | Not run | Ctrl+U reaches d-i language screen |
| Internal eMMC boot | Installed and booted after retries and a reboot | Not run | Only after spare-disk install passes |
| Display, keyboard in installer | n/a | Not run | Physical test plan A1–A3 |
| Installation-medium protection | n/a | Emulated pass pending (see HANDOFF.md) | Physical test plan A5 |
| Panfrost GPU | Not recorded | Not run | DRM nodes, kernel log, glxinfo -B; confirm non-software renderer |
| Wayland / Vulkan | Not recorded | Not run | Session type; vulkaninfo --summary |
| Video decoding | Not recorded | Not run | V4L2 capabilities and playback |
| Wi-Fi, Bluetooth | Not recorded | Not run | Connect and reconnect; IPv4 and IPv6 |
| Keyboard, touchpad, USB-C | Not recorded | Not run | Manual functional tests |
| Audio | Disabled by policy | Disabled by policy (`snd` blocked) | Investigate speaker noise before enabling |
| Webcam | Not recorded | Not run | Capture test |
| Battery, suspend and thermals | Not recorded | Not run | Power, wake, temperature and charge checks |
| Kernel update / rollback | Not recorded | Not run | Physical test plan C |

The full ordered procedure is in
[the installer test plan](docs/DEBIAN-INSTALLER.md#physical-test-plan).

## Read-only baseline commands (native Debian)

Run `make hardware-report` from the development checkout for a passive, minimal inventory. Review before sharing; it does not perform graphics or boot tests.
Report schema v2 includes installed Mesa, MediaTek firmware, depthcharge-tools and UCM
package versions plus session type. It still excludes serials, MAC addresses,
raw kernel logs and filesystem identifiers. Package presence is not driver or
firmware functionality.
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
