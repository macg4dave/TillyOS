# Rust development standards and migration map

Rust is TillyOS's primary language. This document holds the
detailed standards, the planned workspace layout and the audit of existing code.
Migration is incremental and driven by real work. It is not a separate rewrite
project.

## When code moves to Rust

A component moves to Rust when it needs a **functional change**: new behaviour,
a bug fix or changed inputs/outputs. Typos, comments and documentation-only
edits do not trigger a migration. Do not migrate working code only to increase
the amount of Rust in the repository.

Migration steps (a migration is incomplete while the old implementation is
active or referenced):

1. Read the existing implementation, its callers, tests and known defects.
2. Write down the intended behaviour, including failure behaviour.
3. Reuse code already in the workspace; extend a crate rather than add one.
4. Implement the replacement and port the existing tests, including failure paths.
5. Verify it in the environment where it runs (development container, native
   ARM64 CI, installer or device as applicable).
6. Update every caller: Makefile, workflows, Dockerfile, docs and tests.
7. Delete the old implementation in the same change. Never keep parallel versions.
8. Run the applicable gates in [TESTING.md](../TESTING.md).

If a change has to land urgently and the migration would hold it up, say so in
the change description. The owner decides; do not quietly extend legacy code.

## Language boundaries

- **Rust:** all TillyOS-owned tools, build orchestration, installation logic,
  validation, diagnostics, automation and test utilities.
- **Shell (POSIX sh or Bash):** only small integration points whose format is
  set by another system: Debian Installer hooks (`partman/init.d`,
  `post-base-installer.d`, `finish-install.d`), systemd/initramfs/kernel hooks,
  Dockerfile `RUN` steps, CI steps that install packages, and minimal entry
  points. No complex validation, state handling or business logic. A shell
  script that grows beyond that moves to Rust.
- **Desktop integration:** where a desktop only accepts its own language, use
  the language that fits that desktop best: a GNOME Shell extension (top-bar
  indicators, Quick Settings toggles) in GJS JavaScript; a KDE Plasma widget or
  System Tray entry in QML with JavaScript; KDE System Settings modules in
  whatever that version of Plasma requires. Follow the desktop's own
  conventions (GNOME HIG, KDE HIG) and target the desktop versions Debian
  ships. Keep this code thin: it shows state and calls a TillyOS Rust binary
  (for example `tillyos-settings`) for everything else. Logic, validation and
  anything that runs as root stay in Rust. Ship it in the Debian package of
  the Rust program it fronts.
- **Python:** not used for TillyOS-owned code, including tests and committed
  throwaway utilities. Debian or third-party software that uses Python
  internally is fine.
- **No wrappers:** do not wrap a Rust binary in a shell script unless an
  external system requires a script at that path.
- **Use existing tools:** coordinate APT, dpkg, d-i, `cgpt`, `vbutil_kernel`,
  `mkimage`/`dumpimage`, `cpio`, e2fsprogs and QEMU rather than reimplementing
  them. Rust validates their inputs and outputs and reports their failures.

## Workspace layout (target)

One Cargo workspace at the repository root (created 2026-12-02):

```text
Cargo.toml            workspace, shared lints and profiles
Cargo.lock            committed
crates/tillyos/       library: typed config/locks, GPT, FIT/newc reading,
                      checksums, downloads, process execution and errors
crates/tillyos-cli/   `tillyos` host tool: subcommands such as
                      installer acquire|build|validate, image download|decompress|list,
                      test install|target|update, repo check
crates/tillyos-settings/ TillyOS Settings: Slint GUI for Chromebook
                      hardware settings (see SLINT.md)
crates/tillyos-software/ TillyOS Software Centre: Slint GUI and root-side
                      installer and remover for the application catalogue
```

Add a separate binary crate only for a different deployment target, for
example a device-side diagnostics tool packaged as a Debian package. Do not
create a crate or binary per operation.

