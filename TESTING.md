# Testing and merge readiness

Run from a clean checkout and
record the commit, host architecture and exact output. Execution results live in
the changelog and hardware documents; implementation alone is not a passing result.

## Tier 0/1: safe local gate (no root, no devices, no network)

Run `make test` on Debian 13 ARM64 with the [native build tools](docs/DEVELOPMENT.md#native-development-on-debian-13-arm64),
or run `make docker-test` with the development container. ARM64 is the target:
on an ARM64 machine, run the native ARM64 checks only; x86-64 results (from CI
or an x86-64 development host) are optional and never required evidence.
CI runs the same test target.

- `tillyos repo check` checks required files, shell syntax, Markdown links and
  SVG artwork.
- `cargo test --workspace` covers GPT primary/backup header and table corruption
  and overlap; FDT round trip, property replacement and malformed blobs; newc
  overlay order, modes, truncation and Linux-compatible filename NUL padding; required hashes on every FIT payload, hash recomputation and unsupported
  algorithms; reproducible overlay mtimes and modes; pinned d-i acquisition and
  firmware cache/pin/network/non-HTTPS failures (mocked, nothing published);
  signed command line (including the missing `console=tty0` regression);
  emulation command line, early diagnostic/unknown-medium refusal and kernel-update acceptance rules;
  Magneton compatibles; target account/package parsing; and the d-i hooks run
  under sh/bash with mocked commands: boot-medium guard (four cases, uppercase
  `kern_guid`), protected-medium exclusion through Debian's partman API, target
  firmware hook, keyboard rule hook (byte-identical copy, rerun, missing source),
  `/tmp` mask hook (fresh target, rerun, existing unit), the
  recipe's swap entry, target swap (GPT type, UUID in fstab) and `tmp.mount`
  mask parsing, the `tillyos-basesystem` CPUFreq,
  DAMON_STAT, s2idle and EC sleep-timeout policy and its postinst (removes only
  unmodified 0.5.0 installer copies and the dangling requires link, disables
  ModemManager once),
  UCM profile hook (byte-identical files, `conf.d` link, rerun), DKMS registration
  (tree names match `dkms.conf`, byte-identical `/usr/src` trees, rerun, apt and
  `dkms add` failures, missing trees), DKMS module names and listing checks,
  the depthcharge-tools Steelix and target command-line
  hook, and the diagnostic
  log writer (writes only to the booted medium's `TILLYOSLOG`, records blocked
  process stacks, keeps its partition writable through partitioning and stops
  cleanly at the end of the installation, never starts without `tillyos.log`
  or after protection); kernel udeb dependency
  resolution (including linux-base without Kernel-Version), initrd kernel
  replacement and preserved device-node headers; backports hook mirror rejection
  and APT failure propagation; SDIO driver/WPA/regulatory prerequisites,
  missing module dependencies, disabled DT hosts and broken power-sequence
  links; passive hardware-report fixtures for SDIO/driver/RFKill, missing data,
  malformed counters and identifiers, CPUFreq, thermal and battery data,
  memory sleep mode selection and suspend counters, coreboot console
  boot records (log-level marker bytes, truncated and non-UTF-8 consoles, wake
  attribution to the previous boot, malformed tokens), boot diagnostic flags,
  IPv6 scope counts, help/invalid arguments, unconfirmed boards
  and exclusion of private addresses/serials/SSIDs; external-tool stderr/status
  on broken input pipes, large bidirectional streams and missing commands;
  required firmware must be nonempty regular data at its actual kernel search
  path (empty files, directories, dangling links and wrong-prefix entries fail);
  smoke command lines carrying no module block, menu/log evidence and exact expected exit
  status. Nothing touches devices.
- Installer software and package sources (`crates/tillyos/tests/overlay.rs`):
  - `every_overlay_script_has_a_test` fails when a script under the overlay's
    `usr/lib` has no test that names it. Add the test with the script.
  - The pre-pkgsel hook runs against Debian's real `tasksel-data` task list
    (`crates/tillyos/tests/fixtures`). It must mark GNOME, Xfce, the common
    desktop, standard, SSH server, ShellMate and the game pack to install without being
    shown (so tasksel asks nothing), keep laptop and language support
    automatic, survive a rerun, and name only packages on the DVD or built by
    TillyOS. The preseed must turn off network setup, NTP and the network
    mirror, select GDM, and no overlay hook may ask a question of its own.
  - The Xfce panel hooks run against Debian's real `xfce4-panel` default
    panel; Debian's layout must be recognised and the result stay balanced.
  - `fixtures_match_the_pinned_debian_packages` fails when a re-pin changes
    those packages: refresh the fixtures then.
  - Finish hooks that install packages must sort before Debian's
    `10apt-cdrom-setup`, which removes the medium as a source;
    `99tillyos-log.sh` must sort last.
  - Hooks for the Office collection, kernel hand-over, desktop audio, touchpad,
    installed-system Debian sources, the DVD medium mount, and the log writer
    across partitioning and its stop at the end.
  - The audio hook explicitly installs the shared ALSA UCM configuration even
    on a headless target. The DVD lock check requires the package, and target
    inspection checks that the installed profile's shared includes exist.
  - `test_answers_never_override_the_medium` (emulate.rs): the emulated
    installation may answer personal and disk questions only, never one the
    medium's `preseed.cfg` answers or the package source, so it installs the
    way a real installation does.

  These were checked by fault injection on 2026-12-04: dropping SSH or
  re-adding Cinnamon in the menu, showing standard as a checkbox, appending
  the collections twice, breaking the Xfce panel IDs, leaving the LibreOffice
  pin, dropping security updates, making the sources hook fatal, using
  another disk's ISO partition, stopping the log writer at partitioning,
  skipping the kernel metapackage check, ordering an installing hook after
  `10apt-cdrom-setup`, adding an untested hook and a test preseed choosing a
  mirror each failed a test.

`make test` also exercises test-image publication with a fake Docker build.
Build failure and checksum failure must preserve both saved images. A
successful build replaces the current image and rotates it to the previous
slot. The test also requires a visible warning when the Docker engine stops
answering during a build. The Magneton keyboard gate runs against fixtures to
verify that a generic VM can proceed, while Magneton requires both the bound
EC driver and the built-in keyboard before systemd can bless the slot. Emulated target
inspection also checks that the gate's helper and systemd drop-in reached the
installed system.

Focused lint covers the build scripts and the overlay hooks (see
`.github/workflows/magneton-checks.yml`). On Windows, `cargo test --locked -p
tillyos-cli` runs offline artifact selection, ZIP extraction, resume, range
validation and checksum tests.

### Rust gates

`make test` runs `make rust-check`, which CI runs in the pinned Debian container
on x86-64 and native ARM64:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

A migration ports the replaced component's tests, including failure paths, and
must pass the same Tier 2 checks as the code it replaces.

### Branding packages

`make test` checks that every wallpaper is listed in `branding/wallpapers.list`.
The arch-independent package build validates the GNOME override with
`glib-compile-schemas --strict`. `tillyos package test branding /packages` installs,
upgrades and removes the branding packages as root inside a disposable Debian 13
container only (it refuses to run elsewhere). CI runs it after the package build
on native ARM64 (x86-64 CI results are optional). The commands are in [Branding](docs/BRANDING.md#building-and-testing).
It does not show the theme on a display: GNOME, GDM and Plymouth rendering on
Magneton is Tier 3.

The application packaging workflow also tests partial APT archive publication.
Publishing a new application collection version must retain the exact bytes
of each previous package outside the update.

## Tier 2: construction and emulated installation

- `make installer-build OUTPUT=<new directory>` runs `tillyos installer validate`
  on every output: both GPT tables/CRCs, bounds, ChromeOS kernel attributes and
  developer-key signature, required signed command-line parameters, three Magneton
  DTBs, every FIT hash, kernel/module ABI, driver-declared firmware and exact
  overlay content/modes. The validation report identifies the image by filename
  and SHA256 so it stays usable after the artifact is downloaded.
- Building the DVD partition checks that every installation installs from
  the medium alone (`check_offline_installs` in
  [dvd.rs](crates/tillyos/src/dvd.rs)): with APT and only the staged archive
  as a source, it simulates the base system, every TillyOS package and the
  hooks' packages with GNOME and Xfce together (recommendations on, as
  tasksel installs), then `apt-get satisfy` of each TillyOS package's
  recommendations. A missing package stops the build.
- `tillyos test smoke <dir> <new test dir>` and `tillyos test install` verify
  the image's first signed ChromeOS kernel slot and extract the QEMU kernel
  and initramfs from it. A candidate directory containing the raw image is
  sufficient. Standard and diagnostic policy come from the signed command
  line in that slot.
- `tillyos test smoke <dir> <new test dir>` replaces the shell smoke test.
  Standard and text media get a 150-second diskless, networkless generic
  ARM64 QEMU boot that must reach both the d-i menu and language prompt. Diagnostic media use
  240 seconds and a newly copied regular-file USB medium; mtools refuses a
  nonempty FAT volume (no stale log evidence), then reads back a populated
  kernel log, module list and valid uptime of at least 30 seconds. Only the
  expected timeout exit code is accepted. Original image SHA256 must stay
  unchanged. `result.json` and console/log files remain in the test directory.
  No target disk or network is attached; no Depthcharge or physical Wi-Fi test.
- The smoke test and `tillyos test install` use a serial console, so d-i
  always selects its text frontend there: they exercise the graphical medium's
  text path only. The graphical frontend and the X-failure fallback are
  covered by the hook tests in `cargo test` and by the physical test plan.
  Text media (`--text`) are smoke-tested like standard media; `tillyos test
  install` still requires standard media.
- `tillyos test install <dir> <new test dir>`: d-i installation from a copy of
  the medium onto a new 24 GiB regular-file disk, run the way the Chromebook
  runs it. The kernel command line is the signed one with the real `kern_guid`,
  plus only the serial console and `cros_secure`: no `auto`, `priority` or
  preseed URL, so d-i runs at its default priority from the medium's own
  `preseed.cfg`. The test's personal, host-name and disk answers (random
  credentials) are appended to that `preseed.cfg` in an extra initrd archive;
  a question that neither answers waits until the timeout, as on the device.
  The guest has a network that reaches nothing; standard media never set it
  up. Powering off is not enough: the test accepts the hostname suggested by the medium's own preseed
  and checks that the installed hostname has the generated numeric suffix.
  From the target's `/var/log/installer` (saved as
  `installer-syslog.log`) the test requires that `dvd-medium.sh` mounted the
  medium, that no main-menu step failed, that `apt-setup-udeb` and `pkgsel`
  were loaded, that installer SSH was enabled only on media with the
  diagnostic log volume, and that `apt-cdrom-setup` set up the medium in
  the target's `sources.list` and disabled it again at the end, that
  tasksel ran, that the standard installation (GNOME and Xfce, GDM and
  LightDM, SSH server, ShellMate, the game pack and Software Centre) is installed, that no
  package is half-installed and that no TillyOS hook logged that it skipped
  its work. Wi-Fi is covered only by the physical test plan.
  A failure lists every problem found.
  Debian continues after an optional pre-pkgsel hook fails, so the test
  also rejects that warning for the TillyOS pre-pkgsel hook.
  (The earlier version used `auto=true
  priority=critical` with a preseed server and only looked for the power-off,
  so it could not see "Configure the package manager" failing on Magneton.)
  The medium copy must be byte-identical afterwards. The target inherits the
  same installed-system parameters as on hardware.
  The test initrd writes installer step names and package setup milestones
  to the serial console. On failure, check `result.txt` for the QEMU exit
  status, `console.log` for the last milestone, and `installer-syslog.log`
  if the target already contains a copy. CI reports the QEMU installation,
  target inspection and kernel update as separate steps.
  Only the standard variant is accepted, before any test files are created:
  diagnostic media deliberately write to TILLYOSLOG. Test their
  logger separately with a USB-storage boot and FAT readback.
  To watch a local run, follow `console.log` (d-i's text screen).
  On a medium with a diagnostic log volume, you can also set
  `TILLYOS_VM_SSH_PORT=<port>` and publish that port from the container.
  This forwards the port to installer SSH (user `installer`, password
  `tillyos`). The guest still reaches nothing outside. CI leaves it unset.
- `tillyos installer inspect-target <test dir> <reports>`: inspects the target
  without mounting: only the requested account, locked root, matching password
  hash, Debian kernel, MT8186 UCM profile, every `tillyos-basesystem` policy
  file at its packaged path (CPUFreq, DAMON_STAT, s2idle,
  EC sleep timeout, WirePlumber mic
  calibration, Xorg display),
  GNOME Camera launcher, `dkms` and matching headers, all
  overlay-declared DKMS modules in `updates/dkms`, Steelix override, top-row udev rule,
  pinned firmware, depthcharge-tools update hooks, fstab root UUID and a signed
  kernel slot whose command line names the new root and carries the installed
  command-line policy, including `console=tty0` and quiet logging. It also verifies
  the swap partition and its UUID entry in fstab, the on-disk `/tmp` policy,
  the absence of inherited diagnostic arguments, both desktops with GDM as
  the default display manager, Software Centre with no optional collection,
  and that no installation-only file is left (the package preferences and
  the filtered task list).
- `tillyos test kernel-update <test dir>`: requires a regular-file target from
  the emulated installation and boots a copy of the installed system
  (QEMU virt) from the slot the firmware would choose, with that slot's signed
  kernel, initrd and command line. It checks that the installed kernel runs and
  `depthcharge-tools.service` is enabled, and runs `depthchargectl bless` as that
  service does after a completed boot. It then runs Debian's `update-initramfs`
  and checks offline that the other slot is a one-shot try with higher priority,
  while the booted slot is unchanged and marked successful. On a target with a
  swap partition, it checks that zram and the partition are both active and zram
  has higher priority.
  A failure lists every problem with the slot states before and after. If the
  emulated boot itself fails, the error includes the last console lines.

None of these emulate Depthcharge or Magneton devices. Firmware fallback after a
failed boot, display, keyboard, Wi-Fi and storage on the real machine are Tier 3.

## Tier 3: real device

Use removable media first; keep the existing working installation and recovery
media. Post results on the GitHub issue the test belongs to, with the image
SHA256, and update the component's line in [HARDWARE.md](HARDWARE.md) if its
state changed. The exact test list is in
[DEBIAN-INSTALLER.md](docs/DEBIAN-INSTALLER.md#physical-test-plan).
Internal installation and firmware changes require explicit approval.
Close an issue only once its result is posted there.

Use the [hardware status](HARDWARE.md) and its linked issues for the
post-install checks and owner-attended tests. Capture the passive hardware
report before and after any approved power or kernel change. Keep the native
update and cold-boot results separate from the emulated slot-write result.
Use `dpkg --audit`, `apt-get -s check`, `systemctl --failed` and
`systemctl --user --failed` for local Debian consistency. Review the boot log
locally for firmware and probe failures. Query the graphics renderer and
physical boot slot separately from the passive report. Record only redacted
observations.

## Report template
- Advances (the issue's *Done when* item, and whether it is now met):
- Date:
- Commit / image SHA256 (for an existing installation: its installation date and `tillyos-*` package versions):
- Kernel:
- Environment / hardware:
- Tier and exact commands:
- Observed results (pass/fail/skip/not run/blocked):
- Remaining risk / recovery:
- Verdict: ready for next tier / not ready (reason)
- Next step:
- AI tool and model:

## Installer CI scope

Full image construction and QEMU installation checks run for installer inputs,
installer implementation, kernel support, and shared build infrastructure.
Routine application, branding, settings and service policy updates delivered
through APT use development and package build/install checks. Request a full
installer run explicitly when such a change affects boot, storage, installation,
or another system-critical integration. A package version bump alone does not
require an installer image.

The automatic paths are maintained in
[magneton-installer.yml](.github/workflows/magneton-installer.yml).

## Desktop responsiveness

Build the optional Rust example on the development host. Copy the same binary
to each test system. For an ARM64 Chromebook use the following target.

```sh
rustup target add aarch64-unknown-linux-musl
CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld cargo build --locked \
  -p tillyos --release --example responsiveness --target aarch64-unknown-linux-musl
# target/aarch64-unknown-linux-musl/release/examples/responsiveness
```

Run as the desktop user. Each JSON line records metadata, a phase or a workload
result. The probe runs 20 times before and after a finite background command,
and every 250 ms after the previous probe finishes during that command. Use
read-only probes with a timeout. The following examples use Bash and GNOME.

```sh
probe=(gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell
       --method org.freedesktop.DBus.Peer.Ping --timeout 2)
./responsiveness "${probe[@]}" > control.jsonl
./responsiveness "${probe[@]}" --during apt-cache dumpavail > apt.jsonl
./responsiveness "${probe[@]}" --during --storage "$HOME" > sync.jsonl
./responsiveness dd if=/usr/bin/bash iflag=direct bs=4K count=1 status=none \
  --during --storage "$HOME" > concurrent.jsonl
for high in 96 32 32 96 32 96; do
  ./responsiveness "${probe[@]}" --during --memory-high "$high" >> "memory-$high.jsonl"
done
avail=$(awk '/^MemAvailable:/ {print int($2 / 1024)}' /proc/meminfo)
./responsiveness "${probe[@]}" --during --pressure $((avail + 512)) > pressure.jsonl
```

The storage workload syncs 32 temporary 64 KiB writes on the chosen filesystem.
The direct read includes process startup. Check the filesystem supports direct
I/O. The memory workload uses a transient user scope on cgroup v2 with a
128 MiB maximum. It copies the first MiB of dpkg status 48 times, then touches
each 4 KiB chunk. Check scope swap bytes and active swap devices before
attributing costs to ZRAM. Compare scope system CPU time between limits.
It includes reclaim and faults. The effective compression ratio includes
allocator overhead.

The pressure workload pushes the rest of the desktop into swap. It holds the
given number of MiB in a user scope whose own pages cannot be swapped, keeps
them in use for 10 s, then exits, and the recovery phase records how quickly
the desktop answers again. It refuses a size that would leave less than
1 GiB of RAM, or one that would fill more than half of the free zram (or,
without zram, of the free swap), so it never reaches the eMMC overflow swap. Choose the size from
MemAvailable just before the run: 512 MiB above it gives moderate pressure.
Compare `workingset_refault_anon` and `pswpin` in the recovery phase, and the
`step_16m` allocation times, which include direct reclaim. The metadata line's
`config` records swap devices and priorities, zram size, MGLRU, dirty limits,
the eMMC scheduler and root mount options, so runs on a standard Debian
installation can be told apart. PSI totals are cumulative microseconds. Subtract the
before value from the after value and divide by phase duration.

Use at least three runs per condition, alternating order, with the same desktop,
power profile, brightness, temperature range, apps, tab set and cache state.
For idle memory let the desktop settle first and compare MemAvailable. Use
separate boots for boot and login measurements. User manager to graphical
target is a session startup proxy and can include lingering. Missing data is
null. Compare p95 with background duration and inspect recovery samples.

For Plasma or Xfce substitute a responding session bus peer. For application
startup use a command that exits at a known ready signal and cleans up its
instance. A launcher returning or a Shell ping cannot measure first paint.
Open [the local browser test](tools/browser-latency.html) in the foreground
to time filtering through two animation frames with identical background tabs.
