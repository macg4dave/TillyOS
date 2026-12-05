# Magneton · Corsola

[Home](../../readme.md) · [All devices](../DEVICES.md) · [Downloads](../DOWNLOAD.md) · [Installation](../INSTALL.md)

Magneton is the first TillyOS hardware target. It is part of the Corsola Chromebook platform.

| Specification | Details |
| --- | --- |
| Hardware ID prefix | MAGNETON |
| Platform family | Corsola |
| Processor | MediaTek MT8186 (ARM64) |
| Graphics | Mali-G52 |
| Tested model | Lenovo IdeaPad Slim 3 Chromebook 14M868 |
| Tested configuration | 8 GB RAM, 128 GB eMMC |

The tested model is an example, not a requirement to buy a particular brand. Confirm the codename on your own Chromebook.

## Before installing

- Verify that your HWID begins with MAGNETON.
- Prepare a separate ChromeOS recovery drive and a 16 GB or larger installation drive.
- Read the [current hardware status](../../HARDWARE.md) for graphics, Wi-Fi, sound, suspend, keyboard, touchpad and other components. That page is the authoritative test record.
- Check the release-specific limitations in the [changelog](../../CHANGELOG.md).

**[View Magneton downloads](../DOWNLOAD.md)** · **[Install TillyOS](../INSTALL.md)**

## Boot and recovery

Magneton uses the existing Depthcharge firmware. The installer boots from external media in Developer Mode; no replacement firmware is required. Developer Mode reduces verified-boot protections and enabling it erases local ChromeOS data. Installing to internal storage replaces ChromeOS.

Keep [ChromeOS recovery media](https://support.google.com/chromebook/answer/1080595) available.

## Help improve support

[Submit a hardware test](https://github.com/macg4dave/TillyOS/issues/new?template=hardware-report.yml) · [Report a bug](https://github.com/macg4dave/TillyOS/issues/new?template=bug-report.yml) · [Installer internals](../DEBIAN-INSTALLER.md)