## Code standards

- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass.
- Library errors are typed (an `enum`, or `thiserror` if justified). The binary
  adds context and prints a clear message with a non-zero exit status. No
  `unwrap`/`expect` on external input or I/O outside tests.
- Parse external data (lock files, GPT headers, cpio, command output) into typed
  structures with checked arithmetic and explicit bounds checks.
- No silent fallbacks, ignored exit statuses, blind retries or sleeps.
  External commands go through one helper that checks status and keeps stderr.
- Own temporary files and directories (RAII). Publish outputs atomically, so a
  failed run never leaves something that looks like a finished artifact.
- `unsafe` only with a written justification and a test; prefer none.
- Small modules with one responsibility; no speculative traits or abstractions.
- Few dependencies: maintained, licence-compatible crates (record why each is
  needed). Prefer the standard library and Debian-packaged tools.
- Must build and test natively on ARM64, the target. x86-64 is a supported
  development host but not a required gate; do not run x86-64 builds or tests
  from an ARM64 machine.
- All existing storage, firmware, installation and audio safety rules apply
  unchanged.

## Dependencies

| Crate | Why |
| --- | --- |
| `serde`, `serde_json` | Typed lock files and JSON reports |
| `toml` | The application catalogue, `apps/catalogue.toml`, which people edit by hand |
| `zbus` | D-Bus: desktop services in TillyOS Settings, and the desktop's light or dark style (XDG settings portal) in Software Centre |
| `blocking` | Not called: holds `zbus`'s thread pool at 1.6, because 1.7.0 leaves an idle thread waking twice a second |
| `sha2` | SHA-256 for pins, checksums and reports |
| `crc32fast` | GPT header/table and FIT `crc32` hash verification |
| `i-slint-common` | Not called: enables Slint's `fontconfig-dlopen`, so TillyOS Settings loads fontconfig at run time and builds without `libfontconfig-dev` |
| `rustix` | Linux file locking across firmware reads, writes and read-back in TillyOS Settings |
| `zip` | Read GitHub Actions ZIP artifacts and verify entry CRCs on Windows and Linux |
| `pulldown-cmark`, `percent-encoding` | Parse Markdown links and decode URL paths in repository checks |
| `roxmltree` | Validate the XML and namespace of SVG artwork |

The FDT/FIT and newc readers are small and specific, so they are implemented in
`crates/tillyos` with tests; downloads, compression, cpio, vboot and GPT
creation use established Debian tools.

## Build, CI and packaging

- Toolchain: Debian trixie's Rust 1.96 from `rustc-web`, `cargo-web`,
  `rust-web-clippy` and `rustfmt-web` in the development container
  (`tools/build-packages.txt`). Debian 13 keeps these packages current with
  security support so that newer Rust code builds on stable. Its plain `rustc`
  (1.85) is too old for current Slint and `zip`. `rust-version` in the workspace
  matches the `rustc-web` version: raise both together when Debian updates
  `rustc-web`, then run `cargo update` to take the newest compatible releases.
- Dependencies stay on their latest stable releases that build with that
  `rust-version`. The [Security checks](../.github/workflows/security.yml)
  workflow fails on RustSec advisories in `Cargo.lock`, also weekly.
- CI: `make test` (including `make rust-check`) runs in that container on x86-64
  and the native `ubuntu-24.04-arm` runner, caching `build/cargo/{registry,git}`
  and `build/target` keyed on `Cargo.lock`.
- Tools that run on the Chromebook are shipped as normal Debian packages
  (debhelper with `dh-cargo`, or `cargo-deb` if justified), so they can be
  updated through APT without rebuilding the installer.

## Migrated

The backports kernel change extends the existing Rust builder with signed-index
udeb pinning (`pin.rs`), initrd kernel replacement (`initrd.rs`) and a newc writer
that preserves device-node headers. It uses Debian's `depthchargectl build`
rather than a second FIT/signing implementation. The small post-base-installer
APT hook stays shell because Debian Installer dictates that integration format.

