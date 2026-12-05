# Magneton kernel releases

APT follows the `tillyos-kernel-magneton` metapackage. The signed TillyOS archive
provides the reviewed Debian image, modules, headers and build tools.
The metapackage also carries the matching audio and SVS DKMS sources. APT can
continue updating ordinary Debian packages while a kernel candidate is under
test. Kernel security updates use the same release path.

## Existing installations

After the baseline appears in the signed TillyOS archive, refresh APT and
simulate the transition before applying it. The running kernel and its
versioned image and modules should stay installed.

```sh
sudo apt update
apt -s install tillyos-kernel-magneton linux-base-arm64- linux-image-arm64- linux-modules-arm64- linux-headers-arm64-
sudo apt install tillyos-kernel-magneton linux-base-arm64- linux-image-arm64- linux-modules-arm64- linux-headers-arm64-
sudo rm -f /etc/apt/preferences.d/tillyos-kernel-backports
apt policy tillyos-kernel-magneton
```

On a machine already running a newer kernel than the published baseline,
review the resulting package versions and boot slots before migrating.

## Make a candidate

The release workflow checks the signed Debian and TillyOS APT indexes daily.
It also runs when the kernel inputs change on `main`. A newer Debian build is
reported for review. An unpublished, reviewed version on `main` starts the
candidate pipeline automatically.

1. Update the installer kernel and DVD locks for the Debian build under review.
   Update the exact dependencies in `debian/control`, review the DKMS sources
   against that kernel, and increment the package version in
   `debian/changelog`. Keep fixes whose upstream equivalents are still absent.
   Bump the DKMS module version whenever its source or patches change.
2. Open the **Magneton kernel release** run. It checks the APT policy, builds
   the package, verifies the Debian packages against the DVD lock and builds
   the DKMS modules against the candidate headers. It uploads
   `magneton-test-apt`, a complete APT repository signed with a temporary key
   whose public half is included in the artifact.
3. When you want to test a candidate, ask Codex to install and test its GitHub
   run on the local Magneton. This is a manual invocation and reboots the
   Chromebook. A completed GitHub build only stages packages.
4. Read the local report and record a pass or fail. Publishing requires a
   passing verdict for the same run attempt and SHA-256 package manifest,
   plus approval of that run's **magneton-hardware** deployment. A failed
   verdict rejects the deployment. Ordinary application releases use their
   usual workflow.

The Magneton package checks for the built-in keyboard before Debian's
Depthcharge service marks the boot successful. If the keyboard is missing, the
trial stays unblessed and can fall back on the next reboot. The physical test
also checks the keyboard and returns to the prior slot if hardware validation
fails.

## LAN test controller

Run from the checkout on a Windows or Linux controller with GitHub CLI, curl,
tar, SSH and SCP. The dedicated Magneton needs noninteractive `sudo` for the
boot tests, `mesa-utils` and `v4l-utils` for the GPU and webcam checks, and
`wireplumber`, `pipewire-bin` and an active PipeWire session for the SSH
user's audio check. The controller checks for the required device commands
before installing the candidate.

Build `tillyos` from this checkout for Linux ARM64 and pass that executable
to the controller so it can upload the matching device and audio checks. Cross-compile it
in the `cross-package` container from the checkout root (native speed, no ARM64
emulation):

```sh
docker build --target cross-package -f docker/Dockerfile -t tillyos-cross-package:trixie .
docker run --rm -v "${PWD}:/workspace" -w /workspace -e CARGO_HOME=/workspace/build/cargo -e CARGO_TARGET_DIR=/workspace/build/target-cross -e CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc tillyos-cross-package:trixie cargo build --locked --release --target aarch64-unknown-linux-gnu -p tillyos-cli
cargo run --locked -p tillyos-cli -- magneton test 123456 dave@magneton-test /path/to/magneton_key build/target-cross/aarch64-unknown-linux-gnu/release/tillyos
```

The controller verifies the package manifest, asks APT to install the exact
candidate package version from a temporary signed source, checks the trial
boot and exercises one-shot firmware fallback. It
plays a short test tone through the internal speakers at 100% system volume
while measuring the tone on the internal microphone, then restores the prior
volume and mute setting. No recording is retained. Reports and the structured
test result are under `build/magneton-hardware/<run-id>/attempt-<n>/`. The device
needs physical recovery if it hangs before SSH returns. If the controller is
forcibly stopped before it reaches the device, remove the attempt's empty
`controller.lock` directory after confirming no controller is still running.
If `hardware.log` exists, inspect the device and report before retrying.

```sh
cargo run --locked -p tillyos-cli -- magneton verdict 123456 pass
cargo run --locked -p tillyos-cli -- magneton verdict 123456 pass --deploy
cargo run --locked -p tillyos-cli -- magneton verdict 123456 fail
```

Use the first command to record a pass without publishing, the second to mark
it passed and publish, or the third to reject it. An in-place Debian revision
can share an ABI with the old kernel, so both boot slots may share the on-disk
modules. Review the rollback outcome before deploying that kind of update.
