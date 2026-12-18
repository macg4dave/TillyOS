<p align="center">
  <img src="images/banners/tillyos-github.svg" alt="TillyOS" width="100%">
</p>

<h1 align="center">Debian for your Chromebook</h1>
<p align="center">Install a full Linux desktop on supported Chromebook hardware, with the original firmware and familiar Debian tools.</p>

<p align="center">
  <a href="docs/DOWNLOAD.md"><img alt="Download options" src="https://img.shields.io/badge/Download%20options-8054AD?style=for-the-badge"></a>
  <a href="docs/INSTALL.md"><img alt="Installation guide" src="https://img.shields.io/badge/Installation%20guide-211A29?style=for-the-badge"></a>
</p>
<p align="center">
  <a href="docs/WHATS-NEW.md">What’s new</a> ·
  <a href="#create-your-installation-usb">Create a USB</a> ·
  <a href="docs/DEVICES.md">Compatibility</a> ·
  <a href="docs/FEATURES.md">Features</a> ·
  <a href="#frequently-asked-questions">FAQ</a> ·
  <a href="#need-help">Support</a> ·
  <a href="#developers-and-contributors">Developers</a>
</p>
<p align="center">
  <a href="https://github.com/macg4dave/TillyOS/releases"><img alt="Release status: stable" src="https://img.shields.io/badge/status-stable-2ea44f"></a>
  <a href="https://www.debian.org/"><img alt="Debian 13" src="https://img.shields.io/badge/Debian-13-A81D33?logo=debian&logoColor=white"></a>
  <img alt="ARM64" src="https://img.shields.io/badge/architecture-ARM64-555">
  <a href="https://github.com/macg4dave/TillyOS/actions/workflows/validate.yml"><img alt="Validation workflow" src="https://github.com/macg4dave/TillyOS/actions/workflows/validate.yml/badge.svg"></a>
  <a href="LICENSE.md"><img alt="GPLv3" src="https://img.shields.io/badge/licence-GPLv3-555"></a>
</p>

## TillyOS 1.1.0

