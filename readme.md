<p align="center">
  <img src="images/banners/tillyos-github.svg" alt="TillyOS" width="760">
</p>

<h1 align="center">TillyOS</h1>
<p align="center">Debian Linux for your Chromebook.</p>

<p align="center">
  <a href="https://github.com/macg4dave/TillyOS/actions/workflows/validate.yml"><img alt="Validation" src="https://github.com/macg4dave/TillyOS/actions/workflows/validate.yml/badge.svg"></a>
  <a href="https://github.com/macg4dave/TillyOS/releases"><img alt="Status: pre-release" src="https://img.shields.io/badge/status-pre--release-orange"></a>
  <a href="https://www.debian.org/"><img alt="Debian 13" src="https://img.shields.io/badge/Debian-13-A81D33?logo=debian&logoColor=white"></a>
  <img alt="ARM64" src="https://img.shields.io/badge/architecture-ARM64-555">
  <a href="LICENSE.md"><img alt="GPL v3" src="https://img.shields.io/badge/licence-GPLv3-blue"></a>
</p>

<p align="center">
  <a href="#1-check-your-chromebook"><strong>Get started</strong></a> ·
  <a href="https://github.com/macg4dave/TillyOS/releases">Downloads</a> ·
  <a href="#need-help">Help</a> ·
  <a href="#developers-and-contributors">Development</a>
</p>

TillyOS makes it easier to install Debian on Magneton Chromebooks. You get a normal Linux desktop, with your own account, your choice of applications and the usual Debian software updates. The project takes care of the Chromebook-specific work needed to get Debian running.

You do not need to replace your Chromebook's firmware or build Linux yourself.

> [!IMPORTANT]
> TillyOS is preparing for its first release. Earlier installer builds have successfully booted and installed Debian on the target Chromebook, but the current installer still needs physical testing. There is no stable release available yet. The instructions below describe the intended installation process and are currently for testers with a backup and recovery media.

## A look at the desktop

