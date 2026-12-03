# Engineering handoff

Durable findings, verified results and next steps for the TillyOS Debian
Installer. `main` is the development branch.

## Repository state (2026-12-01)

- `magneton-testing` was merged into `main`; `main` now carries all TillyOS work
  and no longer tracks Velvet OS. The owner detaches the GitHub fork relationship
  in repository settings.
- The Velvet-based preconfigured image builder was removed at the owner's request:
  `scripts/`, `files/`, the Velvet kernel/tools/APT pins, legacy custom eMMC
  installer, local full-system VM build, upstream-comparison tooling and their
  tests/workflow/docs. The complete history and evidence of that builder (native
  candidate run 46697595596, upstream comparison 46706333118, loop-device guard
  blocker, owner's physical boot reports) remain at commit
  `459a857e54c2e49b8bad840e0e5432cd8e652a65` and in Git history. The owner's
  installed system and the previously downloaded image under ignored
  `build/images/github-46697595596/` are unaffected.
- Only licence attribution to Velvet OS remains (LICENSE.md, README).

## Durable installer findings

- Magneton microphone and GNOME Camera defaults (2026-12-03, ARM64
  worktree based on `b99cba3`): `make test` passed 110 Rust and 10
  artifact/image tests. WirePlumber 0.5.8 loaded the mic hook on an isolated
  PipeWire instance. A `wpexec` harness checked route scope, +19 dB gain,
  preservation of saved gain, mute and channel map. `desktop-file-validate`
  passed. The owner's existing Magneton install verified the equivalent
  settings and a new Camera recording. See [HARDWARE.md](HARDWARE.md).
- Installer verification for these defaults uses the isolated source snapshot
  `/tmp/tillyos-av-installer.88eSSR`. The dev container
  `tillyos-av-installer-build` builds `build/images/magneton-av` and logs to
  `build/installer.log` in that snapshot. On success the same job runs install
  and target inspection in `tillyos-av-installer-vm`, using Docker volume
  `tillyos-av-installer-88essr` and log `build/installer-vm.log`.
  The expected VM output is `/vm/install-1/reports`. Fresh physical
  installation and x86-64 verification remain pending.

- Package inventory and kernel pins (2026-12-02): Debian 13 ARM64
  `make test` on a clean `463265e` snapshot passed 88 Rust and 10
  artifact/image tests. The dpkg fixture reproduced the
  missing held-package result before `70c3409`. The lockfile replacement
  fixture checks that existing readers retain the previous contents and a
  failed rename leaves no staging directory. x86-64 and an isolated
  installer image build remain pending. The local account cannot access the
  Docker socket.
- Top-row F-keys (2026-12-02, worktree based on `7ab88b2`): on Debian 13 ARM64
  with kernel `7.3.4+deb13-arm64` and udev `257.13-1~deb13u1`, `make test`
  passed all 73 Rust and 10 artifact/image tests. ShellCheck and
  `udevadm verify` passed for the new hook and rule. An unprivileged
  `udevadm test` with the repository rule matched the live `cros_ec` keyboard
  and scheduled all ten mappings. The separate `cros_ec_buttons` device
  did not match. The standard trixie ARM64 udebs supply the udev keyboard
  builtin and BusyBox `/bin/grep`. x86-64, the isolated image build, emulated
  installation and physical console switching are pending. See [HARDWARE.md](HARDWARE.md).
- Reuse: Debian 13 publishes complete depthcharge netboot images whose FIT
  includes the three Magneton DTBs. Debian's partman-cros, depthcharge-tools-installer
  and depthcharge-tools provide ChromeOS partitioning, target boot packing and
  kernel updates. No frontend, partitioner or account code is maintained here.
- Kernel/module ABI: the current candidate keeps the pinned trixie d-i userland
  and replaces the 6.12 tree and udeb records with 28 pinned backports udebs
  for 7.3.4+deb13-arm64. See the 2026-12-02 backports record below; older
  successful installation records used 6.12.117+deb13-arm64.
- Original 6.12 hardware audit: every enabled Magneton DT node needed by the installer resolves
  to an initrd module or a built-in driver (details in docs/DEBIAN-INSTALLER.md).
- Debian base-installer 1.226 runs post-base hooks before installing the target
  kernel; partman-base 237 aborts initialization on a failing init hook. Both
  callers were read from Debian's sources and the overlay relies on them.
- blkid's `PARTUUID=` lookup is case-sensitive; Depthcharge's `kern_guid` may be
  uppercase. The medium guard lower-cases it (regression test exists).
- BLKROSET does not stop libparted listing the medium, and partman-cros then tries
  to change its flags and commit. The overlay drops the medium using partman's
  own CLOSE after 30parted. Kernel read-only protection remains as a second layer.
- Audio was blocked (`snd`, `snd_sof_mt8186`) until 2026-12-02, when the owner
  removed the block to fix defects rather than hide them. Without a UCM profile
  the MT8186 AFE routes stay off, so the reviewed upstream profile is installed.
- depthcharge-tools 0.6.2-2 (source reviewed): `write` avoids the booted slot,
  writes the other with tries=1/successful=0/highest priority; `bless` (service
  with ConditionKernelCommandLine=cros_secure) marks success after boot. This is
  the update/rollback mechanism; no custom flashing code is used.

## Verification record

- Branding compatibility (2026-12-03, `664a12525c613ad3358d004f34c5286400458515`
  plus the local GRUB fallback and lifecycle test changes): Windows Docker
  Desktop, disposable Debian 13 x86-64 containers. `make test` passed
  110 Rust and 10 artifact/image tests and checked 30 optional wallpaper
  files plus the default pair. ShellCheck passed for the package scripts.
  `dpkg-buildpackage --build=all --no-sign` built all three branding packages.
  The extended lifecycle suite reproduced the dangling GRUB link on
  `0.1.0~dev2` and passed 46 checks on `0.1.0~dev3`. A separate upgrade
  of all three packages preserved the manual desktop alternative and
  Plymouth selection, with clean `apt-get check` and `dpkg --audit`.
  [CI for the base commit](https://github.com/macg4dave/TillyOS/actions/runs/47041864555)
  passed on native ARM64 and x86-64. The local changes still need native
  ARM64 validation. No installer media or physical boot was tested for
  this change.
  The follow-up added Plasma's named wallpaper discovery path for the
  existing light/dark pack. A fresh build of all three branding packages
  passed 52 lifecycle checks in disposable Debian 13 x86-64, including
  desktop-base's Plasma wallpaper link and manual vendor-logo selection.
  A live Plasma session was not exercised.
- Graphical installer with text fallback (2026-12-03, branch `gui-installer`
  from `b99cba3`, uncommitted at time of test):
  - **Environment:** Debian 13 ARM64 on Magneton (kernel 7.3.4+deb13), the
    `magneton-dev` and `magneton-vm` containers; QEMU TCG `virt`, 4 vCPUs,
    2 GiB.
  - **Safe gate:** `make test` passed 96 + 16 + 3 Rust tests, the wallpaper
    check and the artifact/image tests. The new hook test failed with the
    fallback assignment removed.
  - **Builds:** standard graphical media `f2399e0c…` (zst `3e6b2dfb…`) and
    `--text` media `0043dc05…` passed `tillyos installer validate` (140 FIT
    hashes, 1,560 modules). The kernel body is 204,779,520 bytes (256 MiB slot).
    The two media have identical kernels and initrds; only the signed command
    line differs.
  - **Smoke:** `tillyos test smoke` passed for both media with the new
    150 s window, and for `--diagnostic` media `768167dc…` with the new
    240 s window; its log partition held `tillyos: installer frontend newt`
    in `dmesg.txt`. At the old 90 s window the smoke failed on this host for
    the known-good run 46978570363 image too. Measured time to the d-i
    menu: 97–99 s (baseline) and 124 s (graphical); the ramdisk grew from
    113 to 134 MiB.
  - **Frontends in QEMU** (virtio-gpu, `console=tty0` only, monitor screen
    dumps, kernel and initrd extracted from the media):
    - graphical media: the GTK "Select a language" screen;
    - `--text` media: newt on the framebuffer;
    - graphical initrd with a test-only `Xorg` that exits 1: newt;
    - the same with the TillyOS hook emptied: d-i respawns forever with
      `Gtk-WARNING: cannot open display: :0`.
    With a serial console, d-i chooses text, so the smoke and
    `tillyos test install` cover only the text path.
  - **Not run:** physical Magneton boot (Xorg on mediatek-drm, touchpad in
    X, Ctrl+Alt+F2/Alt+F5), `tillyos test install` with the new image (its
    console is serial, so text frontend), and the CI workflow.
  - **Audio:** Debian's graphical initrd includes `sound-modules`; TillyOS
    leaves it out (no installer audio drivers), see
    [DEBIAN-INSTALLER.md](docs/DEBIAN-INSTALLER.md#graphical-installer-and-text-fallback).
- Branding packages (2026-12-03, uncommitted on `main` after `47cdeaf`):
  - **Environment:** Debian 13.8 ARM64 on Magneton, kernel 7.3.4+deb13.
  - **Safe gate:** `make test` passed 92 + 15 + 3 Rust tests, 10
    artifact/image tests and the wallpaper list check (30 files plus the
    default pair).
  - **Package build:** `dpkg-buildpackage --build=all` in the
    `tools-package` container built `tillyos-branding`, `tillyos-wallpapers`
    (22.5 MB) and `tillyos-plymouth-theme`; lintian reported no tags.
  - **Lifecycle test:** `tests/branding-package-test.sh` passed 35 checks in a
    disposable native ARM64 Debian 13 container.
  - **Regressions caught during development:** the schema check rejects an
    invalid accent value, and the list check rejects an unlisted wallpaper.
    Removing the selected Plymouth theme falls back to the default theme, and
    the initramfs hook still succeeds.
  - **Not run:** physical display of the theme, GDM or Plymouth on Magneton;
    the installer does not install the packages yet.
- Download and GPT validation (2026-12-02, `9a5bce0` and `9d373a4`):
  Debian 13 ARM64 `make test` passed 91 Rust and 10 artifact/image tests
  with the existing local installer edits. The curl config and GPT backup
  table checksum regressions both failed before their respective fixes.
  Standalone validation of the retained run 46978570363 image passed
  with `/usr/sbin` on PATH (140 FIT hashes, 1,548 modules, ABI
  `7.3.4+deb13-arm64`). All five reports match the previous baseline,
  including image SHA256
  `1868e6ec6064a882620b25c8a5367aa2340f27ee29851be492c2e8740c2dce01`.
- Overlay staging (2026-12-02, `21a7e39`): a clean source snapshot on
  Debian 13 ARM64 passed `make test` with 91 Rust and 10 artifact/image
  tests. The copy fixture verifies that ordinary directory symlinks are
  copied and a link to an ancestor fails before creating the cyclic branch.
  An isolated installer rebuild remains pending.
- Installer cache (2026-12-02, `71a50ec`): Debian 13 ARM64 `make test`
  passed 93 Rust and 10 artifact/image tests with the existing local edits.
  The warm-cache fixture failed before the fix. Cached and fresh raw images
  now share the size and SHA256 check.
- Devicetree bounds (2026-12-02, `c895299`): Debian 13 ARM64
  `make test` passed 95 Rust and 10 artifact/image tests with existing
  local edits. The undersized total-size regression failed before the fix.
  The release build passed. Retained run 46978570363 validated with
  140 FIT hashes and 1,548 modules. All five reports matched the baseline.
- Overlay entry types (2026-12-02, `909ecc3`): Debian 13 ARM64
  `make test` passed 96 Rust and 10 artifact/image tests with existing
  local edits. The matching-payload symlink regression failed before the
  fix. The release build and retained run 46978570363 validation passed.
  All five reports matched the baseline (140 FIT hashes, 1,548 modules).
- Regular checksum inputs (2026-12-02, `91191aa`): Debian 13 ARM64
  `make test` passed 97 Rust and 10 artifact/image tests with existing
  local edits. The test covers rejection of a FIFO and a directory and
  acceptance of a regular file through a symlink.
- GPT usable bounds (`cf24ce8`): Debian 13 ARM64 `make test` passed
  101 Rust and 10 artifact/image tests with existing local edits.
  The out-of-range partition fixture failed before the fix. The release
  build and validation of retained run 46978570363 passed. All five
  reports matched the baseline (140 FIT hashes, 1,548 modules).
- Independent backup GPT (2026-12-03, `6af6fb2`): clean Debian 13.8 ARM64
  `make test` passed 102 Rust and 10 artifact/image tests. The
  primary-as-backup regression failed before the fix. The release build
  and retained run 46978570363 validation passed (140 FIT hashes, 1,548
  modules). All five reports matched the baseline. The release GPT reader
  agreed with `cgpt` on partition starts, sizes and identifiers for both the
  retained image and the pinned upstream Debian image acquired under
  `build/images/debian-installer-20250803+deb13u8/`. Both upstream image hashes
  and the upstream checksum record matched the lock. The release CLI also
  successfully re-verified the cache on reuse.
- Magneton SKU coverage (`189794a`): Debian 13 ARM64 `make test` passed
  104 Rust and 10 artifact/image tests with existing local edits. The
  duplicate-DTB regression failed before the fix. The release build and
  retained image validation passed, with all five reports matching the baseline.
- Magneton FIT references (`07775fc`): Debian 13 ARM64 `make test` passed
  105 Rust and 10 artifact/image tests with existing local edits. The
  wrong-SKU configuration regression failed before the fix. Release build
  and retained-image validation passed, with all five reports matching.
- Module ABI fields (`25f7454`): Debian 13 ARM64 `make test` passed
  106 Rust and 10 artifact/image tests with existing local edits. The
  substring regression failed before the fix. The release build passed
  retained-image validation with all five reports matching.
- Uncompressed installer modules (`8b8adf6`): Debian 13 ARM64 `make test`
  passed 107 Rust and 10 artifact/image tests with existing local edits.
  Release build and retained-image validation passed. All five reports matched.
- Module validation workers (2026-12-03, `45e5d13`): release validation
  of retained run 46978570363 took 31.551 seconds serially and 20.675
  seconds with up to four workers on Debian 13 ARM64. All five reports
  were identical. `make test` passed 108 Rust and 10 artifact/image tests
  with existing local edits. In a reverse-order repeat the worker run
  took 21.046 seconds and all five reports again matched. The repeat
  serial run took 33.998 seconds while a regression test compiled, so use
  the first serial run for the timing comparison.
- Initramfs filename parsing (2026-12-02, `8e822ff`): Debian 13.8
  ARM64, Rust 1.85.1, kernel `7.3.4+deb13-arm64`. The focused filename
  regression failed against `dcbca78`, which treated a padded trailer as a
  file. `make test` passed fmt, Clippy, 87 Rust tests and 10 artifact tests
  after the fix. Both retained images from run 46978570363 passed
  `sha256sum -c SHA256SUMS`. Standalone `tillyos installer validate` with
  `/usr/sbin` on PATH passed on that run's raw image (140 FIT hashes and
  1548 modules). All five reports in `build/newc-validation-final/` matched
  the previously retained local structural reports byte for byte.
  Candidate construction, smoke, emulated installation, target inspection
  and kernel update are tracked in [run 46993362951][newc-image-ci].
  [Development run 46993363649][newc-dev-ci] passed on both native architectures.
  Local VM execution was blocked by Docker socket permissions. Physical
  testing remains pending.

[newc-image-ci]: https://github.com/macg4dave/TillyOS/actions/runs/46993362951
[newc-dev-ci]: https://github.com/macg4dave/TillyOS/actions/runs/46993363649

- The installer workflow also uploads a separate
  `tillyos-magneton-installer-reports` artifact. A layout check against
  the retained 46978570363 candidate found all eight configured inputs,
  totalling 142,058 bytes before compression, with no image, extracted boot
  binaries or console logs. The full candidate archive remains available
  for image verification and QEMU use after decompression. Live upload and download verification
  are pending the next run of the updated workflow. Run 46993362951 uses
  the earlier workflow revision.

- Concurrent package cache (2026-12-02, `99baba3`): Debian 13 ARM64
  `make build` and `make test` passed with Rust 1.85.1, including 83 Rust
  and 10 artifact tests. The parallel firmware regression failed against
  the previous shared partial pathname. Firmware, kernel udebs and the
  kernel modules package now share per-download staging and publish only
  after verification. The change touches acquisition and leaves image
  contents and input pins unchanged.

- Guided-swap update harness (2026-12-02, `a87d7f6`): `make test` on
  Debian 13 ARM64 with Rust 1.85.1 and kernel `7.3.4+deb13-arm64`
  passed fmt, Clippy, 82 Rust tests and 10 artifact tests. The kernel-update
  harness had still required exactly three partitions after the guided
  recipe gained swap. The regression covers layouts with and without swap
  and rejects misplaced entries. Fresh target inspection still requires
  swap. Native [development checks][swap-dev-ci] passed on ARM64 and x86-64.
  The [candidate workflow][swap-image-ci] passed structural construction,
  diskless QEMU smoke, installation with an unchanged medium, target inspection
  and the one-shot kernel update. The [baseline run][swap-baseline-ci] from
  `685b2d7` passed installation and inspection but rejected the four-partition
  disk at the update stage with `expected two kernel slots and a root`.
  The raw and compressed images, checksums and reports are retained under
  `build/images/github-46978570363/`. The archive matched GitHub's digest,
  and both images matched `SHA256SUMS`. Raw SHA256
  `1868e6ec6064a882620b25c8a5367aa2340f27ee29851be492c2e8740c2dce01`.
  This is the standard 7.3.4 candidate, with 140 FIT hashes, 1548 matched
  modules and 155 firmware entries. Physical candidate testing remains pending.

[swap-dev-ci]: https://github.com/macg4dave/TillyOS/actions/runs/46978570517
[swap-image-ci]: https://github.com/macg4dave/TillyOS/actions/runs/46978570363
[swap-baseline-ci]: https://github.com/macg4dave/TillyOS/actions/runs/46978237447

- Local architecture defaults (2026-12-02, `f854f7f` plus the development
  workflow changes): Debian 13 ARM64 on Magneton, kernel `7.3.4+deb13-arm64`,
  Rust 1.85.1 and Docker Compose 2.26.1. `make build test` produced an AArch64
  CLI and passed 77 Rust and 10 Python tests. With `DEV_PLATFORM` unset,
  `docker compose build dev vm` produced two ARM64 images and `make docker-test`
  passed the same 87 tests. Compose configuration checks passed for the
  engine default and both explicit overrides. Runtime checks on x86-64 are
  covered by the CI matrix and were not run locally.
- First native construction: source 19b3ee37, runs 46757341146/46757341255.
  Medium-guard and partman-exclusion fixes followed (2ab3d372, 27011dc0; runs
  46759148973, 46759969498). Those artifacts predate the full-install test and
  are superseded.
- Merge/cleanup source: `make test` from a clean clone in the Docker dev
  container (Windows/Docker Desktop amd64) passed; Windows downloader tests
  passed (9 cases).
- Emulated install of 459a857 media (Windows/Docker Desktop amd64, QEMU TCG
  virt): FAILED at depthcharge-tools-installer "Cannot build a boot image".
  Root cause: depthcharge-tools 0.6.2-2 gives Magneton dt-compatible
  google,corsola, which no Magneton DTB declares. Fixed in ee39cdc with
  upstream's dd3839ec011b value via config.d (see DEBIAN-INSTALLER.md).
- Emulated install of b5cb20a media, same environment, 2026-12-02:
  `tests/installer-install.sh` PASSED (unattended preseeded d-i to a 12 GiB
  regular-file disk, power-off, medium byte-identical; syslog shows
  "Installation medium protected read-only: /dev/vda"). Target inspection
  PASSED: only the requested account and password hash, locked root, fstab
  root UUID, firmware-mediatek 20250410-2, audio block, Steelix override,
  depthcharge-tools hooks and `depthcharge-tools.service` enabled; slot 1
  signed, root identity correct. Kernel-update test: `update-initramfs` ran
  Debian's hook, which wrote slot 2 (P=2 T=1 S=0) and left slot 1 intact, but
  the test FAILED its "slot 1 successful" check: `systemd.run` runs before
  boot-complete.target, so `depthchargectl bless` never ran in that boot. The
  harness, not the product, needs to run bless as the service would.
- First physical boot (owner, b5cb20a, 2026-12-02): kernel boots from USB, but
  only a blinking cursor; d-i ran on the serial console. See HARDWARE.md.
  Fixed by `console=tty0` in the signed command line, implemented together
  with the Rust migration of construction/validation (owner chose migration
  first). The Rust build passes its own validator and the previous Python
  validator; kernel, udeb status and initrd entry metadata are identical to the
  Python build apart from the command line and overlay entry order.

- Emulated install of 1d3aad7 media (console fix; Rust migration), same
  environment, run with the Rust `tillyos test install`, `installer
  inspect-target` and `test kernel-update`, 2026-12-02: all PASSED. Install
  powered off, medium unchanged. Target inspection passed including
  `console=tty0` in the installed signed kernel (316 packages, kernel
  6.12.117+deb13-arm64, firmware-mediatek 20250410-2, only `vmtest`). Kernel
  update: `depthcharge-tools.service` enabled; `bless` marked slot 1 successful
  (contents unchanged); the update hook wrote slot 2 with priority 2, tries 1,
  successful 0. Firmware fallback after a failed boot is not emulated.
- Second physical boot (owner, 1d3aad7): d-i on screen, keyboard selects
  language and country, then stalls on the blue screen (HARDWARE.md).
- Diagnostic media with a `TILLYOSLOG` FAT32 log partition: QEMU boot of the
  diagnostic image with the medium attached as USB storage (no network),
  240 s: the medium appeared at ~10 s, the writer mounted `/dev/sda3` at ~3 s
  after that and kept `boot-1/` current until power-off (293 dmesg lines,
  syslog, modules, processes); read back with mtools in a separate container.
  On virtio the writer cannot work before d-i downloads virtio-blk, so the
  USB attachment is the relevant emulation.

## Backports candidate, 2026-12-02

Source: `43eba52a5ae5e1d8cda09846c6276c70c5245956` plus the uncommitted
backports implementation. Windows/Docker Desktop x86-64, unprivileged Debian 13
`tillyos-dev:rust` / `tillyos-vm:rust`, Rust 1.85.1, depthcharge-tools 0.6.2-2.
Only regular-file disks in `imagebuilder_vm-data`; no physical device writes.

- `make test`: passed (37 Rust unit + 10 integration, existing 7 + 3 Python
  cases, shell smoke checks); fmt and clippy passed. Full overlay ShellCheck,
  including `shellcheck -s sh .../S12tillyos-log`: passed.
- `tillyos installer build --diagnostic
  build/images/magneton-backports-diagnostic-20261202`: passed structural
  validation (three Magneton DTBs, 140 FIT hashes, 1,547 matched modules,
  155 firmware entries). Signed kernel is approximately 174 MiB, below the
  256 MiB slot. `depthchargectl` accepted arm64-generic without size overrides;
  the existing DTB descriptions and CRC32 FIT validation still work.
- Raw SHA256: `3d9cddceb3463daf3c0c4ed9f703da90fc928c2158a23023aa546ac1fbccf8d0`.
  Windows `Get-FileHash` independently matched SHA256SUMS.
- The first build correctly failed on missing MT7902 firmware declared by the
  new MT7921 driver. Firmware is now Debian backports 20260916-1~bpo13+1,
  with the package digest verified through Debian's signed archive index;
  notices are preserved. No firmware assertion was relaxed.
- `tests/installer-smoke.sh` on this candidate: passed (diskless/networkless
  QEMU main menu; expected timeout). A 180-second USB-storage diagnostic boot
  wrote boot-1 logs; mtools readback recovered an uptime heartbeat of 176.43 s.
  The VM image lacks mtools, so readback used a separate disposable container
  with that package installed.
- Comparison baseline: 1d3aad7 under the same Docker/QEMU environment passed
  install/target/update with kernel 6.12.117 (record above); its structural
  report contains 1,282 modules and 126 FIT hashes. The candidate changes
  kernel, firmware, bundled modules and target APT kernel policy.
- Earlier native ARM64 installer CI for 43eba52: run 46786150717 **passed**.
  Current native safe-check results are recorded below. All physical candidate
  tests remain not run. The old DT driver audit is not a new-kernel audit.
- Downstream issues are disabled; no open downstream PRs. Targeted upstream
  PR search found no matching open fix; upstream commit fbce6136da0a was
  retrieved via GitHub API. No upstream issue or PR was posted.

Follow-up layout review found `cgpt -A` accepts a raw 16-bit value for GPT bits
48–63, not a full 64-bit mask. The initial candidate above and clean rebuild
from 875a97a therefore have data attributes zero and are superseded. The builder
now passes `0x8000`; validation requires bit 63 on the data partition. Regression:
the strengthened validator rejected the 875a97a image with the expected
Windows-no-drive-letter error. `make test` passed again (47 Rust tests).
The 875a97a safe-check workflow 46794551907 passed on native ARM64 and x86-64,
including Windows downloader checks.

Corrected artifact: clean source `f626af8b5a2503991c6420a83b36dea41529529d`,
`build/images/magneton-backports-diagnostic-f626af8/` (DIAGNOSTIC).
Raw SHA256 `9c15d0630117cde6a5b22a72d01e1569be3fdffd57c95878e4497873cbc8676b`;
compressed SHA256 `43a12aeed57e4b410430eff26925cf0547e628a701d3d3ee3d83d30e6111b341`.
Rebuild passed the strengthened validator; data attributes are exactly
9223372036854775808 (bit 63), log partition attributes zero. Kernel and initrd
are byte-identical to the earlier candidate exercised in QEMU. The final image
adds the corrected GPT flag and new partition GUIDs, not a different kernel.
Safe-check workflow 46795263107 passed on native ARM64 and x86-64. Installer
workflow 46795263201 is running; 46794551288 was cancelled as superseded.

Local full-install command on the initial diagnostic candidate, in the VM
container with `CARGO_TARGET_DIR=/workspace/build/target-dev`:
`build/target-dev/release/tillyos test install
build/images/magneton-backports-diagnostic-20261202 /vm/backports-20261202`.
The guest completed installation and powered off (`qemu=0`), but the test
**failed** its unchanged-medium assertion: diagnostic logging writes the FAT
partition by design. This run is not an immutable-medium acceptance pass.
The test assertion was kept; standard-media CI supplies that separate gate.
Byte comparison confirmed the only changes are within the 128 MiB log
partition; GPT, kernel and data bytes are identical. mtools readback found
uptime, modules, syslog, dmesg, ps and blocked-process files, updated until
partitioning protected the medium. This explains the failure without counting
it as an unchanged-medium pass.

`build/target-dev/release/tillyos installer inspect-target
/vm/backports-20261202
build/images/magneton-backports-diagnostic-f626af8/reports/target`: **passed**.
Debian selected and installed the pinned 7.3.4 backports kernel and firmware;
the APT preference/source, account and password, root UUID, audio policy,
console, update hooks and signed boot metadata all passed. depthcharge-tools
found DTBs at `/usr/lib/modules/7.3.4+deb13-arm64/dtb` and wrote slot 1.
`build/target-dev/release/tillyos test kernel-update
/vm/backports-20261202`: **passed** on a copy of that completed target.
Slot 1 was blessed successful and its SHA256 stayed unchanged; Debian's
update-initramfs hook wrote slot 2 with priority 2, tries 1, successful 0.
The guest powered off (`qemu=0`). Target package count is 321; no Mesa/desktop
was installed in this standard-task emulation.

Verification: Tier 1 complete on both architectures; Tier 2 construction,
userspace boot, target inspection and update checks passed. The standard-media
full-install/unchanged-medium CI gate is still pending, so Tier 2 verification
is incomplete. Tier 3 is not run: repeat physical plan A with the corrected
diagnostic image, then record Wi-Fi and logs. Physical installation readiness
and real Depthcharge fallback are not established.

AI use: OpenAI Codex (exact model identifier unavailable), implementation,
review, tests and documentation. No physical Wi-Fi success is claimed.

## Next work

### Second on-device pass (2026-12-02, checkout `2852500` + changes)

Durable findings (details and commands in the
[hardware follow-up](docs/MAGNETON-HARDWARE-FOLLOWUP.md)):

- `/sys/firmware/log` (coreboot memconsole) survives AP resets and is the
  only surviving record of the failed resume. Its TF-A lines prove deep
  suspend and an EINT wake, followed immediately by a new bootblock. The
  report's new `firmware_log` section derives this. Lines carry a log-level
  marker byte (`\x15`, `\x16`, …). The first parser missed every banner
  until it stripped them; the regression fixtures now include the bytes.
- Reading `/sys/kernel/debug/cros_ec/console_log` drains the kernel's EC log
  and blocks. Capture it to a file with `timeout` as the first action after a
  failure. This session lost it by reading through a pipeline that was
  interrupted.
- Debian kernels lack `CONFIG_PSTORE_CONSOLE`; ramoops cannot hold resume
  console output.
- Debian `crossystem` cannot read NV settings (`flashrom -p host` is absent).
  `flashrom -p linux_mtd --fmap -i RW_NVRAM -r` plus the vboot NV layout
  works read-only.
- Touchpad raw data was measured clean (≈130 Hz, taps 86–115 ms at pressure
  ≥47). Libinput's tap-and-drag delays tap release; GNOME speed was non-default.

Verification on native ARM64 Debian 13.8 (this Magneton, kernel 7.3.4), Debian
Rust 1.85.1 installed with owner approval: `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` and
`cargo test --workspace --locked` passed: 70 tests (59 library, 10
integration, 1 CLI). The two firmware-console regression tests failed with
the marker-byte fix removed and passed with it. The release
`tillyos hardware report` on this device reported `boot_records: 3` and
`previous_boot.firmware_wake_count: 1` (`R12_EINT_EVENT_B`). Not run: the
x86-64 gate and a package build. No suspend, audio, firmware or slot
operation was performed. AI assistance: Claude Code (claude-opus-5-5),
diagnostics, implementation, tests and documentation.

### Earlier follow-up

The [hardware follow-up](docs/MAGNETON-HARDWARE-FOLLOWUP.md) records the
previous journal ending at deep suspend entry, the audio block and UCM gap,
the Synaptics touchpad baseline and GBB flags zero. Prioritise an approved
temporary s2idle trial. The exact resume failure and a safe audio activation
path remain open. The stock firmware itself and all live settings were left
as found.

Native ARM64 `make test` passed on Debian 13.8 with Rust 1.85.1 on the same
checkout plus the follow-up changes (66 Rust tests, 10 artifact tests).
The passive report confirmed `deep` selected, `s2idle` available and both
suspend counters zero for the current boot. The x86-64 gate was not run.

The [Magneton first-boot baseline](docs/MAGNETON-FIRST-BOOT.md) records the
physical diagnostic-candidate install and signed, blessed slot 1, GNOME
Wayland/Panfrost, IPv4, PAM keyring unlock, missing CPUFreq policies and absent
IPv6 default route. Diagnostic kernel arguments were inherited by the first
boot. The repository now supplies an installed-system command line through
Debian's boot tooling. New media, physical update and rollback remain unverified.

Verification on native ARM64 Debian 13.8 at `675def8f8e52f4839321483e8ce20a278d51b9cc`
plus the first-boot changes: `make test` passed with Debian Rust 1.85.1,
including format, Clippy, 65 Rust tests and 10 artifact tests. The host lacked
the development tools. They were extracted as the normal user into the ignored
build directory. `cargo run --locked --quiet --bin tillyos -- hardware report`
reported schema 4, 0 CPUFreq policies, 10 thermal zones, 1 battery, 0
global-scope IPv6 addresses and inherited diagnostic arguments. Debian
depthcharge-tools 0.6.2-2 resolved the quiet policy from a staged target's
`/etc/kernel/cmdline` with `depthchargectl config --root-mountpoint`. This was a
configuration lookup with no boot-slot writes. The x86-64 gate and new image,
regular-file VM install and update were not run. No disposable Debian VM or
project Docker environment was available in this session.

### Overnight completed gates (2026-12-02)

Native ARM64 installer run **46795263201**, clean source
`f626af8b5a2503991c6420a83b36dea41529529d`, passed all stages: construction,
90-second diskless menu smoke, full disposable-disk installation (powered off,
medium byte-for-byte unchanged), account/root/firmware/audio/console/boot-hook
inspection and kernel update. Slot 1 was blessed and preserved; slot 2 was
written as a one-shot try. This resolves the pending standard-media Tier 2
gate recorded above; the earlier diagnostic-media assertion remains a failure.
No Depthcharge fallback or physical Wi-Fi was tested.

Downloaded and checksum-verified artifact: `build/images/github-46795263201/`.
Raw SHA256 `d4ee23b273a295d206dacf8d7393db4c58ba419daa846b123364b4dce5976713`;
compressed SHA256 `943d8f7605aec63465cc3d4bec471b2ad7778e41b081889ee245203673e9ac9b`.
Native development run **46802293672**, source `0663a6e`, passed all four jobs,
including ARM64/x86-64 Debian package builds, unprivileged packaged reports and
disposable package installation/removal. This supersedes the package-pending
notes below; local ARM64 packaging under emulation is supplementary.

The FIT validator also now rejects an individual unhashed payload, even when
another payload is correctly hashed. Its regression failed against the previous
implementation and passes with the fix. x86-64 `make test`: 55 Rust tests
(44 library, 1 CLI, 10 integration), plus 7+3 existing Python tests; fmt/Clippy
and documentation checks passed. Native checks for this later fix remain pending.

The immutable-medium installation harness now refuses diagnostic and unknown
signed command lines before creating its test directory or any disk files.
It uses the shared variant policy. Its new regression fails against the old
code; the unchanged-medium assertion is retained. The valid standard-media
path still uses the same QEMU arguments and disk safety constraints. This
addresses the earlier local diagnostic test's wrong input rather than hiding
its failed assertion. `make test`: 56 Rust tests plus 7+3 Python tests;
native checks for this admission change are pending.

Native development run **46802981040** (`a8a367f`) passed both architectures,
including all 56 Rust tests and Debian package lifecycles. Installer run
**46803016271** on that same source passed construction, diskless smoke,
emulated installation and target inspection, the one-shot kernel update, and
candidate upload. A matching
clean local diagnostic build is in
`build/images/magneton-final-diagnostic-a8a367f/`; structural validation passed
140 FIT hashes and 1547 modules, including the wireless prerequisite gate.

Compose's `vm` now follows `DEV_PLATFORM`, matching `dev` rather than forcing
x86-64 on ARM64 hosts. `docker compose config --format json` passed for both
`linux/amd64` and `linux/arm64`; CI checks both. Removed the unused `IB_BASE`,
`IMAGE_DIR`/`OUTPUT_DIR` and `dev-cache` settings left from the retired builder;
existing Docker volumes were not deleted. Rebuilt the x86-64 dev image and ran
`make test`: all 56 Rust and 7+3 Python tests passed, with fmt/Clippy and docs.

External-command failure diagnostics are also fixed: an unsuccessful consumer
closing stdin early previously returned only `Broken pipe`, hiding its status
and stderr. A failing regression reproduced that loss. The shared runner now
joins its input writer and preserves the tool's status/stderr plus any input
failure; successful commands still fail when input delivery is incomplete.
Tests cover both cases, a 1 MiB bidirectional transfer and a missing executable.
x86-64 `make test` passed 58 Rust tests (47 library, 1 CLI, 10 integration)
and the unchanged 7+3 Python tests, with fmt/Clippy. The final extra input-failure
assertion passed a focused rerun; native gates for this change are pending.

Firmware validation now requires populated regular files at
`usr/lib/firmware/<driver-declared-name>`. The previous suffix-only check
accepted empty data, directories, dangling links and wrong-prefix entries;
the new regression failed before the fix. All relevant MT7902/MT7922/MT7961
files in the pinned package were inspected as regular files. `make test`
passed 59 Rust tests and 7+3 Python tests on x86-64; the a8a367f diagnostic
image passed the stronger validator (140 FIT hashes, 1547 modules), reports
in `build/overnight-firmware-validation/`.

The saved earlier baseline artifact (run 46697595596) records custom kernel
`6.18.34-stb-cbm+`, firmware `20250410-2`, WPA `2:2.10-24` and regulatory data
`2026.09.03-1~deb13u1`; this is software provenance, not measured Wi-Fi evidence.
It is preserved and no retired repositories/tools/kernel are reintroduced.

The a8a367f diagnostic candidate also passed a 180-second generic USB-storage
QEMU boot: d-i menu reached, expected timeout, FAT readback contained uptime
174.84 seconds. Test copy/logs: volume `imagebuilder_vm-data`,
`/vm/final-logprobe-a8a367f`; source image was never attached writable.
This verifies the diagnostic logger on virtual USB, not Magneton Wi-Fi.

The manual USB check is now a maintained Rust `tillyos test smoke` operation,
replacing `tests/installer-smoke.sh` and updating all callers. Standard mode
passed a 90-second diskless boot; diagnostic mode passed a 180-second copied
USB boot, fresh FAT readback (uptime 168.89 seconds), populated kernel/module
logs and unchanged source SHA256. Results live in volume `imagebuilder_vm-data`
at `/vm/rust-smoke-{standard,diagnostic}-20261202/result.json`. Negative runs
refused a used FAT volume and an existing results directory before QEMU ran.
Unit coverage includes required menu/language evidence, malformed/nonfinite/
stale uptime, audio policy, variant/GUID consistency and strict expected exit
status. `make test`: 61 Rust tests (50 library, 1 CLI, 10 integration), 7+3
Python tests, fmt/Clippy; focused ShellCheck and documentation checks passed.
The VM container now includes mtools; no new dependencies enter installer
media. Native CI for this migration is pending. Earlier process and firmware
fixes passed native runs 46803736892 and 46804336253 respectively.

Native development run **46805268119** (`0aa67ec`) passed all jobs, including
61 Rust tests and both package lifecycles. A supplementary local ARM64 package
build under binfmt failed one library assertion (49/50 passed; later tests not
run): the missing-command test expected a native spawn error, while QEMU's
exec wrapper returns exit 127 with empty stderr. A minimal Rust reproduction
confirmed that distinction. The test now explicitly requires the exact missing
program and either native startup failure or that observed 127 failure; it
still rejects success and other errors. No production error handling changes
or skipped tests were used. The emulated package gate must be rerun.

Overnight session: the only supplied physical log is still the 6.12 boot-1
capture. It records SDIO mt7921s firmware load and wlan0 detection followed by
startup timeout; no new 7.3.4 physical evidence has been supplied. The strengthened
Rust wireless validator passed against the f626af8 image: all ten MT7921S
dependency modules and three MTK SD host modules resolve through Debian kmod;
WPA, signed regulatory data and all three DT SDIO/power links are present.
Regression coverage rejects missing SDIO driver even with the PCI variant
present, absent/empty regulatory data, non-executable WPA, missing dependencies,
disabled hosts and broken power links. `make test`: 40 unit + 10 integration
tests passed on x86-64. Physical enumeration/RFKill/scan/connect remain blocked
on owner testing; no custom reset, RFKill bypass or experimental power policy
was introduced.

The passive report now migrates to Rust `tillyos hardware report` (schema-v3
JSON), replacing the shell doctor, its shared shell board matcher and both
shell tests. It records SDIO IDs/bound driver, MT7921S/MTK host modules,
RFKill and wireless link state without activating hardware. Fixtures reject
malformed external fields and check that private addresses/SSIDs/serials are
excluded. `make test` passed 54 Rust tests (43 library, 1 CLI, 10 integration)
plus the unchanged 7+3 Python tests on x86-64. ARM64 fmt, Clippy, the same Rust
tests and release compilation passed under Docker/binfmt emulation; this is
not native hardware evidence. Native Actions are required after push.

Standard Debian packaging now builds `tillyos-tools` without maintainer
scripts or services. The x86-64 package built with debhelper/dpkg and passed
unprivileged extraction/report plus installation/report/purge in disposable
Debian containers. Its control archive contains only control and md5sums;
runtime dependencies are libc6/libgcc-s1. The ARM64 package build is pending.
The optional `tools-package` Docker target leaves installer dependencies
unchanged. Package staging is sequential; outputs stay in `build/packages/`.
Debhelper's documentation arguments are explicit because Windows bind mounts
mark plain config files executable. Both native CI architectures now run
package construction and lifecycle checks. Device installation is not run.
No physical Wi-Fi or graphics success is inferred from report output.

### Wi-Fi power-sequence reset driver (2026-12-02)

Physical diagnostic boot of clean `31cfdd3` (raw SHA256 `9e8737af…`; see
HARDWARE.md, third physical boot): d-i found no network card. The kernel log
shows `wifi-pwrseq` deferred on `reset control not ready` and the SDIO host
`11240000.mmc` waiting on it. Debian 7.3.4 has `CONFIG_RESET_GPIO=m`, and no
trixie-backports or unstable udeb ships `reset-gpio.ko`. Fix: pin
`linux-modules-7.3.4+deb13-arm64` from the signed main index and copy only
`reset-gpio.ko.xz` (byte-identical) into the initrd; the wireless gate now
requires the module, its `auxiliary:reset.gpio` alias and the DT `reset-gpios`
binding. Regression: the new validator rejects the `31cfdd3` image with
`Magneton wireless requires reset-gpio.ko.xz`. Unit tests cover pin
version/path checks, cached package hash, copying, refusal when a udeb already
ships the module, missing/empty/symlink/escaping sources, and DT binding changes.

Environment: Windows Docker Desktop x86-64, rebuilt `magneton-dev:trixie` and
`magneton-vm:trixie` (both local images predated the current Dockerfile:
no cargo, no mtools; `docker compose build` refused Bake's file-read grant, so
`docker build --target dev|vm` with the same tags was used). Rust 1.85.1.

- `make test`: passed, 64 Rust tests (53 library, 10 integration, 1 CLI),
  7+3 Python tests, fmt, Clippy and static checks.
- `tillyos installer pin-kernel 7.3.4+deb13-arm64`: the 28 udeb pins and the
  installer index hash are unchanged; only `modules_package` was added.
- `tillyos installer build --diagnostic build/images/magneton-diagnostic-resetgpio`
  from the uncommitted change on `31cfdd3`: passed (140 FIT hashes, 1548
  modules). Raw SHA256
  `31908407861a0cb6bfbbddd812a4806964de358ffe2e218d095b5dfff3c4ae8b`,
  zst `35b1be64d31f2516ed55d44d7b944ceace14bb6be729f7b51b5142068e4c1769`,
  independently matched with Windows `Get-FileHash`.
- `tillyos test smoke` diagnostic: passed (`/vm/rust-smoke-resetgpio-diagnostic-2`).
- Not run: standard-media build, emulated full install/target inspection/kernel
  update for this change, native ARM64 CI, and physical Wi-Fi on Magneton (Tier 3).
  The QEMU machine has no Magneton SDIO, so emulation cannot test this fix.
- [Debian bug #1142442](https://bugs.debian.org/1142442) already tracks this
  failure on Magneton and includes a proposed `mmc-modules` change. On
  2026-12-02, the Debian kernel team's `debian/latest` branch still omitted
  `reset-gpio` from that module list. Keep the workaround for the pinned ABI.

The owner subsequently booted the diagnostic image and reached the Debian
mirror over Wi-Fi. The owner also completed an eMMC installation and booted
it. See the [fourth physical boot record](HARDWARE.md#tillyos-d-i-image-fourth-physical-boot-and-emmc-install-2026-12-02).
Continue physical plans A–C with a current image and a spare external target
disk. The roadmap tracks the remaining checks, including attended speaker
playback and Depthcharge fallback.

AI assistance: Codex (earlier stages; exact model unavailable) and Claude Code
(claude-opus-5-5) for the merge, cleanup and emulated installation work.
