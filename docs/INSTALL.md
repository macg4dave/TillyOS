# Install TillyOS

[Home](../readme.md) · [Downloads](DOWNLOAD.md) · [Compatibility](DEVICES.md) · [FAQ](FAQ.md) · [Get help](../.github/SUPPORT.md)

## Before you start

> [!WARNING]
> Enabling Developer Mode erases local ChromeOS data. Installing TillyOS on the internal drive erases ChromeOS and your files.

You’ll need:

- Your Chromebook and its charger.
- A USB stick, SD card or external SSD of **2 GB or larger**, with room for the extracted image.
- A separate [ChromeOS recovery drive](https://support.google.com/chromebook/answer/1080595).

Back up your files and check the [known issues](../CHANGELOG.md#known-issues) and [hardware status](../HARDWARE.md). Once downloaded, TillyOS installs without internet access.

## 1. Check your Chromebook

TillyOS supports **Magneton** Chromebooks only.

1. Open Chrome and go to `chrome://system`.
2. Press **Ctrl+F** and search for `HWID`.
3. Check that the hardware ID begins with **MAGNETON**. If it doesn’t, stop here.

[Check compatibility →](DEVICES.md)

<!-- SCREENSHOT: ../images/screenshots/hardware-id.png — ChromeOS system information showing the MAGNETON HWID, with unnecessary identifying information hidden. -->

## 2. Prepare your Chromebook

### Turn on Developer Mode

1. Shut down your Chromebook.
2. Hold **Esc** and **Refresh** (⟳), then press the power button.
3. At the recovery screen, press **Ctrl+D** or choose Developer Mode from the menu. Confirm when asked.
4. Wait for the reset to finish, then start ChromeOS and complete its setup until you can open Chrome.

<!-- SCREENSHOT: ../images/screenshots/developer-mode.png — photograph the actual Magneton recovery and Developer Mode confirmation screens. -->

Developer Mode reduces ChromeOS verified-boot protections. The startup warning is normal.

### Allow booting from a USB drive

In Chrome, press **Ctrl+Alt+T** to open the terminal. Enter each command separately:

```sh
shell
sudo crossystem dev_boot_usb=1
```

## 3. Download TillyOS

**[Download the latest release →](https://github.com/macg4dave/TillyOS/releases/latest)**

Under **Assets**, download the `.img.zst` and `SHA256SUMS` files. Extract the image using the [Windows, macOS or Linux instructions](../readme.md#create-your-installation-usb). For numbered parts, follow the release notes first.

### Verify the image

Open PowerShell or Terminal in your download folder. Use the command for your computer, replacing the filename if needed.

**Windows**

```powershell
Get-FileHash .\tillyos-1.1.0-magneton-dvd-arm64.img -Algorithm SHA256
```

**macOS**

```sh
shasum -a 256 tillyos-1.1.0-magneton-dvd-arm64.img
```

**Linux**

```sh
sha256sum tillyos-1.1.0-magneton-dvd-arm64.img
```

Compare the result with the matching `.img` entry in `SHA256SUMS` (ignore letter case). If it differs, don’t use the image; download it again.

For signed checksums, download `SHA256SUMS.gpg` and `tillyos-release-signing-key.asc` too. [Verify the release signature →](RELEASING.md#release-signing-key)

## 4. Make the installation USB

Follow the [USB instructions for your computer](../readme.md#create-your-installation-usb). If you’ve already extracted and verified the image, skip straight to writing it.

> [!WARNING]
> Writing the image erases the selected drive. Check its name and size before confirming.

<!-- SCREENSHOT: ../images/screenshots/rufus.png — Rufus with the correct raw image and example USB device selected, before START. -->

## 5. Start the installer

1. Switch off your Chromebook.
2. Connect the installation drive and power on.
3. At the Developer Mode screen, press **Ctrl+U**.
4. Wait for the language selection screen.

<!-- SCREENSHOT: ../images/screenshots/external-boot.png — actual Magneton Developer Mode screen showing the external boot option. -->
<!-- SCREENSHOT: ../images/screenshots/installer-language.png — real TillyOS installer language screen. -->

If the graphical installer doesn’t open, it may fall back to text mode. If the screen remains blank, see [Need help](#need-help).

## 6. Install TillyOS

1. Select your language, location and keyboard layout.
2. Choose a computer name, account, password and time zone.
3. At **Partition disks**, select the destination drive (usually the Chromebook’s internal storage). Check its name and size.
4. Choose guided partitioning and the **tillyos** recipe. Confirm only when you’re sure the correct disk is selected.
5. Wait for installation to finish. GNOME and Xfce install automatically.

<!-- SCREENSHOT: ../images/screenshots/installer-partitioning.png — guided partitioning showing the tillyos recipe and clearly identified target. -->

## After installation

Remove the installation drive when prompted and restart. Boot from the internal drive at the Developer Mode screen.

Choose GNOME or Xfce at login. Connect to the internet, run the software updater and install more apps, including KDE Plasma, from **Software Centre**.

Already running TillyOS? Use your software updater; you don’t need to reinstall. [Upgrading from 0.5.x](../CHANGELOG.md#upgrade-from-05x).

## Need help?

| Problem | What to try |
| --- | --- |
| USB won’t boot | Check Developer Mode, USB boot and the image checksum. |
| Rufus says Access is denied | Use standalone Rufus and close apps using the drive. [More help](DEBIAN-INSTALLER.md#write-the-image-windows-rufus). |
| No Wi-Fi | Connect in Settings or use a compatible USB Ethernet adapter. |
| Installer won’t open | Stop before changing disks. [Troubleshooting](DEBIAN-INSTALLER.md). |
| Return to ChromeOS | Use [Google’s recovery guide](https://support.google.com/chromebook/answer/1080595). This erases the internal drive. |

[Ask a question](https://github.com/macg4dave/TillyOS/discussions) · [Report a problem](../readme.md#reporting-problems)
