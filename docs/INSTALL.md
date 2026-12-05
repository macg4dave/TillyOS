# Install TillyOS

[Home](../readme.md) · [Downloads](DOWNLOAD.md) · [Compatibility](DEVICES.md) · [FAQ](FAQ.md) · [Hardware status](../HARDWARE.md) · [Get help](../.github/SUPPORT.md)

This guide is for Magneton Chromebooks. Read the release notes for the exact image you intend to install.

## This is a beta release

> [!WARNING]
> **TillyOS 0.5.0 is a beta, live-testing release.** This is the first beta milestone. It is for people who want to help test TillyOS on real hardware and report what they find.

Before you install the beta:

- **Back up anything you need.** Installing TillyOS on the internal drive erases ChromeOS and everything stored on the Chromebook.
- **Make a ChromeOS recovery USB drive** so you can return to ChromeOS ([Google's instructions](https://support.google.com/chromebook/answer/1080595)).
- **Expect bugs.** Earlier test images installed and booted on the Magneton, but this release has not yet had a full installation on a Magneton. Read the [known issues](../CHANGELOG.md#known-issues-in-050) first.
- **Tell us how it went.** Failed and successful installations are both useful. See [Reporting problems](../readme.md#reporting-problems).

Installed systems receive fixes through normal software updates, so you do not need to reinstall for every beta fix.

## 1. Check your Chromebook

TillyOS currently targets Chromebooks with the **Magneton** hardware codename.

| Hardware | Supported target |
| --- | --- |
| Device codename | **Magneton** |
| Platform family | Corsola |
| Processor | MediaTek MT8186 (ARM64) |

### Is my Chromebook compatible?

You can check in ChromeOS without installing anything or enabling Developer Mode!

1. Open Chrome on your Chromebook.
2. Type `chrome://system` into the address bar and press Enter.
3. Press **Ctrl+F** and search for `HWID` (Hardware ID).
4. Look at the beginning of the hardware ID. It must identify MAGNETON. Do not proceed on another device codename.

See the [Chromebook hardware identification guide](https://docs.chrultrabook.com/docs/getting-started/prerequisites.html) for more help.

<!-- SCREENSHOT: ../images/screenshots/hardware-id.png — ChromeOS system information showing the MAGNETON HWID, with unnecessary identifying information hidden. -->

You will need:

- Your Chromebook and its charger.
- A 16 GB or larger USB stick, USB SSD or microSD card. Writing the installer erases it.
- A ChromeOS recovery USB drive, in case you need to restore the original system. Use a different drive from the installer.
- Internet access is optional. The image contains the packages needed for a standard installation. Update the installed system once online.

> [!WARNING]
> Turning on Developer Mode deletes local ChromeOS data. Installing TillyOS on the internal drive replaces ChromeOS and deletes its contents.
[Google's recovery instructions](https://support.google.com/chromebook/answer/1080595)


## 2. Prepare your Chromebook

### Turn on Developer Mode

1. Shut down the Chromebook.
2. Hold **Esc** and **Refresh** (the circular arrow on the top row), then press the power button.
3. At the recovery screen, press **Ctrl+D** to request Developer Mode. Follow the on-screen confirmation to enable it; on newer firmware use the Developer Mode menu if presented.
4. Allow ChromeOS to complete the reset. Start ChromeOS again and complete any setup needed to reach the browser.

<!-- SCREENSHOT: ../images/screenshots/developer-mode.png — photograph the actual Magneton recovery and Developer Mode confirmation screens. -->

Developer Mode allows operating systems such as Debian to boot, but disables normal ChromeOS verified-boot protections. The warning screen at startup is expected.

### Allow booting from a USB drive

While still in ChromeOS, open the browser and press **Ctrl+Alt+T**. Enter the following commands, one at a time:

```sh
shell
sudo crossystem dev_boot_usb=1
```

## 3. Download TillyOS

**[Go to TillyOS downloads](https://github.com/macg4dave/TillyOS/releases)**

Choose the intended release and read its notes. If the installer assets are not listed, do not download the source archive as a substitute. For 0.5.0, the expected files are:

- `tillyos-0.5.0-magneton-dvd-arm64.img.zst`, the installer image. If the release lists several `.zst.partNN` files instead, download all of them and join them as its release notes explain.
- `SHA256SUMS`, the checksums.

Decompress the `.img.zst` file with a tool that supports Zstandard, for example a current version of [7-Zip](https://www.7-zip.org/). You should then have:

```text
tillyos-0.5.0-magneton-dvd-arm64.img
```

Check the image against `SHA256SUMS` before writing it. On Windows, open PowerShell in the download folder:

```powershell
Get-FileHash .\tillyos-0.5.0-magneton-dvd-arm64.img -Algorithm SHA256
```

Compare the hash with the `.img` line in `SHA256SUMS` (case does not matter). If it differs, download the image again and do not use the damaged copy. On Linux, `sha256sum --check --ignore-missing SHA256SUMS` does the comparison for you.

## 4. Make the installation USB

The documented Windows method uses [Rufus](https://rufus.ie/). Download the standalone version from its website rather than the Microsoft Store version.

1. Insert the USB drive you want to use for TillyOS.
2. Open Rufus and select the drive under **Device**. Check its name and capacity carefully.
3. Click **SELECT** and open the extracted `.img` file.
4. Click **START**. Choose DD image mode if asked.

<!-- SCREENSHOT: ../images/screenshots/rufus.png — Rufus with the correct raw image and example USB device selected, before START. -->

## 5. Start the installer

1. Switch off the Chromebook.
2. Connect the installation drive and power on.
3. At the Developer Mode screen, press **Ctrl+U** to start from the external drive.
4. Wait for the Debian language selection screen.

<!-- SCREENSHOT: ../images/screenshots/external-boot.png — actual Magneton Developer Mode screen showing the external boot option. -->
<!-- SCREENSHOT: ../images/screenshots/installer-language.png — real TillyOS installer language screen. -->

The graphical installer is intended to open automatically; it can fall back to a text interface. If the screen remains blank, or external boot fails, stop and see [Need help](#need-help).

## 6. Install TillyOS

1. Choose your language, location and keyboard layout.
2. Connect to your network if you have one. Everything for a standard installation is on the installation drive, so this step is optional; apply Debian security updates after installation. In this beta, testers can log in to the running installer over SSH with a published password, so only connect to a network you trust (see the [known issues](../CHANGELOG.md#known-issues-in-050)).
3. Follow the prompts for your computer name, account, password and time zone. Use your own details and keep your password safe.
4. At **Partition disks**, check the destination by its size and identity. 
5. Choose guided partitioning on that disk and the **tillyos** recipe.
6. Select your choice of software.
7. Let the installer copy and install the software.

<!-- SCREENSHOT: ../images/screenshots/installer-network.png — Wi-Fi network selection. -->
<!-- SCREENSHOT: ../images/screenshots/installer-partitioning.png — guided partitioning showing the tillyos recipe and clearly identified target. -->
<!-- SCREENSHOT: ../images/screenshots/installer-desktop.png — Debian software selection screen. -->

## Need help?

| Problem | What to try |
| --- | --- |
| USB will not boot | Check Developer Mode, external boot, the correct image and its checksum. |
| Rufus reports Access is denied | Close applications using the drive and use standalone Rufus. See the [image-writing notes](DEBIAN-INSTALLER.md#write-the-image-windows-rufus). |
| No Wi-Fi | Skip the network step: a standard installation works offline. After installing, try again or use a compatible USB Ethernet adapter. |
| Installer does not appear | Stop before changing disks; consult the [installer documentation](DEBIAN-INSTALLER.md). |
| Want to return to ChromeOS | Follow [Google's recovery instructions](https://support.google.com/chromebook/answer/1080595). Recovery erases the internal drive. |

For questions about installing or using TillyOS, ask in [GitHub Discussions](https://github.com/macg4dave/TillyOS/discussions). For more on where to get help, see [SUPPORT.md](../.github/SUPPORT.md).


## After installation

Remove the installation drive when the installer requests it, then restart. At the Developer Mode screen, boot from the internal drive. Once logged in and connected to the internet, use your desktop software updater or `sudo apt update` followed by `sudo apt upgrade`. If installation or boot fails, see [Reporting problems](../readme.md#reporting-problems).