<!-- SCREENSHOT: replace this reference with images/screenshots/desktop.png from a real TillyOS installation. -->
![Debian 13 GNOME desktop, temporary reference](https://upload.wikimedia.org/wikipedia/commons/e/e9/Debian_13.0.0_GNOME_default_desktop_-_English.png)

*Temporary screenshot of standard Debian 13 with GNOME, not an actual TillyOS screenshot. [Image credits](images/screenshots/README.md).*

TillyOS uses the standard Debian installer, so you can choose a desktop such as GNOME or Xfce. TillyOS also includes its own artwork, wallpapers and hardware settings.

## 1. Check your Chromebook

TillyOS currently targets Chromebooks with the **Magneton** hardware codename. Compatibility is based on the hardware inside your Chromebook, not its brand or shop model name.

| Hardware | Supported target |
| --- | --- |
| Device codename | **Magneton** |
| Platform family | Corsola |
| Processor | MediaTek MT8186 (ARM64) |

### Is my Chromebook compatible?

You can check in ChromeOS without installing anything or enabling Developer Mode.

1. Open Chrome on your Chromebook.
2. Type `chrome://system` into the address bar and press Enter.
3. Press **Ctrl+F** and search for `HWID` (Hardware ID).
4. Look at the beginning of the hardware ID.

| What you see | What it means |
| --- | --- |
| Starts with `MAGNETON` | Your Chromebook matches the current TillyOS hardware target. |
| Starts with anything else | Your Chromebook is not currently supported. |

<!-- SCREENSHOT: images/screenshots/hardware-id.png — ChromeOS system information showing the MAGNETON HWID, with unnecessary identifying information hidden. -->

If ChromeOS will not start, you can also enter the recovery screen using **Esc + Refresh + Power** and look for the model or hardware ID (which may be under debug information). You do not need to start recovery or enable Developer Mode just to check it. Switch off afterwards.

See the [Chromebook hardware identification guide](https://docs.chrultrabook.com/docs/getting-started/prerequisites.html) for more help.

> [!IMPORTANT]
> Corsola or MT8186 alone does not establish compatibility. The current image is specifically for Magneton. Other devices in the same hardware family may need different drivers or configuration.

The Lenovo IdeaPad Slim 3 Chromebook 14M868 (82XJ) is the device used for physical development and testing, not the rule for deciding compatibility. Other Magneton variants have not necessarily been physically tested. See the [hardware test matrix](HARDWARE.md) for confirmed results.

You will need:

- Your Chromebook and its charger.
- A USB stick, USB SSD or microSD card for the installer, large enough for the image.
- Another drive for ChromeOS recovery, kept separate from the installer.
- Internet access during installation (Wi-Fi or a USB Ethernet adapter).
- Access to another computer to prepare the installer if needed.

> [!WARNING]
> Turning on Developer Mode deletes local ChromeOS data. Installing TillyOS on the internal drive replaces ChromeOS and deletes its contents. Back up your files first. Do not proceed on a school or work-managed Chromebook.

Create ChromeOS recovery media using [Google's recovery instructions](https://support.google.com/chromebook/answer/1080595) before changing anything. Keep it somewhere safe.

## 2. Prepare your Chromebook

Skip this section if Developer Mode and external boot are already enabled.

### Turn on Developer Mode

1. Shut down the Chromebook.
2. Hold **Esc** and **Refresh** (the circular arrow on the top row), then press the power button.
3. At the recovery screen, press **Ctrl+D** to request Developer Mode. Follow the on-screen confirmation to enable it; on newer firmware use the Developer Mode menu if presented.
4. Allow ChromeOS to complete the reset. Start ChromeOS again and complete any setup needed to reach the browser.

<!-- SCREENSHOT: images/screenshots/developer-mode.png — photograph the actual Magneton recovery and Developer Mode confirmation screens. -->

Developer Mode allows operating systems such as Debian to boot, but disables normal ChromeOS verified-boot protections. The warning screen at startup is expected.

### Allow booting from a USB drive

While still in ChromeOS, open the browser and press **Ctrl+Alt+T**. Enter the following commands, one at a time:

```sh
shell
sudo crossystem dev_boot_usb=1
```

Restart the Chromebook. This is a one-time setting. If the shell is unavailable or the command fails, stop and consult the [ChromiumOS setup guide](https://www.chromium.org/chromium-os/developer-library/getting-started/setup-chromebook/). Do not remove firmware write protection or change unrelated settings.

These are the standard ChromeOS preparation steps; the precise menu sequence still needs to be photographed and checked on a factory-state Magneton.

## 3. Download TillyOS

**[Go to TillyOS downloads](https://github.com/macg4dave/TillyOS/releases)**

Stable images will be published under Releases once the hardware tests are complete. Do not download the green **Code** button's ZIP file: that contains source code, not an installer.

For testers only, open the [installer build page](https://github.com/macg4dave/TillyOS/actions/workflows/magneton-installer.yml), select a successful run and look for the artifact named `tillyos-magneton-debian13-installer-arm64`. GitHub may require you to sign in; artifacts expire after seven days. A successful build is not proof that every hardware feature works.

Extract the downloaded ZIP, then extract the `.img.zst` file with a tool that supports Zstandard (for example, a current version of [7-Zip](https://www.7-zip.org/)). You should have a file named:

```text
tillyos-magneton-debian13-installer-arm64.img
```

Check the image against its accompanying `SHA256SUMS` before writing it. On Windows, open PowerShell in the extracted folder:

```powershell
Get-FileHash .\tillyos-magneton-debian13-installer-arm64.img -Algorithm SHA256
```

Compare the hash with the entry for the raw `.img` file in `SHA256SUMS`. If it differs, do not use that image.

## 4. Make the installation USB

The documented Windows method uses [Rufus](https://rufus.ie/). Download the standalone version from its website rather than the Microsoft Store version.

1. Insert the USB drive you want to use for TillyOS.
2. Open Rufus and select the drive under **Device**. Check its name and capacity carefully.
3. Click **SELECT** and open the extracted `.img` file.
4. Click **START**. Choose DD image mode if asked.
5. Confirm only when you are certain you have selected the correct drive. Wait for the write to finish, then safely remove it.

> [!CAUTION]
> This erases the selected USB drive. Do not select your backup drive or ChromeOS recovery drive.

<!-- SCREENSHOT: images/screenshots/rufus.png — Rufus with the correct raw image and example USB device selected, before START. -->

If Windows asks you to format a partition afterwards, cancel. The drive is not meant to look like an ordinary Windows disk.

## 5. Start the installer

1. Switch off the Chromebook.
2. Connect the installation drive and power on.
3. At the Developer Mode screen, press **Ctrl+U** to start from the external drive.
4. Wait for the Debian language selection screen.

<!-- SCREENSHOT: images/screenshots/external-boot.png — actual Magneton Developer Mode screen showing the external boot option. -->
<!-- SCREENSHOT: images/screenshots/installer-language.png — real TillyOS installer language screen. -->

The graphical installer is intended to open automatically; it can fall back to a text interface. If the screen remains blank, or external boot fails, stop and see [Need help](#need-help).

Testers should follow the [physical test plan](docs/DEBIAN-INSTALLER.md#physical-test-plan) and check that the installer starts, networking works and the installation medium is protected before writing to any disk.

## 6. Install TillyOS

The installer is the normal Debian installer, not a separate TillyOS account or setup system.

1. Choose your language, location and keyboard layout.
2. Connect to your network and let the installer contact the Debian software mirror.
3. Follow the prompts for your computer name, account, password and time zone. Use your own details and keep your password safe.
4. At **Partition disks**, check the destination by its size and identity. For current testing, use a separate spare external disk, not the internal Chromebook storage. Choose guided partitioning on that disk and the **tillyos** recipe.
5. Review the proposed changes carefully before allowing the installer to write them. If you cannot identify the correct disk or the tillyos recipe is missing, stop.
6. When offered a choice of software, select a desktop environment (GNOME is a good starting point; Xfce is another option).
7. Let Debian download and install the software. Follow the final restart prompt and remove the installer drive.

<!-- SCREENSHOT: images/screenshots/installer-network.png — Wi-Fi network selection. -->
<!-- SCREENSHOT: images/screenshots/installer-partitioning.png — guided partitioning showing the tillyos recipe and clearly identified target. -->
<!-- SCREENSHOT: images/screenshots/installer-desktop.png — Debian software selection screen. -->

> [!CAUTION]
> Only install to the internal drive once the current image and recovery procedure have passed the physical tests. The full internal installation replaces ChromeOS; it is not a dual-boot setup.

## 7. Your first start

If you installed onto a spare external disk, leave that disk connected and press **Ctrl+U** at the Developer Mode screen. For an internal installation, **Ctrl+D** starts the internal system without waiting for the firmware's usual countdown.

Sign in with the account you created during installation. Check your network, display, keyboard and touchpad. Save work before testing sleep or other hardware features.

<!-- SCREENSHOT: images/screenshots/first-login.png — actual TillyOS desktop after first login, without personal information. -->

You can install ordinary Debian software. TillyOS also has [optional application collections](docs/APPS.md) covering internet, office, media and development tools. With the TillyOS software archive available, the general collection can be installed from a terminal:

```sh
sudo apt update
sudo apt install tillyos-apps
```

Chrome and VS Code are optional and require their vendor repositories; the application guide explains how to enable them.

## What works today?

These results come from earlier physical tests and development work, not certification of the latest image.

| Feature | Status |
| --- | --- |
| Starting the installer, installing Debian and internal boot | Demonstrated on an earlier image |
| GNOME desktop and hardware graphics acceleration | Demonstrated on the test installation |
| Wi-Fi | Worked in an earlier installer and installed system over IPv4 |
| Keyboard and touchpad | Working; touchpad feel still being evaluated |
| Speakers, microphone and camera | Tested with fixes on the existing installation; fresh-install verification pending |
| Sleep and wake | Work in progress; deep sleep is not reliable |
| Kernel updates and recovery | Automated checks exist; physical fallback still needs testing |

Read the [hardware test matrix](HARDWARE.md) and [current limitations](docs/DEBIAN-INSTALLER.md#known-limitations) before relying on TillyOS as your only computer. The latest graphical installer, external installation and recovery are still release gates.

## Need help?

| Problem | What to try |
| --- | --- |
| USB will not boot | Check Developer Mode, external boot, the correct image and its checksum. |
| Rufus reports Access is denied | Close applications using the drive and use standalone Rufus. See the [image-writing notes](docs/DEBIAN-INSTALLER.md#write-the-image-windows-rufus). |
| No Wi-Fi | Try a compatible USB Ethernet adapter; installation requires internet access. |
| Installer does not appear | Stop before changing disks; consult the [installer documentation](docs/DEBIAN-INSTALLER.md). |
| Want to return to ChromeOS | Follow [Google's recovery instructions](https://support.google.com/chromebook/answer/1080595). Recovery erases the internal drive. |

For a hardware or installation problem, record your exact Chromebook model, the image or build used, what happened and any error messages. Avoid posting passwords, Wi-Fi credentials or personal information.

GitHub Issues is currently disabled; the project will need it enabled before reports can be submitted. See [repository settings](docs/REPOSITORY-SETTINGS.md).

## Developers and contributors

TillyOS builds on Debian 13 ARM64 and the Chromebook's original Depthcharge firmware. It uses Debian Installer, standard Debian packages and Debian's boot and update tooling, with a device-specific overlay. Project tooling is primarily Rust. The aim is to keep the installed system recognisably Debian rather than maintain unnecessary replacements.

| Documentation | Contents |
| --- | --- |
| [Installer](docs/DEBIAN-INSTALLER.md) | Image construction, boot process, physical test plan |
| [Development](docs/DEVELOPMENT.md) · [Rust](docs/RUST.md) | Local builds, Docker and project tools |
| [Hardware](HARDWARE.md) · [Testing](TESTING.md) | Device evidence and validation |
| [Hardware follow-up](docs/MAGNETON-HARDWARE-FOLLOWUP.md) | Driver fixes and remaining issues |
| [Applications](docs/APPS.md) · [ShellMate](docs/SHELLMATE.md) | Optional software and shell integration |
| [Branding](docs/BRANDING.md) · [Style guide](images/STYLE-GUIDE.md) | Artwork, themes and design |
| [Roadmap](ROADMAP.md) · [Changelog](CHANGELOG.md) | Planned work and changes |
| [Contributing](CONTRIBUTING.md) · [Releasing](docs/RELEASING.md) | Contributions and release requirements |

Hardware testing, installer fixes and improvements to documentation are particularly welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) before submitting changes.

## Licence and credits

TillyOS builds on the [Velvet OS imagebuilder](https://github.com/velvet-os/imagebuilder), distributed under the GNU General Public License version 3. The original licence and applicable copyright notices are retained, with thanks to its contributors.

See [LICENSE.md](LICENSE.md). Debian packages, firmware and other third-party components retain their own licences.

<p align="center">
  <img src="images/mascot/together/sitting.png" alt="Ruby and Dusty, the TillyOS mascots" width="220">
</p>
