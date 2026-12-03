<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/logos/tillyos-dark.svg">
  <img src="images/logos/tillyos-light.svg" alt="TillyOS" width="320">
</picture>

# TillyOS

TillyOS provides a Debian 13 ARM64 installer and hardware integration for the
Lenovo IdeaPad Slim 3 Chromebook 14M868. Its aim is to make installing and
running ordinary Debian on that Chromebook as straightforward as on a
conventional PC.

The project uses standard Debian packages and tools wherever possible, with additional work focused on the firmware, drivers and boot process required by the hardware.

## What we're working towards

- A standard Debian installer with user-selected accounts, passwords, language and system settings.
- Bootable installation images containing the firmware and drivers needed by supported devices.
- A clean Debian system using APT and the normal Debian repositories.
- Reliable hardware support without unnecessary custom software or services.
- Clear installation instructions for each supported device.

## Project status

TillyOS is in early development and currently supports one device: the
**Lenovo IdeaPad Slim 3 Chromebook 14M868 (82XJ)** — board Magneton,
Corsola / MediaTek MT8186, ARM64 — booting with its original Depthcharge firmware.

The installer is the official Debian 13 Debian Installer (graphical, falling
back to text mode) with a small Magneton overlay: Debian's MediaTek firmware, ChromeOS kernel partitioning
(`partman-cros`), Debian's `depthcharge-tools` for signed kernels and updates,
protection of the installation medium and the MT8186 audio UCM profile.
An earlier 7.3.4 diagnostic image with the Wi-Fi reset driver reached the Debian
mirror over Wi-Fi on Magneton. The test Chromebook subsequently booted into
GNOME Wayland from its internal Debian installation. Fresh installation with the
latest overlay, installation to a spare external disk and physical kernel
rollback still need testing. See [the installer documentation](docs/DEBIAN-INSTALLER.md),
the [roadmap](ROADMAP.md) and [hardware status](HARDWARE.md). Back up your data
before testing anything that modifies internal storage, firmware or boot settings.

## Screenshots

The following screenshots show standard Debian 13 with GNOME. They are temporary references, not screenshots of a TillyOS build or a commitment to a particular desktop environment.

| Desktop | Activities overview |
| --- | --- |
| ![Debian 13 desktop](https://upload.wikimedia.org/wikipedia/commons/e/e9/Debian_13.0.0_GNOME_default_desktop_-_English.png) | ![Debian 13 GNOME overview](https://upload.wikimedia.org/wikipedia/commons/8/8d/Debian_13.0.0_GNOME_Overview_-_English.png) |

[Image credits and licensing](images/screenshots/README.md)

## Repository layout

| Directory | Contents |
| --- | --- |
| [systems/chromebook_corsola/](systems/chromebook_corsola/) | Magneton installer pins and Debian Installer overlay |
| [crates/](crates/) | Rust installer construction, validation, diagnostics and emulated tests |
| [debian/](debian/) | Standard Debian packaging: `tillyos-tools`, `tillyos-settings`, `tillyos-branding`, `tillyos-wallpapers`, `tillyos-plymouth-theme` and `tillyos-archive` |
| [shellmate/](shellmate/) | Debian packaging for [ShellMate](docs/SHELLMATE.md), built from each new upstream release and installed by default |
| [apps/](apps/) | Optional application collections: Debian metapackages, vendor repository packages and the signed APT archive ([Application collections](docs/APPS.md)) |
| [branding/](branding/) | Branding package configuration and wallpaper list ([Branding](docs/BRANDING.md)) |
| [tools/](tools/) | Artifact download and repository-check entry points |
| [tests/](tests/) | Offline artifact download and branding package tests |
| [docker/](docker/) | Development and VM tool containers |
| [docs/](docs/) | Installer, development and recovery documentation |
| [images/](images/) | Logos, icons, mascots, wallpapers and other artwork |
| [themes/](themes/) | Light and dark wallpaper collection |

On Debian 13 ARM64, use `make build` for the native CLI and `make test` for the
safe checks. Docker supports ARM64 and x86-64 development hosts, including
installer media construction and emulated tests. See [Development](docs/DEVELOPMENT.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the development and testing process.

Hardware testing, driver fixes, installer improvements and clear documentation are welcome. Please include the Chromebook model, board codename and relevant logs when reporting a hardware issue. GitHub Issues must be enabled before reports can be submitted here.

Keep changes focused and use existing Debian tools where they meet the requirements. Avoid adding new dependencies or maintaining custom replacements without a clear reason.

For visual changes, see the [TillyOS style guide](images/STYLE-GUIDE.md).

Release preparation is documented in [docs/RELEASING.md](docs/RELEASING.md).

## Licence and credits

The inherited image-building code is derived from the [Velvet OS imagebuilder project](https://github.com/velvet-os/imagebuilder), distributed under the GNU General Public License version 3. TillyOS retains the original licence and applicable copyright notices, with thanks to the original contributors.

See [LICENSE.md](LICENSE.md) for the full licence. Individual third-party components, including firmware, may have their own licensing terms.