> [!IMPORTANT]
> TillyOS 1.1.0 is the stable release for the Magneton Chromebook. Installing it erases ChromeOS on the internal drive. Read the [known issues](CHANGELOG.md#known-issues) and [hardware status](HARDWARE.md) before installing.

## What's new

**[TillyOS 1.1.0](https://github.com/macg4dave/TillyOS/releases/tag/v1.1.0)** installs GNOME and Xfce offline. Choose a desktop at login and add apps or KDE Plasma through Software Centre once connected.

[Explore release highlights →](docs/WHATS-NEW.md) · [Download options](docs/DOWNLOAD.md)

## What you get

<table>
<tr>
<td width="50%" valign="top">

**A proper Debian desktop**

GNOME and Xfce out of the box, with KDE Plasma one click away in TillyOS Software Centre. Install normal Debian software, use your own account and receive updates through APT.

</td>
<td width="50%" valign="top">

**Built for Chromebook hardware**

Device-specific kernel fixes, firmware, keyboard mapping and audio configuration are included in the base system.

</td>
</tr>
<tr>
<td valign="top">

**No replacement firmware**

Boot the standard Debian Installer using the Chromebook's existing Depthcharge firmware in Developer Mode.

</td>
<td valign="top">

**Install without internet**

The installation image includes the desktop choices and their dependencies. Connect later to update your system.

</td>
</tr>
</table>

[Explore all TillyOS features →](docs/FEATURES.md)

## Make it yours

<table>
<tr>
<td width="50%"><img src="images/wallpapers/tillyos-light.svg" alt="TillyOS light wallpaper" width="100%"></td>
<td width="50%"><img src="images/wallpapers/tillyos-dark.svg" alt="TillyOS dark wallpaper" width="100%"></td>
</tr>
<tr><td align="center">Light artwork</td><td align="center">Dark artwork</td></tr>
</table>

TillyOS includes its own artwork and desktop integration, Chromebook settings and optional software collections. Explore [applications](docs/APPS.md), [ShellMate](docs/SHELLMATE.md) and [branding](docs/BRANDING.md).

<!-- Real desktop screenshots belong here; see images/screenshots/README.md. -->

## 1. Check your Chromebook

**Magneton is the current target.** Other Chromebooks are not supported just because they use the same processor or share a brand name.

| | |
| --- | --- |
| Hardware codename | Magneton |
| Platform | Corsola |
| Processor | MediaTek MT8186 (ARM64) |

Open Chrome in ChromeOS, enter `chrome://system` in the address bar, then search for `HWID`. Check that the hardware ID begins with MAGNETON. [More about identifying your Chromebook](https://docs.chrultrabook.com/docs/getting-started/prerequisites.html).

[Magneton device guide](docs/devices/MAGNETON.md) · [All compatible devices](docs/DEVICES.md) · [Current hardware status](HARDWARE.md)

## Get started

| Step | What you need to do |
| --- | --- |
| 1. Prepare | Back up your files, create ChromeOS recovery media and check compatibility. |
| 2. Download | Get the latest installer from [GitHub Releases](https://github.com/macg4dave/TillyOS/releases/latest). |
| 3. Make a USB | Follow the [instructions for Windows, macOS or Linux](#create-your-installation-usb) below. |
| 4. Install | Follow the [installation guide](docs/INSTALL.md) to prepare your Chromebook and run the installer. |

> [!WARNING]
> Enabling Developer Mode deletes local ChromeOS data. Installing TillyOS on the internal drive replaces ChromeOS and erases its contents. Read the full guide before proceeding.

**[Read the installation guide →](docs/INSTALL.md)**

## Create your installation USB

You can do this on a Windows PC, a Mac or a Linux computer. You will need a **16 GB or larger USB stick** (a USB SSD or SD card also works) and enough free space on your computer to extract the image.

**[Download TillyOS →](https://github.com/macg4dave/TillyOS/releases/latest)**

Under **Assets**, download the file ending in `.img.zst` and the `SHA256SUMS` file. Do not download the source code archives. If a release supplies numbered parts instead, follow its instructions to join them first.

> [!WARNING]
> Writing the image erases everything on the selected USB drive. Back up its files and disconnect any other external drives before you begin. Keep your ChromeOS recovery drive separate.

Choose the instructions for the computer you are using:

<details>
<summary><strong>Windows</strong> — 7-Zip and Rufus</summary>

1. Download and install [7-Zip](https://www.7-zip.org/). In File Explorer, right-click the downloaded `.img.zst` file and choose **7-Zip → Extract Here** (under **Show more options** on Windows 11).
2. [Check the extracted `.img` file](docs/INSTALL.md#verify-the-image).
3. Download the standalone version of [Rufus](https://rufus.ie/) and open it. Insert your USB stick.
4. Under **Device**, select your USB stick. Check its name and size.
5. Click **SELECT** and open the extracted `.img` file.
6. Click **START** and confirm. If asked, choose **DD Image mode**.
7. Wait until Rufus finishes, then safely eject the drive.

If Rufus reports **Access is denied**, close any windows or programs using the drive and check the [image-writing troubleshooting notes](docs/DEBIAN-INSTALLER.md#write-the-image-windows-rufus).

</details>

<details>
<summary><strong>macOS</strong> — Keka and balenaEtcher</summary>

1. Download [Keka](https://www.keka.io/) and open the downloaded `.img.zst` file with it to extract the `.img` file.
2. [Check the extracted `.img` file](docs/INSTALL.md#verify-the-image).
3. Download [balenaEtcher](https://etcher.balena.io/) for your Mac (Intel or Apple Silicon), install it and open it.
4. Insert your USB stick. Click **Flash from file** and select the extracted `.img` file.
5. Click **Select target**, choose your USB stick and check its name and size.
6. Click **Flash!** and enter your Mac password if asked.
7. Let Etcher finish writing and validating the image, then safely eject the drive.

</details>

<details>
<summary><strong>Linux</strong> — GNOME Disks</summary>

1. Install Zstandard and GNOME Disks using your distribution's package manager. On Debian:

   ```sh
   sudo apt install zstd gnome-disk-utility
   ```

2. Open a terminal in the folder containing the download and extract it (use the filename of your downloaded release):

   ```sh
   zstd -d tillyos-1.1.0-magneton-dvd-arm64.img.zst
   ```

3. [Check the extracted `.img` file](docs/INSTALL.md#verify-the-image).
4. Insert your USB stick and open **Disks** from your application menu.
5. Select the USB stick in the left-hand panel. Check its name and size.
6. Open the drive menu (⋮), choose **Restore Disk Image…** and select the extracted `.img` file.
7. Click **Start Restoring…**, confirm and wait until it finishes. Eject the drive.

</details>

> [!TIP]
> Your computer may ask to format the USB drive after writing it, or report that some partitions cannot be read. Cancel or ignore these messages. Do not format the drive after a successful write — it is ready for the Chromebook.

**Ready to install?** Follow the [installation guide](docs/INSTALL.md#2-prepare-your-chromebook) to enable Developer Mode and external boot, then [start the installer](docs/INSTALL.md#5-start-the-installer). TillyOS installs offline.

## Frequently asked questions

<details>
<summary>Can I install TillyOS on any Chromebook?</summary>

No. Magneton is the only supported Chromebook. Check your hardware ID in the [compatibility guide](docs/DEVICES.md).

</details>

<details>
<summary>Is TillyOS Debian?</summary>

Yes. It installs Debian 13 with Chromebook-specific hardware support, tools and artwork. Standard Debian packages and updates remain available.

</details>

<details>
<summary>Do I need to flash custom firmware?</summary>

No. Magneton uses its original Depthcharge firmware in Developer Mode. Developer Mode reduces normal verified-boot protections.

</details>

<details>
<summary>Will I lose ChromeOS or my files?</summary>

Yes, enabling Developer Mode erases local ChromeOS data, and installing on internal storage replaces ChromeOS. Back up and prepare recovery media before starting.

</details>

<details>
<summary>Do I need internet access?</summary>

Not for standard installation. The image contains the needed packages. Connect afterwards for updates.

</details>

[See all frequently asked questions →](docs/FAQ.md)

## Need help?

| I want to… | Where to go |
| --- | --- |
| Install or troubleshoot TillyOS | [Installation guide](docs/INSTALL.md#need-help) |
| Ask a question | [Discussions](https://github.com/macg4dave/TillyOS/discussions) |
| Report a bug | [Bug report](https://github.com/macg4dave/TillyOS/issues/new?template=bug-report.yml) |
| Share a hardware test | [Hardware report](https://github.com/macg4dave/TillyOS/issues/new?template=hardware-report.yml) |
| Suggest a feature | [Feature request](https://github.com/macg4dave/TillyOS/issues/new?template=feature-request.yml) |
| Return to ChromeOS | [Google recovery guide](https://support.google.com/chromebook/answer/1080595) |

## Reporting problems

Search [existing issues](https://github.com/macg4dave/TillyOS/issues?q=is%3Aissue) before opening a report. Include the release, hardware codename, steps to reproduce, expected result and actual result. Successful hardware tests are welcome too.

| Where it failed | Useful logs |
| --- | --- |
| Installer | ZIP the newest `boot-N` folder from the USB's `TILLYOSLOG` volume. Cancel any Windows prompts to format other partitions. |
| Installed system | `tillyos hardware report > tillyos-report.json` and, if relevant, `journalctl -b > journal.txt` (or `journalctl -b -1` for the previous boot). |
| Installer on installed system | `/var/log/installer/syslog` |

Remove private information from logs before posting. Report security problems [privately](https://github.com/macg4dave/TillyOS/security/advisories/new), not in a public issue.

## Developers and contributors

TillyOS uses Debian Installer, Debian packages and the existing Chromebook boot chain, with device-specific integration and primarily Rust tooling.

| Explore the project | Start here |
| --- | --- |
| Build and architecture | [Development](docs/DEVELOPMENT.md) · [Installer internals](docs/DEBIAN-INSTALLER.md) · [Rust](docs/RUST.md) |
| Hardware and validation | [Hardware](HARDWARE.md) · [Testing](TESTING.md) |
| Contribute | [Contributing](CONTRIBUTING.md) · [Open issues](https://github.com/macg4dave/TillyOS/issues) · [Roadmap board](https://github.com/users/macg4dave/projects/2) |
| Releases | [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Release process](docs/RELEASING.md) |
| Community | [Support](.github/SUPPORT.md) · [Code of conduct](.github/CODE_OF_CONDUCT.md) · [Security](.github/SECURITY.md) |
| Design | [Visual identity](images/STYLE-GUIDE.md) · [Branding integration](docs/BRANDING.md) |

## Licence and credits

TillyOS builds on the [Velvet OS imagebuilder](https://github.com/velvet-os/imagebuilder), distributed under the GNU General Public License version 3. Original copyright and licence notices are retained. Debian packages, firmware and other third-party components retain their own licences. See [LICENSE.md](LICENSE.md).

<p align="center"><img src="images/mascot/together/sitting.png" alt="Ruby and Dusty, the TillyOS mascots" width="180"></p>
<p align="center"><a href="https://github.com/macg4dave/TillyOS/discussions">Join the community</a> · <a href="https://github.com/macg4dave/TillyOS">Star TillyOS on GitHub</a></p>
