<p align="center">
  <img src="images/banners/tillyos-github.svg" alt="TillyOS" width="760">
</p>

<h1 align="center">TillyOS</h1>
<p align="center">Debian Linux for your Chromebook.</p>

<p align="center">
  <a href="https://github.com/macg4dave/TillyOS/actions/workflows/validate.yml"><img alt="Validation" src="https://github.com/macg4dave/TillyOS/actions/workflows/validate.yml/badge.svg"></a>
  <a href="https://github.com/macg4dave/TillyOS/releases"><img alt="Latest release, including betas" src="https://img.shields.io/github/v/release/macg4dave/TillyOS?include_prereleases&label=release"></a>
  <a href="#this-is-a-beta-release"><img alt="Status: beta, live testing" src="https://img.shields.io/badge/status-beta%20(live%20testing)-orange"></a>
  <a href="https://www.debian.org/"><img alt="Debian 13" src="https://img.shields.io/badge/Debian-13-A81D33?logo=debian&logoColor=white"></a>
  <img alt="ARM64" src="https://img.shields.io/badge/architecture-ARM64-555">
  <a href="LICENSE.md"><img alt="GPL v3" src="https://img.shields.io/badge/licence-GPLv3-blue"></a>
</p>

<p align="center">
  <a href="#1-check-your-chromebook"><strong>Get started</strong></a> ·
  <a href="https://github.com/macg4dave/TillyOS/releases">Downloads</a> ·
  <a href="#reporting-problems">Report a problem</a> ·
  <a href="#developers-and-contributors">Development</a>
</p>

TillyOS makes it easier to install Debian on Magneton Chromebooks. You get a normal Linux desktop, with your own account, your choice of applications and the usual Debian software updates. The project takes care of the Chromebook-specific work needed to get Debian running.

You do not need to replace your Chromebook's firmware or build Linux yourself.

## This is a beta release

> [!WARNING]
> **TillyOS 0.5.0 is a beta, live-testing release.** This is the first public release. It is for people who want to help test TillyOS on real hardware and report what they find.

Before you install the beta:

