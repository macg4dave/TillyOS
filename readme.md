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
  <a href="docs/DEVICES.md">Compatibility</a> ·
  <a href="docs/FEATURES.md">Features</a> ·
  <a href="#frequently-asked-questions">FAQ</a> ·
  <a href="#need-help">Support</a> ·
  <a href="#developers-and-contributors">Developers</a>
</p>
<p align="center">
  <a href="https://github.com/macg4dave/TillyOS/releases"><img alt="Release status: beta" src="https://img.shields.io/badge/status-beta-orange"></a>
  <a href="https://www.debian.org/"><img alt="Debian 13" src="https://img.shields.io/badge/Debian-13-A81D33?logo=debian&logoColor=white"></a>
  <img alt="ARM64" src="https://img.shields.io/badge/architecture-ARM64-555">
  <a href="https://github.com/macg4dave/TillyOS/actions/workflows/validate.yml"><img alt="Validation workflow" src="https://github.com/macg4dave/TillyOS/actions/workflows/validate.yml/badge.svg"></a>
  <a href="LICENSE.md"><img alt="GPLv3" src="https://img.shields.io/badge/licence-GPLv3-555"></a>
</p>

## This is a beta release

> [!IMPORTANT]
> TillyOS 0.5.0 is intended for live hardware testing, not as a stable replacement for your everyday operating system. Earlier test images have booted on Magneton; the exact beta image still needs full physical installation testing. Check [release availability](https://github.com/macg4dave/TillyOS/releases), [known issues](CHANGELOG.md#known-issues-in-050) and [hardware status](HARDWARE.md) before installing.

## What's new

**0.5.0 beta:** standard Debian Installer, offline desktop installation, Magneton hardware integration, TillyOS Settings and application collections.

[Explore release highlights →](docs/WHATS-NEW.md) · [Download options](docs/DOWNLOAD.md)

## What you get

<table>
<tr>
<td width="50%" valign="top">

**A proper Debian desktop**

Choose GNOME, Xfce or KDE Plasma. Install normal Debian software, use your own account and receive updates through APT.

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
| 2. Download | Visit [download options](docs/DOWNLOAD.md), read the notes and check that installer assets are available. |
| 3. Install | Follow the [step-by-step installation guide](docs/INSTALL.md) to enable Developer Mode, write a USB drive and start the installer. |

> [!WARNING]
> Enabling Developer Mode deletes local ChromeOS data. Installing TillyOS on the internal drive replaces ChromeOS and erases its contents. Beta installer SSH access uses a published password; install offline or on a trusted network. Read the full guide before proceeding.

**[Read the installation guide →](docs/INSTALL.md)**

## Frequently asked questions

<details>
<summary>Can I install TillyOS on any Chromebook?</summary>

No. Magneton is the current beta target. Check your hardware ID in the [compatibility guide](docs/DEVICES.md).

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
