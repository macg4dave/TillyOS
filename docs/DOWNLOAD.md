# Download TillyOS

[Home](../readme.md) · [Downloads](DOWNLOAD.md) · [What's new](WHATS-NEW.md) · [Compatibility](DEVICES.md) · [Features](FEATURES.md) · [FAQ](FAQ.md)


## Choose a release

| Channel | Who it is for | Availability |
| --- | --- | --- |
| Stable (1.0 and later) | People looking for a tested installation image | No stable release yet |
| Beta (0.x) | Testers willing to report problems | Check the published pre-releases |
| Development | Contributors building or testing source changes | [Build instructions](DEVELOPMENT.md) |

**[Browse published releases](https://github.com/macg4dave/TillyOS/releases)** · [What's new](WHATS-NEW.md)

A release is ready to download only when its installer image (or every numbered image part) and checksums are listed under Assets. Source code ZIP and tar.gz archives are not installers.

## Choose your image

| Device | Architecture | Image |
| --- | --- | --- |
| [Magneton (Corsola)](devices/MAGNETON.md) | ARM64 | `tillyos-X.Y.Z-magneton-dvd-arm64.img.zst` |

The DVD name refers to the offline package archive, not a physical DVD. Write the decompressed disk image to a USB drive or SD card of at least 16 GB. Check the actual download sizes on the release page and allow space for the compressed and extracted files.

## Which files do I need?

| Asset | Purpose |
| --- | --- |
| `.img.zst` | Compressed installer |
| `.img.zst.partNN` | If supplied instead of a single image, download every part and join in numerical order using the release instructions |
| `SHA256SUMS` | Verify the integrity of the downloaded and extracted image |
| Build report and source JSON | Build provenance and pinned sources; not required for installation |

Use the [installation guide](INSTALL.md#3-download-tillyos) for extraction and checksum verification.

> [!WARNING]
> Installation to internal storage erases ChromeOS. Back up your files and prepare ChromeOS recovery media first. Read the limitations and security notices for your exact release.

Already running TillyOS? Use your normal software updater or `sudo apt update` followed by `sudo apt upgrade`. Package fixes do not normally require reinstalling.