- **Back up anything you need.** Installing TillyOS on the internal drive erases ChromeOS and everything stored on the Chromebook.
- **Make a ChromeOS recovery USB drive** so you can return to ChromeOS ([Google's instructions](https://support.google.com/chromebook/answer/1080595)).
- **Expect bugs.** Earlier test images installed and booted on the Magneton, but this release has not yet had a full installation on a Magneton. Read the [known issues](CHANGELOG.md#known-issues-in-050) first.
- **Tell us how it went.** Failed and successful installations are both useful. See [Reporting problems](#reporting-problems).

Installed systems receive fixes through normal software updates, so you do not need to reinstall for every beta fix.

## A look at the desktop

<!-- SCREENSHOT: replace this reference with images/screenshots/desktop.png from a real TillyOS installation. -->
![Debian 13 GNOME desktop, temporary reference](https://upload.wikimedia.org/wikipedia/commons/e/e9/Debian_13.0.0_GNOME_default_desktop_-_English.png)

*Temporary screenshot of standard Debian 13 with GNOME, not an actual TillyOS screenshot. [Image credits](images/screenshots/README.md).*

TillyOS uses the standard Debian installer, so you can choose a desktop such as GNOME or Xfce. TillyOS also includes its own artwork, wallpapers and hardware settings.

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
4. Look at the beginning of the hardware ID.

See the [Chromebook hardware identification guide](https://docs.chrultrabook.com/docs/getting-started/prerequisites.html) for more help.

<!-- SCREENSHOT: images/screenshots/hardware-id.png — ChromeOS system information showing the MAGNETON HWID, with unnecessary identifying information hidden. -->

You will need:

- Your Chromebook and its charger.
- An 8 GB or larger USB stick, USB SSD or microSD card. Writing the installer erases it.
- A ChromeOS recovery USB drive, in case you need to restore the original system. Use a different drive from the installer.
- Optional: internet access during installation, for Debian's latest security updates. Everything needed for a standard installation is on the USB image.

> [!WARNING]
> Turning on Developer Mode deletes local ChromeOS data. Installing TillyOS on the internal drive replaces ChromeOS and deletes its contents.
[Google's recovery instructions](https://support.google.com/chromebook/answer/1080595)


## 2. Prepare your Chromebook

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

## 3. Download TillyOS

**[Go to TillyOS downloads](https://github.com/macg4dave/TillyOS/releases)**

From the newest release, download:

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

<!-- SCREENSHOT: images/screenshots/rufus.png — Rufus with the correct raw image and example USB device selected, before START. -->

## 5. Start the installer

1. Switch off the Chromebook.
2. Connect the installation drive and power on.
3. At the Developer Mode screen, press **Ctrl+U** to start from the external drive.
4. Wait for the Debian language selection screen.

<!-- SCREENSHOT: images/screenshots/external-boot.png — actual Magneton Developer Mode screen showing the external boot option. -->
<!-- SCREENSHOT: images/screenshots/installer-language.png — real TillyOS installer language screen. -->

The graphical installer is intended to open automatically; it can fall back to a text interface. If the screen remains blank, or external boot fails, stop and see [Need help](#need-help).

## 6. Install TillyOS

1. Choose your language, location and keyboard layout.
2. Connect to your network if you have one. Everything for a standard installation is on the installation drive, so this step is optional; with a network, the installer also offers Debian security updates. In this beta, testers can log in to the running installer over SSH with a published password, so only connect to a network you trust (see the [known issues](CHANGELOG.md#known-issues-in-050)).
3. Follow the prompts for your computer name, account, password and time zone. Use your own details and keep your password safe.
4. At **Partition disks**, check the destination by its size and identity. 
5. Choose guided partitioning on that disk and the **tillyos** recipe.
6. Select your choice of software.
7. Let the installer copy and install the software.

<!-- SCREENSHOT: images/screenshots/installer-network.png — Wi-Fi network selection. -->
<!-- SCREENSHOT: images/screenshots/installer-partitioning.png — guided partitioning showing the tillyos recipe and clearly identified target. -->
<!-- SCREENSHOT: images/screenshots/installer-desktop.png — Debian software selection screen. -->

## Need help?

| Problem | What to try |
| --- | --- |
| USB will not boot | Check Developer Mode, external boot, the correct image and its checksum. |
| Rufus reports Access is denied | Close applications using the drive and use standalone Rufus. See the [image-writing notes](docs/DEBIAN-INSTALLER.md#write-the-image-windows-rufus). |
| No Wi-Fi | Skip the network step: a standard installation works offline. After installing, try again or use a compatible USB Ethernet adapter. |
| Installer does not appear | Stop before changing disks; consult the [installer documentation](docs/DEBIAN-INSTALLER.md). |
| Want to return to ChromeOS | Follow [Google's recovery instructions](https://support.google.com/chromebook/answer/1080595). Recovery erases the internal drive. |

For questions about installing or using TillyOS, ask in [GitHub Discussions](https://github.com/macg4dave/TillyOS/discussions). For more on where to get help, see [SUPPORT.md](.github/SUPPORT.md).

## Reporting problems

Reports from beta testers decide what gets fixed before TillyOS 1.0. Reports of what works are useful too.

1. **Search [existing issues](https://github.com/macg4dave/TillyOS/issues?q=is%3Aissue)** first. If someone has already reported your problem, add your details there.
2. **[Open a new issue](https://github.com/macg4dave/TillyOS/issues/new/choose)** and choose a form:
   - **Bug report:** something does not work, from starting the installer to using the installed desktop.
   - **Hardware test report:** what worked and what did not on your Chromebook.
   - **Feature request:** an idea or improvement.
3. Include the TillyOS release (for example `0.5.0`), your Chromebook model, what you did, what you expected and what happened instead.

### Logs that help

| Where it failed | What to attach |
| --- | --- |
| Installer | The installation USB stick has a small `TILLYOSLOG` drive. Plug it into another computer and attach the newest `boot-N` folder as a ZIP file. If Windows offers to format the stick's other partitions, choose **Cancel**. |
| Installed system | The output of `tillyos hardware report > tillyos-report.json`, a hardware summary that is designed to leave out serial numbers and personal data. For a specific problem, also attach `journalctl -b > journal.txt` (or `journalctl -b -1` for the previous boot). |
| Installer, on an installed system | `/var/log/installer/syslog` (run `sudo cp /var/log/installer/syslog ~/` first, so you can read it). |

> [!CAUTION]
> Check logs before you attach them. Remove passwords, Wi-Fi network names and keys, email addresses and anything else personal.

**Security problems:** do not open a public issue. [Report it privately](https://github.com/macg4dave/TillyOS/security/advisories/new) instead, as described in the [security policy](.github/SECURITY.md).

## Developers and contributors

TillyOS builds on Debian 13 ARM64 and the Chromebook's original Depthcharge firmware. It uses Debian Installer, standard Debian packages and Debian's boot and update tooling, with a device-specific overlay. Project tooling is primarily Rust. The aim is to keep the installed system recognisably Debian rather than maintain unnecessary replacements.

| Documentation | Contents |
| --- | --- |
| [Installer](docs/DEBIAN-INSTALLER.md) | Image construction, boot process, physical test plan |
| [Development](docs/DEVELOPMENT.md) · [Rust](docs/RUST.md) | Local builds, Docker and project tools |
| [Hardware](HARDWARE.md) · [Testing](TESTING.md) | Hardware status and validation |
| [Issues](https://github.com/macg4dave/TillyOS/issues) · [Roadmap board](https://github.com/macg4dave/TillyOS/projects) | Open work, bugs and test results |
| [Applications](docs/APPS.md) · [ShellMate](docs/SHELLMATE.md) | Optional software and shell integration |
| [Branding](docs/BRANDING.md) · [Style guide](images/STYLE-GUIDE.md) | Artwork, themes and design |
| [Roadmap](ROADMAP.md) · [Changelog](CHANGELOG.md) | Planned work and changes |
| [Contributing](CONTRIBUTING.md) · [Releasing](docs/RELEASING.md) | Contributions and release requirements |
| [Code of conduct](.github/CODE_OF_CONDUCT.md) · [Security](.github/SECURITY.md) · [Support](.github/SUPPORT.md) | Community standards, private security reports and where to get help |

Hardware testing, installer fixes and improvements to documentation are particularly welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) before submitting changes.

## Licence and credits

TillyOS builds on the [Velvet OS imagebuilder](https://github.com/velvet-os/imagebuilder), distributed under the GNU General Public License version 3. The original licence and applicable copyright notices are retained, with thanks to its contributors.

See [LICENSE.md](LICENSE.md). Debian packages, firmware and other third-party components retain their own licences.

<p align="center">
  <img src="images/mascot/together/sitting.png" alt="Ruby and Dusty, the TillyOS mascots" width="220">
</p>
