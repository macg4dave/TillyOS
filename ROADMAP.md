# TillyOS roadmap

Success: boot installation media on Lenovo IdeaPad Slim 3 Chromebook 14M868
(82XJ, Magneton, Corsola/MT8186), install ordinary Debian 13 ARM64 through a familiar
installer, create a personal account and reboot into a functioning system using
original Depthcharge firmware. Standard Debian owns the OS and desktop; this
project supplies the missing hardware and boot integration.

## Where the work is tracked

Open work is tracked in GitHub, not in this file:

- **[TillyOS Roadmap project](https://github.com/macg4dave/TillyOS/projects)**:
  every open issue on one board, by status.
- **Milestones:** [0.5.x beta fixes](https://github.com/macg4dave/TillyOS/milestone/1)
  (needed for the beta and its next image) and
  [1.0.0](https://github.com/macg4dave/TillyOS/milestone/2) (release gates for
  the first stable release).
- **Labels:** `area: …` for the subsystem, `bug` / `enhancement` for the type,
  `upstream` for work that belongs in Debian or Linux, and `beta-feedback` for
  tester reports.

This file keeps the plan and the decisions. Issues hold what is left to do,
and test results go in issue comments. [HARDWARE.md](HARDWARE.md) summarises
the current state of each component.

## Releases

| Release | Status | Goal |
| --- | --- | --- |
| 0.5.0 | Beta (live testing), 2026-12-05 | First public image. Collect hardware test reports and installer logs from testers. |
| 0.5.x | Planned | Fixes from beta feedback, through APT updates, and new images when the installer needs them. |
| 1.0.0 | Planned | Every issue in the [1.0.0 milestone](https://github.com/macg4dave/TillyOS/milestone/2) closed: a fresh physical installation, kernel update and fallback, suspend, audio and medium protection verified on Magneton. First stable release, without the `TILLYOSLOG` volume or installer SSH. |

## Stages

| Stage | Work | State |
| --- | --- | --- |
| 1 | Remove unrelated boards, the Velvet-based image builder and Velvet kernel/tools/repositories | Done |
| 2 | Prototype the official Debian Installer with Debian's ChromeOS components; compare live-build and Calamares | Done: Debian Installer chosen ([reuse decision](docs/DEBIAN-INSTALLER.md#reuse-decision-and-sources)) |
| 3 | Standard Debian installation and personal account: no default credentials or autologin | Done; sudo policy check in [#29](https://github.com/macg4dave/TillyOS/issues/29) |
| 4 | Integrate the required kernel, DTBs, firmware and Depthcharge boot, with only necessary overrides | Done: pinned 7.3.4 kernel, DKMS fixes, signed FIT |
| 5 | Build bootable installation media locally and in native ARM64 Actions, with pinned inputs, manifests and SHA256 | Done: released as 0.5.0 |
| 6 | Validate on disposable virtual disks: guided install, failure paths, medium unchanged | Done in emulation (native ARM64 run 46978570363) |
| 7 | Test the installer on a physical Magneton | Open: [#8](https://github.com/macg4dave/TillyOS/issues/8), [#9](https://github.com/macg4dave/TillyOS/issues/9), [#10](https://github.com/macg4dave/TillyOS/issues/10), [#19](https://github.com/macg4dave/TillyOS/issues/19) |
| 8 | Resolve hardware and OS integration | Open: suspend [#12](https://github.com/macg4dave/TillyOS/issues/12), audio [#13](https://github.com/macg4dave/TillyOS/issues/13) [#14](https://github.com/macg4dave/TillyOS/issues/14) [#15](https://github.com/macg4dave/TillyOS/issues/15), network [#16](https://github.com/macg4dave/TillyOS/issues/16) [#17](https://github.com/macg4dave/TillyOS/issues/17) [#18](https://github.com/macg4dave/TillyOS/issues/18), display [#21](https://github.com/macg4dave/TillyOS/issues/21) [#22](https://github.com/macg4dave/TillyOS/issues/22), power [#20](https://github.com/macg4dave/TillyOS/issues/20) [#30](https://github.com/macg4dave/TillyOS/issues/30) |
| 9 | Reliable kernel updates and recovery on the device | Open: [#11](https://github.com/macg4dave/TillyOS/issues/11) |
| 10 | Maintainable installation images and releases | Done: `tillyos release`, see [RELEASING.md](docs/RELEASING.md) |

## Principles

- Prefer upstream Debian solutions. Fix hardware in the package that owns the
  subsystem, and report fixes upstream (issues labelled `upstream`).
- No firmware replacement. Changes to write-protected firmware settings stay
  an owner decision, outside installer automation.
- Physical tests on the owner's Chromebook need explicit approval, a recovery
  path and a recorded result.
- Rust is the primary language and code moves to Rust when it next needs a
  functional change ([RUST.md](docs/RUST.md)); this is a standing rule, not a
  scheduled stage.
