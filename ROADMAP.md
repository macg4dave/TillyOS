# TillyOS roadmap

Success: boot installation media on Lenovo IdeaPad Slim 3 Chromebook 14M868
(82XJ, Magneton, Corsola/MT8186), install ordinary Debian 13 ARM64 through a familiar
installer, create a personal account and reboot into a functioning system using
original Depthcharge firmware. Standard Debian owns the OS and desktop; this
project supplies the missing hardware and boot integration.

The owner reports external and internal boot of the existing image. Preserve that
working installation. It is a legacy preconfigured image, not the new installer.
Exact historical build evidence remains in [HANDOFF.md](HANDOFF.md),
[the candidate record](docs/CANDIDATE-2026-12-01.md) and
[HARDWARE.md](HARDWARE.md). Do not infer unmeasured hardware functionality.

| Stage | Work | Exit evidence |
| --- | --- | --- |
| 1 | Audit dependencies; remove unrelated boards, architectures, releases, tiny variants and customisations in coherent changes | Magneton-only input policy, retained shared dependency map, safe gate passes; baseline and candidate VM builds compared |
| 2 | Prototype official Debian Installer with Debian ChromeOS components; compare existing Chromebook solutions, live-build and Calamares | Reproducible installer kernel/initrd/DTB packaging; display, keyboard, storage and network access demonstrated; no replacement account wizard |
| 3 | Standard Debian installation and personal account | d-i locale, keyboard, network, hostname, name, username, password, timezone, disk and task selection; no default credentials or autologin |
| 4 | Integrate required kernel, DTBs, firmware and Depthcharge boot | Only necessary overrides; kernel/module ABI matched; signed images fit slots; unique root identity; safe audio defaults |
| 5 | Build bootable installation media with existing Docker/VM and native ARM64 Actions | Downloadable media, pinned inputs where available, manifest and SHA256; no generated images tracked |
| 6 | Validate on disposable virtual disks | Guided install, cancellation, invalid/busy targets and failure paths; GPT/kernel/root checks; baseline comparison; no real disks exposed |
| 7 | Test installer on physical Magneton | Verified identity, backup/recovery and exact-target approval; external installer boot, explicit disk confirmation, successful install and cold boots |
| 8 | Resolve hardware and OS integration | Measured GNOME/Wayland performance; graphics/video/network/IPv6/keyring/account/suspend/power results; speakers stay disabled pending safe tests |
| 9 | Reliable kernel updates and recovery | Debian package lifecycle, initramfs hooks, known-good slot, failed-update rollback and recovery tested in VM and on device |
| 10 | Maintainable installation images | Repeatable local/native CI builds, published test status, manifests/hashes and recovery instructions; release only when authorised |

## Current migration state

- Project and repository are named TillyOS. Repository cleanup removes unrelated
  release/architecture layers, orphaned helpers and obsolete boot paths. The
  retained Debian 13 chroot command traces match the previous baseline; a full
  rebuilt image and hardware validation are separate gates. Safe CI passed;
  the native image attempt stopped at an open-device guard failure reproduced
  on both 927dea2 and the cleanup source. See HANDOFF.md; Tier 2 is incomplete.

- Existing infrastructure and image remain the recovery/build baseline.
- Debian supplies partman-cros and depthcharge-tools-installer; investigate their
  exact Magneton detection, recipes and kernel-update behaviour before custom code.
- Official Debian Depthcharge image acquired via the existing image manager;
  signed kernel/three Magneton DTBs verified and generic QEMU d-i main menu reached.
  See [prototype evidence and remaining gates](docs/DEBIAN-INSTALLER.md).
- No d-i Magneton boot or installation has been verified. Tier 2 image/installer
  checks and Tier 3 physical checks remain required for activation.
- A separate file-only d-i adapter, native ARM64 candidate workflow and independent
  media validator now implement the next construction stage. They add pinned
  MediaTek firmware, existing audio restrictions, a standard partman ChromeOS
  recipe and boot-medium protection without account/disk confirmation preseeds.
  Execution evidence belongs in HANDOFF.md; kernel-update/rollback and complete
  installation tests remain acceptance gates, not completed roadmap items.
- Legacy hardcoded account creation, broad firmware/package selection and desktop
  overrides still require migration. Existing keyring/account/IPv6 symptoms need
  exact diagnostics; do not claim a root cause from configuration inspection alone.

Track implementation and next actions in HANDOFF.md; put physical observations in
HARDWARE.md. A passed static gate is not an image build or hardware validation.
