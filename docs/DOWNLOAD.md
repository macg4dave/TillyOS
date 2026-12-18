# Download TillyOS

[Home](../readme.md) · [Downloads](DOWNLOAD.md) · [What's new](WHATS-NEW.md) · [Compatibility](DEVICES.md) · [Features](FEATURES.md) · [FAQ](FAQ.md)

## Releases

| Channel | Who it is for | Availability |
| --- | --- | --- |
| Stable (1.0 and later) | General use | [1.1.0](https://github.com/macg4dave/TillyOS/releases/latest) |
| Beta (`X.Y.Z-beta.N`) | Testing the next version | Check the published pre-releases |
| Development | Development builds | [Build instructions](DEVELOPMENT.md) |

**[Browse published releases](https://github.com/macg4dave/TillyOS/releases)** · [What's new](WHATS-NEW.md)

Download the installer (or all numbered parts) and checksums from Assets. Source ZIP and tar.gz archives are not installers.

## Installation image

| Device | Architecture | Image |
| --- | --- | --- |
| [Magneton (Corsola)](devices/MAGNETON.md) | ARM64 | `tillyos-X.Y.Z-magneton-dvd-arm64.img.zst` |

DVD refers to the offline package archive. Use a USB drive or SD card of 2 GB or larger that can hold the extracted image. Allow space for both compressed and extracted files.

## Files

| Asset | Purpose |
| --- | --- |
| `.img.zst` | Compressed installer |
| `.img.zst.partNN` | If supplied instead of a single image, download every part and join in numerical order using the release instructions |
| `SHA256SUMS` | Checksums for the downloaded and extracted image |
| `SHA256SUMS.gpg` | Stable releases: OpenPGP signature of `SHA256SUMS` ([how to check it](RELEASING.md#release-signing-key)) |
| `tillyos-release-signing-key.asc` | Stable releases: the public key that made the signature |
| Build report and source JSON | Build information; optional |

Use the [installation guide](INSTALL.md#3-download-tillyos) for extraction and checksum verification.

> [!WARNING]
> Installation to internal storage erases ChromeOS. Back up your files and prepare ChromeOS recovery media first. Read the limitations and security notices for your exact release.

To update an existing installation, use your software updater or `sudo apt update` followed by `sudo apt upgrade`. Package fixes do not normally require reinstalling.
