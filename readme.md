# TillyOS

TillyOS provides Debian 13 ARM64 installation support for the Lenovo IdeaPad Slim 3 Chromebook
14M868 (82XJ), Magneton / Corsola / MediaTek MT8186, with original Depthcharge
firmware. This is the only supported downstream device.

We are migrating the inherited Velvet OS image builder toward the official Debian
Installer and standard Debian packages. The intended installer lets you configure
your own account and a standard Debian desktop; GNOME/Wayland is preferred subject
to hardware measurements, with XFCE optional where practical.

**Migration in progress:** `make build` produces the legacy
preconfigured image. `make installer-build OUTPUT=build/images/tillyos-installer`
in the Debian development container adapts the official text Debian Installer
into a separate candidate with firmware and audio/media safety restrictions.
It is not yet a verified Magneton installation path. The legacy image has a predefined
account; it does not meet the new credential requirements. The owner reports
successful external boot and internal eMMC installation. Installer reliability,
recovery, updates and individual hardware features still need validation.
Keep speakers disabled. Do not reinstall a working system to test isolated fixes.

- [Official Debian Installer prototype](docs/DEBIAN-INSTALLER.md)
- [Roadmap and acceptance gates](ROADMAP.md)
- [Development rules](AGENTS.md)
- [Local Docker/VM and native ARM64 Actions builds](docs/DEVELOPMENT.md)
- [Testing](TESTING.md), [handoff](HANDOFF.md) and [hardware evidence](HARDWARE.md)
- [Existing installation and recovery procedure](docs/MAGNETON-INSTALL.md)
- [Legacy candidate with manifests and checksums](docs/CANDIDATE-2026-12-01.md)

Run `make test` for safe local checks. Privileged image construction belongs only
in a disposable VM with no physical host disks exposed. No generic ARM64 ISO,
GRUB or UEFI boot compatibility is implied.

## Repository layout

- `scripts/` and `files/`: retained Debian 13 Magneton baseline builder and rootfs layers.
- `systems/chromebook_corsola/`: Magneton kernel/installer pins, boot configuration and audio safety policy.
- `tools/`, `tests/`, `docker/`: shared development, validation and isolated VM infrastructure.
- `docs/`: installer migration, recovery procedures and historical build evidence.

Internal `magneton-*` command names, artifact names and container tags remain
stable for the existing device and local caches. The new project name does not
change Debian's identity or replace its package ecosystem.

## Origin and licensing

Repository: [macg4dave/TillyOS](https://github.com/macg4dave/TillyOS).

Derived from [Velvet OS imagebuilder](https://github.com/velvet-os/imagebuilder).
Retain [licensing and attribution](LICENSE.md). The unchanged `main` branch and
upstream repository preserve the original multi-device project and documentation.
`magneton-testing` holds migration experiments; `magneton` holds reviewed changes.
Velvet OS is a technical reference; downstream does not promise its other targets.