| Date | Replaced | Rust |
| --- | --- | --- |
| 2026-12-02 | `tests/installer-smoke.sh` | `tillyos test smoke`; triggered by adding diagnostic virtual-USB FAT readback, fresh-log and source-preservation checks. Both variants reuse the existing QEMU runner |
| 2026-12-02 | `tools/magneton-doctor.sh`, `tools/board-functions.sh`, `tests/doctor-smoke.sh`, `tests/board-check.sh` | `tillyos hardware report` and Rust fixture/CLI tests; triggered by the missing SDIO driver/ID/RFKill diagnostics. `tillyos-tools` uses standard Debian packaging; one shared board list remains |
| 2026-12-02 | `tests/installer-install.sh`, `tests/installer-update.sh` | `tillyos test install`, `tillyos test kernel-update`. Triggered by deriving the QEMU command line from the signed one and running `bless` |
| 2026-12-02 | Legacy installer builder, validator, kernel inspection, d-i acquisition and their tests | `tillyos installer acquire/build/validate/inspect-target`; 31 tests. Triggered by the `console=tty0` fix |
| 2026-12-03 | Image catalogue, candidate downloader, reports retrieval and their Python/PowerShell tests | `tillyos image download/list/validate/decompress` and offline Rust tests on Windows and Debian |
| 2026-12-03 | Repository validator and shell check scripts | `tillyos repo check` checks Markdown links, SVG artwork, required files and shell syntax |
| 2026-12-04 | `tools/test-image.sh`, `tools/release.sh`, `tests/test-image-test.sh` | `tillyos dev test-image` and `tillyos release`, run on the host (Windows or Linux) with live Docker output and the engine heartbeat. Triggered by moving Debian downloads to `build/downloads` and keeping only the newest test image. Tests use a fake Docker; image splitting, version and changelog checks are unit-tested |
| 2026-12-04 | `kernel/Test-MagnetonCandidate.ps1`, `kernel/Set-MagnetonVerdict.ps1`, `kernel/magneton-audio-check.py` | `tillyos magneton test`, `tillyos magneton verdict` and `tillyos magneton audio-check`. The host verifies and transfers the candidate and a Linux ARM64 CLI to the test device. |
| 2026-12-04 | Magneton device test, kernel staging and checks, package and archive builders, application CLI, and four package regression scripts | The uploaded ARM64 CLI runs the device checks. `tillyos package` builds, signs and tests packages. The architecture-specific `tillyos-apps-common` package ships the Rust `tillyos-apps` executable at its existing path. |

`tillyos repo check` rejects the retired release and test scripts if they are
restored to the checkout.

## Audit of remaining code

Original audit (2026-12-01): about 1,970 lines of TillyOS-owned code, no Rust.
Rows below are what remains.

| Component | Lines | Language | Classification | Future Rust home |
| --- | --- | --- | --- | --- |
| d-i overlay hooks (`01tillyos-media.sh`, `31tillyos-media-hide.sh`, `05tillyos-firmware.sh`, `06tillyos-depthcharge.sh`, `08tillyos-audio.sh`, `S12tillyos-log`) and their shared `usr/lib/tillyos/medium.sh` | ~110 | POSIX sh | **Keep**: Debian Installer integration format | Stay shell; keep them minimal |
| `usr/lib/tillyos/diagnostic-volume.sh` (diagnostic media only) | ~45 | POSIX sh | Mounts the log volume and supervises snapshots | The installer copies the static ARM64 snapshot writer from `tillyos-tools` into the initrd |
| `Makefile`, `docker/Dockerfile` | — | Shell/Make | Keep as entry points | Keep them minimal |

The d-i installer environment has no Python. The overlay hooks therefore stay
POSIX sh and must not grow logic that belongs in a tool.
