# Frequently asked questions

[Home](../readme.md) · [Downloads](DOWNLOAD.md) · [What's new](WHATS-NEW.md) · [Compatibility](DEVICES.md) · [Features](FEATURES.md) · [FAQ](FAQ.md)


<details>
<summary>Can I install TillyOS on any Chromebook?</summary>

No. Magneton is the current beta target. Check your hardware ID in the [compatibility guide](DEVICES.md).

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

<details>
<summary>Which desktop can I choose?</summary>

GNOME, Xfce or KDE Plasma. You can choose during installation.

</details>

<details>
<summary>Can I run normal Linux applications?</summary>

Yes, if they are available for ARM64 and compatible with the hardware. Not every x86 application has an ARM64 build. See [application collections](APPS.md).

</details>

<details>
<summary>Do I need to reinstall for updates?</summary>

Normally no. Use your desktop updater or APT for Debian and TillyOS package updates.

</details>

<details>
<summary>Can I return to ChromeOS?</summary>

Yes, using [Google's recovery procedure](https://support.google.com/chromebook/answer/1080595). Recovery erases internal storage.

</details>

<details>
<summary>Where can I get help or report problems?</summary>

Use [Discussions](https://github.com/macg4dave/TillyOS/discussions) for questions and [issue forms](https://github.com/macg4dave/TillyOS/issues/new/choose) for bugs and hardware tests.

</details>

<details>
<summary>Why is there no installer in the release assets?</summary>

Only use a published release with the complete installer assets and checksums. A source archive cannot be used as an installation image. See [downloads](DOWNLOAD.md).

</details>
