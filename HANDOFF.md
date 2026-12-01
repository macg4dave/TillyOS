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
  passed (9 cases). Further results for this source are recorded below as they
  are obtained.

## Next work

1. Owner: physical test plan A–C in docs/DEBIAN-INSTALLER.md, using removable
   media and a spare external target disk. Record results in HARDWARE.md.
2. Depthcharge fallback after a failed kernel (plan C) is the remaining
   update/rollback gate; emulation cannot cover it.
3. After physical success: evaluate the GTK installer variant, GNOME/Wayland
   performance and Panfrost; keep audio disabled until speaker safety is tested.

AI assistance: Codex (earlier stages; exact model unavailable) and Claude Code
(claude-opus-5-5) for the merge, cleanup and emulated installation work.
