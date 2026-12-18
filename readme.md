<p align="center">
  <img src="images/banners/tillyos-github.svg" alt="TillyOS" width="100%">
</p>

<h1 align="center">Debian for your Chromebook</h1>
<p align="center">A full Debian desktop, without replacing your Chromebook’s firmware.</p>

<p align="center">
  <a href="https://github.com/macg4dave/TillyOS/releases/latest"><img alt="Download TillyOS" src="https://img.shields.io/badge/Download%20TillyOS-8054AD?style=for-the-badge"></a>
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

## What's new

**TillyOS 1.1.0 is here.** Install offline, choose between GNOME and Xfce, and discover more apps in the new Software Centre.

[What's new in 1.1.0 →](docs/WHATS-NEW.md) · [Download options](docs/DOWNLOAD.md)

## What you get

<table>
<tr>
<td width="50%" valign="top">

**Debian, made for your Chromebook**

Debian 13 with the drivers, firmware and keyboard support your Chromebook needs.

</td>
<td width="50%" valign="top">

**Your desktop. Your choice.**

GNOME and Xfce are included. Add KDE Plasma and your favourite apps with Software Centre.

</td>
</tr>
<tr>
<td valign="top">

**Keep your firmware**

No custom firmware to flash. TillyOS uses the original Chromebook bootloader.

</td>
<td valign="top">

**Ready to install offline**

Everything you need is on the installation drive.

</td>
</tr>
</table>

[Explore TillyOS →](docs/FEATURES.md)

## Make it yours

<table>
<tr>
<td width="50%"><img src="images/wallpapers/tillyos-light.svg" alt="Light wallpaper" width="100%"></td>
<td width="50%"><img src="images/wallpapers/tillyos-dark.svg" alt="Dark wallpaper" width="100%"></td>
</tr>
<tr><td align="center">Light</td><td align="center">Dark</td></tr>
</table>

[Apps and settings](docs/APPS.md) · [ShellMate](docs/SHELLMATE.md) · [Artwork](docs/BRANDING.md)

<!-- Real desktop screenshots belong here; see images/screenshots/README.md. -->

## Check your Chromebook

TillyOS supports **Magneton** Chromebooks only (MediaTek MT8186, Corsola).

Not sure? Open Chrome, go to `chrome://system` and look for `HWID`. It should begin with **MAGNETON**.

[Check compatibility](docs/DEVICES.md) · [Magneton guide](docs/devices/MAGNETON.md) · [Known issues](CHANGELOG.md#known-issues) · [Hardware status](HARDWARE.md)

## Get started

> [!WARNING]
> Enabling Developer Mode erases local data. Installing TillyOS on the internal drive erases ChromeOS and its files. Back up your files and [make a recovery drive](https://support.google.com/chromebook/answer/1080595) first.

1. [Download TillyOS](https://github.com/macg4dave/TillyOS/releases/latest).
2. [Create your installation USB](#create-your-installation-usb).
3. [Install TillyOS](docs/INSTALL.md).

## Create your installation USB

You'll need a **USB stick, SD card or external SSD of 2 GB or larger**, with room for the extracted image.

Under **Assets** in [the latest release](https://github.com/macg4dave/TillyOS/releases/latest), download the `.img.zst` and `SHA256SUMS` files. Extract and [check the image](docs/INSTALL.md#verify-the-image) before writing it.

> [!WARNING]
> Writing the image erases the selected drive. Double-check its name and size.

<details>
<summary><strong>Windows</strong></summary>

1. Extract the `.img.zst` with the latest [7-Zip](https://www.7-zip.org/).
2. Open [Rufus](https://rufus.ie/) (standalone version) and choose your USB drive under **Device**.
3. Click **SELECT** and choose the extracted `.img` file.
4. Click **START**. Choose **DD Image mode** if asked.

[Having trouble with Rufus?](docs/DEBIAN-INSTALLER.md#write-the-image-windows-rufus)

</details>

<details>
<summary><strong>macOS</strong></summary>

1. Extract the `.img.zst` with [Keka](https://www.keka.io/). For ZIP archives, use [The Unarchiver](https://theunarchiver.com/).
2. Open [balenaEtcher](https://etcher.balena.io/) and click **Flash from file**.
3. Choose the extracted `.img` file, then **Select target** and pick your USB drive.
4. Click **Flash!** and wait for validation to finish.

</details>

<details>
<summary><strong>Linux</strong></summary>

1. Install Zstandard and GNOME Disks. On Debian:

   ```sh
   sudo apt install zstd gnome-disk-utility
   ```

2. Extract the image in your download folder (use your release's filename):

   ```sh
   zstd -d tillyos-1.1.0-magneton-dvd-arm64.img.zst
   ```

3. Open **Disks**, select your USB drive and choose **Restore Disk Image…** from the drive menu.
4. Choose the extracted `.img` and click **Start Restoring…**.

</details>

Wait for writing to finish, then safely eject the drive. Ignore any prompts to format it.

**[Install TillyOS →](docs/INSTALL.md)**

## Frequently asked questions

<details>
<summary>Do I need to change my firmware?</summary>

No. Use the original firmware in Developer Mode, which reduces ChromeOS verified-boot protections.

</details>

<details>
<summary>Can I return to ChromeOS?</summary>

Yes, with a [ChromeOS recovery drive](https://support.google.com/chromebook/answer/1080595). Recovery erases the internal drive.

</details>

<details>
<summary>How do I update TillyOS?</summary>

Use your desktop's software updater. You don't need to reinstall.

</details>

[More questions →](docs/FAQ.md)

## Need help?

[Installation help](docs/INSTALL.md#need-help) · [Ask a question](https://github.com/macg4dave/TillyOS/discussions) · [Report a bug](https://github.com/macg4dave/TillyOS/issues/new?template=bug-report.yml) · [Suggest a feature](https://github.com/macg4dave/TillyOS/issues/new?template=feature-request.yml)

## Reporting problems

Include your TillyOS version, hardware codename and what went wrong. [Check existing issues](https://github.com/macg4dave/TillyOS/issues?q=is%3Aissue) first.

| Where | What to include |
| --- | --- |
| Installer | Latest `boot-N` folder from the USB's `TILLYOSLOG` volume |
| Desktop | `tillyos hardware report > tillyos-report.json` |
| System logs | `journalctl -b > journal.txt` or `journalctl -b -1` for the previous boot |
| Installer logs after installation | `/var/log/installer/syslog` |

Remove personal information before sharing logs. [Report security issues privately](https://github.com/macg4dave/TillyOS/security/advisories/new).

[Share a hardware test](https://github.com/macg4dave/TillyOS/issues/new?template=hardware-report.yml) · [More support](.github/SUPPORT.md)

## Developers and contributors

[Contributing](CONTRIBUTING.md) · [Development](docs/DEVELOPMENT.md) · [Installer internals](docs/DEBIAN-INSTALLER.md) · [Rust](docs/RUST.md) · [Testing](TESTING.md)

[Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Project board](https://github.com/users/macg4dave/projects/2) · [Release process](docs/RELEASING.md) · [Design](images/STYLE-GUIDE.md)

[Code of conduct](.github/CODE_OF_CONDUCT.md) · [Security](.github/SECURITY.md)

## Licence and credits

Built on the [Velvet OS imagebuilder](https://github.com/velvet-os/imagebuilder), under [GPLv3](LICENSE.md). Third-party components retain their own licences.

<p align="center"><img src="images/mascot/together/sitting.png" alt="Ruby and Dusty, the TillyOS mascots" width="180"></p>
<p align="center"><a href="https://github.com/macg4dave/TillyOS/discussions">Join the community</a> · <a href="https://github.com/macg4dave/TillyOS">Star TillyOS on GitHub</a></p>
