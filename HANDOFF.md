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

- Reuse: Debian 13 publishes complete depthcharge netboot images whose FIT
  includes the three Magneton DTBs. Debian's partman-cros, depthcharge-tools-installer
  and depthcharge-tools provide ChromeOS partitioning, target boot packing and
  kernel updates. No frontend, partitioner or account code is maintained here.
- Kernel/module ABI: the installer keeps Debian's kernel and initrd udebs
  (6.12.117+deb13-arm64). Additional udebs come from the mirror at the same
  release; a future trixie kernel ABI change will require a pin update.
- Hardware audit: every enabled Magneton DT node needed by the installer resolves
  to an initrd module or a built-in driver (details in docs/DEBIAN-INSTALLER.md).
- Debian base-installer 1.226 runs post-base hooks before installing the target
  kernel; partman-base 237 aborts initialization on a failing init hook. Both
  callers were read from Debian's sources and the overlay relies on them.
- blkid's `PARTUUID=` lookup is case-sensitive; Depthcharge's `kern_guid` may be
  uppercase. The medium guard lower-cases it (regression test exists).
- BLKROSET does not stop libparted listing the medium, and partman-cros then tries
  to change its flags and commit. The overlay drops the medium using partman's
  own CLOSE after 30parted. Kernel read-only protection remains as a second layer.
- Standard Debian UCM replaces the old disabled UCM tree, so the d-i path blocks
  the modular `snd` core as well as `snd_sof_mt8186` in installer parameters and
  the target. The validator rejects a kernel with these built in.
- depthcharge-tools 0.6.2-2 (source reviewed): `write` avoids the booted slot,
  writes the other with tries=1/successful=0/highest priority; `bless` (service
  with ConditionKernelCommandLine=cros_secure) marks success after boot. This is
  the update/rollback mechanism; no custom flashing code is used.

## Verification record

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

## Next work

1. Owner: physical test plan A–C in docs/DEBIAN-INSTALLER.md, using removable
   media and a spare external target disk. Record results in HARDWARE.md.
2. Depthcharge fallback after a failed kernel (plan C) is the remaining
   update/rollback gate; emulation cannot cover it.
3. After physical success: evaluate the GTK installer variant, GNOME/Wayland
   performance and Panfrost; keep audio disabled until speaker safety is tested.

AI assistance: Codex (earlier stages; exact model unavailable) and Claude Code
(claude-opus-5-5) for the merge, cleanup and emulated installation work.
