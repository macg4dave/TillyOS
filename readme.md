<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/logos/tillyos-dark.svg">
  <img src="images/logos/tillyos-light.svg" alt="TillyOS" width="320">
</picture>

# TillyOS

TillyOS is a Debian-based Linux distribution being developed for Chromebooks. The aim is to make installing and running native Linux on supported Chromebook hardware as straightforward as installing Debian on a conventional PC.

The project uses standard Debian packages and tools wherever possible, with additional work focused on the firmware, drivers and boot process required by the hardware.

## What we're working towards

- A standard Debian installer with user-selected accounts, passwords, language and system settings.
- Bootable installation images containing the firmware and drivers needed by supported devices.
- A clean Debian system using APT and the normal Debian repositories.
- Reliable hardware support without unnecessary custom software or services.
- Clear installation instructions for each supported device.

## Project status

TillyOS is in early development. The installer and hardware support are still being worked on.

The repository currently contains inherited image-building tools and device configurations. Their presence does not mean that those devices are supported or that their installation images have been tested under TillyOS.

Until a tested installer and device-specific instructions are published, treat the existing scripts and images as experimental. Back up your data before testing anything that modifies internal storage, firmware or boot settings.

See the [roadmap](ROADMAP.md) for development priorities and [hardware compatibility](HARDWARE.md) for verified device status.

## Screenshots

The following screenshots show standard Debian 13 with GNOME. They are temporary references, not screenshots of a TillyOS build or a commitment to a particular desktop environment.

| Desktop | Activities overview |
| --- | --- |
| ![Debian 13 desktop](https://upload.wikimedia.org/wikipedia/commons/e/e9/Debian_13.0.0_GNOME_default_desktop_-_English.png) | ![Debian 13 GNOME overview](https://upload.wikimedia.org/wikipedia/commons/8/8d/Debian_13.0.0_GNOME_Overview_-_English.png) |

[Image credits and licensing](images/screenshots/README.md)

## Repository layout

| Directory | Contents |
| --- | --- |
| [scripts/](scripts/) | Image-building and system preparation scripts |
| [systems/](systems/) | Hardware-specific configurations and build files |
| [files/](files/) | Files used during image creation |
| [images/](images/) | Logos, icons, wallpapers and other artwork |
| [archive/](archive/) | Archived project material |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the development and testing process, and [AGENTS.md](AGENTS.md) for coding-agent rules.

Hardware testing, driver fixes, installer improvements and clear documentation are welcome. Please include the Chromebook model, board codename and relevant logs when reporting a hardware issue. GitHub Issues must be enabled before reports can be submitted here.

Keep changes focused and use existing Debian tools where they meet the requirements. Avoid adding new dependencies or maintaining custom replacements without a clear reason.

For visual changes, see the [TillyOS style guide](images/STYLE-GUIDE.md).

Release preparation is documented in [docs/RELEASING.md](docs/RELEASING.md).

## Licence and credits

The inherited image-building code is derived from the [Velvet OS imagebuilder project](https://github.com/velvet-os/imagebuilder), distributed under the GNU General Public License version 3. TillyOS retains the original licence and applicable copyright notices, with thanks to the original contributors.

See [LICENSE.md](LICENSE.md) for the full licence. Individual third-party components, including firmware, may have their own licensing terms.
