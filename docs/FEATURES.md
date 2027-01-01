# Features

[Home](../readme.md) · [Downloads](DOWNLOAD.md) · [What's new](WHATS-NEW.md) · [Compatibility](DEVICES.md) · [Features](FEATURES.md) · [FAQ](FAQ.md)

## Desktop environments

GNOME and Xfce are included. Choose either at login, or add KDE Plasma in Software Centre. Standard Debian settings and repositories remain unchanged.

## TillyOS Settings

Configure the top row as media or function keys, use the Search key as Caps Lock and choose a light or dark desktop style. In GNOME, choose what a three-finger tap does, and swipe up with three fingers for the overview. [Automatic power mode](POWER.md) adjusts to what you’re doing. You can also choose Normal, Balanced or Extreme. Startup options depend on the firmware. See [hardware status](../HARDWARE.md).

## Application collections

Add apps in Software Centre after installation, or use APT.

| Collection | Examples |
| --- | --- |
| Internet | Firefox ESR, Thunderbird, Remmina |
| Media | VLC, GIMP, Inkscape, Audacity |
| Office | LibreOffice, Xournal++, KeePassXC |
| System tools | GParted, Flatpak, command-line utilities |
| Development | Rust, Git, Docker tooling, Debian packaging tools |
| Extra | Optional vendor repositories and Flathub applications, subject to ARM64 availability |

[Application collections](APPS.md)

## ShellMate

Bash helpers for system and network information, archive extraction and navigation. Included by default; can be disabled or removed.

[Using ShellMate](SHELLMATE.md) · [ShellMate project](https://github.com/macg4dave/ShellMate)

## Games

The TillyOS Game Pack: three small games for the keyboard and touchpad. Included by default; remove it with `sudo apt remove tillyos-games`.

[TillyOS Game Pack](https://github.com/macg4dave/TillyOS_Games)

## Wallpapers

| Light | Dark |
| --- | --- |
| ![TillyOS light wallpaper](../images/wallpapers/tillyos-light.svg) | ![TillyOS dark wallpaper](../images/wallpapers/tillyos-dark.svg) |

Abstract and Ruby and Dusty wallpapers. Your desktop preferences override the defaults.

[Branding and wallpapers](BRANDING.md)

## Hardware integration and updates

Firmware, kernel fixes, audio and keyboard configuration receive updates through APT. Installation works offline and uses the existing Chromebook firmware.

[Compatible devices](DEVICES.md) · [Current hardware test results](../HARDWARE.md) · [Installation guide](INSTALL.md)
