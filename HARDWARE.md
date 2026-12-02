# Magneton hardware and test matrix

Target: Lenovo IdeaPad Slim 3 Chromebook 14M868 (Magneton, Corsola, MediaTek MT8186, ARM64). Expected Mali-G52 graphics; 8 GB RAM and 128 GB eMMC are reported configuration details, not verified by this repository.

References: Linux `arch/arm64/boot/dts/mediatek/mt8186-corsola-magneton-sku39321{6,7,8}.dts`; Debian [depthcharge-tools](https://packages.debian.org/trixie/depthcharge-tools) board database.

The owner reports successful external USB SSD boot, internal eMMC installation
and native internal Debian boot on 2026-12-01. These are user-reported
observations, not independently collected diagnostic results.

| Component | Previous Velvet-based image (owner-reported) | TillyOS d-i image | Test |
|---|---|---|---|
| Board and memory | Not recorded | Not run | Device tree model, lscpu, free -h |
| External boot | Booted from USB M.2 SSD | **Partial (2026-12-02):** 6.12 boots d-i on internal display; 7.3.4 candidate not physically tested | Ctrl+U reaches d-i language screen |
| Internal eMMC boot | Installed and booted after retries and a reboot | Not run | Only after spare-disk install passes |
| Display, keyboard in installer | n/a | **Partial (2026-12-02, image `38b0889c…`):** d-i on internal display, keyboard selects language/country; then stalls on blue screen after country (under diagnosis). Earlier image `52507d86…`: cursor only (serial console, fixed) | Physical test plan A1–A3 |
| Installation-medium protection | n/a | Emulated pass: native ARM64 run 46795263201, standard medium byte-for-byte unchanged; physical not run | Physical test plan A5 |
| Panfrost GPU | Not recorded | Not run | DRM nodes, kernel log, glxinfo -B; confirm non-software renderer |
| Wayland / Vulkan | Not recorded | Not run | Session type; vulkaninfo --summary |
| Video decoding | Not recorded | Not run | V4L2 capabilities and playback |
| Wi-Fi, Bluetooth | Not recorded | **6.12 boot-1 log:** MT7921S firmware loads and wlan0 appears, then startup times out and netcfg stalls. 7.3.4 Wi-Fi and Bluetooth not physically tested | Record actual SDIO IDs/RFKill; scan, connect and reconnect; IPv4 and IPv6 |
| Keyboard, touchpad, USB-C | Not recorded | Not run | Manual functional tests |
| Audio | Disabled by policy | Disabled by policy (`snd` blocked) | Investigate speaker noise before enabling |
| Webcam | Not recorded | Not run | Capture test |
| Battery, suspend and thermals | Not recorded | Not run | Power, wake, temperature and charge checks |
| Kernel update / rollback | Not recorded | Not run | Physical test plan C |

The full ordered procedure is in
[the installer test plan](docs/DEBIAN-INSTALLER.md#physical-test-plan).

## Read-only baseline commands (native Debian)

Run `tillyos hardware report` from the `tillyos-tools` Debian package, or
`make hardware-report` from the development checkout. It is a passive inventory;
review before sharing. Schema v3 is JSON and replaces the shell report's v2
key/value format. It includes the actual SDIO vendor/device IDs and bound driver,
MT7921S/MTK SD host modules, RFKill hard/soft state, wireless link state, kernel,
Mesa/firmware/boot-tool/UCM/NetworkManager/regulatory package versions and coarse
DNS/IPv6 counts. Null means unavailable/not installed; down interfaces may have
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
The handover's source investigation found upstream startup firmware-freeze fix
`fbce6136da0a` absent from Debian 6.12.117. The owner reports Wi-Fi works on
their existing 6.18 installation. These observations motivate the pinned
7.3.4 backports candidate; they do not prove that candidate fixes the device.

Next physical evidence: repeat plan A with the new diagnostic candidate, record
display/keyboard and Wi-Fi behaviour through network setup, and copy the newest
TILLYOSLOG boot-N folder. No physical installation is needed for this test.
The last original log snapshot was uptime 73 seconds; why logging stopped is
unresolved. Audio remains disabled and the internal installation is preserved.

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
