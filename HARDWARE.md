# Hardware compatibility

TillyOS targets selected Chromebooks. There is not yet a verified public compatibility list.

| Device / board | Architecture | Installer | Hardware validation |
| --- | --- | --- | --- |
| Initial Chromebook target (to be documented) | Not recorded | Not verified | Not recorded |

The inherited [systems/](systems/) directory contains numerous device configurations. These are development material, not a list of supported TillyOS devices.

## Recording a test

Record model and board codename, CPU architecture, boot firmware/method, Debian and kernel versions, image commit and SHA256, installation medium and test date. Mark each item as Pass, Fail, Partial, Not tested or Not applicable:

- Installer boot, storage detection, partitioning and installed-system reboot.
- User creation, login, package updates and keyring.
- Display and graphics acceleration, keyboard, touchpad and touchscreen.
- Wi-Fi, Bluetooth, IPv4 and IPv6.
- Audio output, microphone and webcam.
- USB, charging, battery reporting, suspend and resume.
- Recovery or rollback procedure.

A successful boot alone does not establish full support. Do not publish a supported-device claim until its limitations and installation instructions are documented.
