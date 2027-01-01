# TillyOS development

TillyOS builds one thing: a Debian 13 ARM64 Debian Installer image for the
Lenovo IdeaPad Slim 3 Chromebook 14M868 (Magneton). Construction is unprivileged
and works on regular files only; no loop devices, mounts or physical disks.
What the image contains and why is in [DEBIAN-INSTALLER.md](DEBIAN-INSTALLER.md).

TillyOS code is written in Rust ([RUST.md](RUST.md)): the Cargo workspace in
`crates/` provides the `tillyos` command (installer acquire, build, validate and
target inspection). Remaining Python and shell tools move to Rust when they next
need a functional change. The development container provides Debian trixie's
Rust 1.96 (`rustc-web`, `cargo-web`, `rust-web-clippy` and `rustfmt-web`);
Cargo downloads and build output go to ignored `build/cargo` and `build/target`.

## Native development on Debian 13 ARM64

On TillyOS, install **TillyOS build tools** from **Development** in TillyOS
Software Centre, or install `tillyos-apps-dev` with APT. The collection includes the native toolchain,
Debian packaging and installer-image tools, Docker Compose and ARM64 QEMU.

Install the repository's Debian toolchain and build dependencies from the
checkout root on a development box:

```
sudo apt-get update
xargs -r sudo apt-get install --no-install-recommends build-essential < tools/build-packages.txt
make build
make test
```

`make build` compiles the release CLI to `target/release/tillyos` with the
locked Cargo dependencies. Use the container workflow below to construct
installer media or run emulated installations.
`--help` and `-h` show usage for the `installer`, `test` and `hardware`
command groups and their subcommands.

For standalone image validation from a native checkout, include `/usr/sbin`
in the invoking user's `PATH` if `modprobe` is missing. The validator uses
kmod for alias and dependency queries against the extracted installer modules.

## Docker development on ARM64 and x86-64

Use Docker Desktop's Linux engine on Windows/WSL2, or Docker Engine + Compose on
Linux. From the repository root:

```
docker compose build dev vm
make docker-test
docker compose build packages
docker compose run --rm -T packages
docker compose run --rm -T dev make installer-build OUTPUT=build/images/tillyos-installer
```

The Debian 13 base is pinned by digest in docker/Dockerfile; tool packages are
listed in tools/build-packages.txt and their installed versions are recorded in
each build's `reports/host-packages.tsv`. Every service runs on the Docker
engine's own architecture. ARM64 emulation is used only where ARM64 code has
to execute: QEMU's emulated installation tests and the install tests of ARM64
packages. Building the ARM64 packages and the installer image needs no ARM
CPU, so it never runs under emulation (`cross-packages` below; every image
tool is told its target).
The development container runs as UID 1000,
drops all capabilities and mounts no devices or Docker socket.

The `packages` service runs `tillyos package build`, which builds from a
temporary copy of the checkout with file modes taken from Git's index.
Docker Desktop shows every file of a Windows checkout as executable, and
debhelper would run `debian/*.install` as a script. The copy links back
to `build/`, so the Cargo cache and `build/packages/` stay in the checkout.
Stage a new executable script with `git add --chmod=+x` on Windows.

On an x86-64 host, `packages` builds x86-64 packages; the `cross-packages`
service builds the ARM64 packages the installer needs. It runs natively on
the engine's architecture and cross-compiles with Debian's
`crossbuild-essential-arm64` and `libstd-rust-web-dev:arm64`
(`dpkg-buildpackage --host-arch=arm64`), not under emulation:

```
docker compose build cross-packages
docker compose run --rm -T cross-packages
```

A cross build skips the Rust tests, since its binaries cannot run on the
build host. Run `make docker-test` for those. Native ARM64 builds, including
CI, still run them during packaging. The installer build itself
(`make installer-build`) runs in the native `dev` container.

### Test images

For an image to try on the Chromebook, run `make test-image` on the host
(Linux or Windows, with Docker and Rust); without `make`, run
`cargo run --locked --release --bin tillyos -- dev test-image`. It builds
the packages with `cross-packages` and then the installer image in the
native `dev` container, with no ARM64 emulation, from the working tree as it
is, uncommitted edits included. Cargo's home, the Cargo target directories
and the Debian download cache (with the DVD tree built from it) live in Docker
volumes (`tillyos-cargo`, `tillyos-target-*`, `tillyos-downloads`), not in the
checkout: on Docker Desktop every file operation on a bind-mounted Windows or
macOS directory crosses into the host, which left Cargo waiting on the file
system with most cores idle. The volumes persist, so a rebuild compiles only
what changed; the first run seeds `tillyos-downloads` from `build/downloads`.
`docker volume rm` them to start cold. The image goes
to `build/images/tillyos-test` with the TILLYOSLOG log partition;
`build/images` holds only images, and Debian downloads stay in
`build/downloads`. Only the newest image is kept: the old one is deleted once the new one is built and
checked (a failed build leaves it), and work directories left by interrupted
builds are deleted when the next build starts. Progress is shown live: steps
stamped with the elapsed time, full Docker and Cargo output, the installer
build's stages with their elapsed time, and a heartbeat every minute with the
container's CPU and memory. If Docker stops answering, the heartbeat warns you
to restart Docker Desktop. Releases never use this path:
`make release` always builds from a clean clone ([RELEASING.md](RELEASING.md)).

On Windows, `docker compose build` (recent Compose releases build through
Buildx bake) can stop with `additional privileges requested: pass
"--allow=fs.read=docker\\Dockerfile"`: bake checks the Windows path to
the Dockerfile. Build the same images with `docker build`, which Compose
then runs as they are:

```
docker build --target dev -f docker/Dockerfile -t magneton-dev:trixie .
docker build --target vm -f docker/Dockerfile -t magneton-vm:trixie .
docker build --target tools-package -f docker/Dockerfile -t tillyos-package:trixie .
docker build --target cross-package -f docker/Dockerfile -t tillyos-cross-package:trixie .
```

In Git Bash on Windows, run `export MSYS_NO_PATHCONV=1` before the `docker`
commands in these docs. Otherwise Git Bash rewrites `-v "$PWD:/workspace"` as a
Windows path list, and Docker mounts the wrong directory and creates an empty
`TillyOS;C` folder beside the checkout. Container paths such as `/vm/smoke-1`
are rewritten too. PowerShell and the `tillyos` tool's own Docker commands are
not affected.

Pinned Debian inputs are cached under ignored `build/downloads/` (the official d-i
image as `debian-installer-<version>-<raw SHA256 prefix>/`, firmware, kernel and
DVD packages beside it), apart from the images in `build/images/`, and are
re-verified against the locks on reuse. The official d-i check verifies the
upstream checksum record, the raw image size and the hashes of both image
formats. Package downloads stage separately and use a hard link on the cache
filesystem to publish a verified file without replacing an existing entry.
Concurrent acquisitions of the official d-i image
verify and reuse the first published directory. An existing output directory is refused;
choose a new `OUTPUT`. Generated images never go into Git or Git LFS.

## Emulated installation tests

The `vm` image adds QEMU. These tests boot Debian's installer kernel on QEMU's
generic `virt` machine (not Depthcharge, not Magneton hardware) with newly created
regular-file disks inside the `vm` container's Docker volume:

```
docker compose run --rm -T vm build/target/release/tillyos test smoke build/images/tillyos-installer /vm/smoke-1
docker compose run --rm -T vm build/target/release/tillyos test install build/images/tillyos-installer /vm/install-1
docker compose run --rm -T vm build/target/release/tillyos installer inspect-target /vm/install-1 /vm/install-1/reports
docker compose run --rm -T vm build/target/release/tillyos test kernel-update /vm/install-1
```

The `tillyos` binary used here is the one `make installer-build` compiled in
the dev container (the `vm` container mounts the checkout read-only).
`tillyos test install` gives the VM no internet (every package comes from the
DVD medium; the test answers ride in the initrd) and takes roughly
30–90 minutes under TCG emulation. It uses a random password whose hash stays in
the private test directory. See TESTING.md for what each test does and does not prove.

## Debian device-side tools package

`tillyos hardware report` is also shipped as the `tillyos-tools` Debian package;
the Chromebook does not need Cargo or a source checkout. It runs without root
and collects passive inventory only (see HARDWARE.md). There are no services or
maintainer scripts. Do not install development packages on the owner's existing
system without separate authorisation.

Build using standard debhelper/dpkg in the optional disposable container. Fetch
the locked Cargo dependencies first; package compilation and tests run offline.
The output-parent mount keeps `.deb`, `.buildinfo` and `.changes` under ignored
`build/packages/`. Build architectures sequentially when sharing a checkout,
because debhelper uses one staging directory.

```
docker build --target tools-package -f docker/Dockerfile -t tillyos-package:trixie .
mkdir -p build/packages
docker run --rm -v "$PWD:/workspace" tillyos-package:trixie cargo fetch --locked
docker run --rm --cap-drop ALL --security-opt no-new-privileges \
  -v "$PWD/build/packages:/workspace" -v "$PWD:/workspace/source" \
  -w /workspace/source -e CARGO_HOME=/workspace/source/build/cargo \
  tillyos-package:trixie dpkg-buildpackage --build=binary --no-sign
```

Build the ARM64 device package with `cross-packages` on an x86-64 host, or
natively on an ARM64 host.
Development CI tests package construction, unprivileged report execution and
installation/removal in disposable containers on native ARM64 and x86-64.
Package lifecycle tests do not install an OS or validate Magneton functionality.

## GitHub Actions: what runs when

Each change runs the checks that can break because of it. Packages reach
installed systems through APT, so a package change is tested as a package and
does not rebuild the installer image.

| Workflow | Pull requests that change | Takes |
| --- | --- | --- |
| [Validate](../.github/workflows/validate.yml) | anything (repository check, Markdown, SVG, shell) | 1 min |
| [Security checks](../.github/workflows/security.yml) | anything, and weekly: workflow audit with zizmor (findings in the Security tab), RustSec advisories for `Cargo.lock` with cargo-deny, and dependency review of new dependencies | 2 min |
| [Development checks](../.github/workflows/magneton-checks.yml) | anything but documentation: shell lint and settings data first, then Rust tests on x86-64 and ARM64, hook tests, Debian package build, install, upgrade and removal | 15 min |
| [Kernel](../.github/workflows/magneton-kernel.yml) | the kernel package, its APT policy, the kernel or DVD lock, or a DKMS tree: APT policy test, then build the packages and compile every DKMS tree against the pinned kernel | 20 min |
| [Application collections](../.github/workflows/apps.yml), [ShellMate](../.github/workflows/shellmate.yml), [TillyOS Game Pack](../.github/workflows/games.yml) | their own package sources or workflow | 5 min |
| [DVD installer candidate](../.github/workflows/magneton-installer.yml) | the installer itself (hooks, preseed, partitioning, installer and DVD locks, image builder, emulated test, build container) and the kernel package's boot hooks and APT pinning. Three jobs: `checks` (`make test`) beside `build` (packages with `nocheck`, image, smoke test; the text medium only outside pull requests), then `install` (emulated installation, target inspection, kernel update) on the image `build` produced once both pass | 1 h + 1.5 h, install up to 6 h |

On `main`, [core packages](../.github/workflows/core-packages.yml), the kernel,
application, ShellMate and game pack workflows publish to the APT archive when their
version is new, one publish at a time. The [Release](../.github/workflows/release.yml)
workflow rebuilds and tests the image from everything and creates a draft
release, which [Publish release](../.github/workflows/release-publish.yml)
publishes after the hardware test. A new push to a pull
request cancels its older runs; runs on `main` always finish.
[OpenSSF Scorecard](../.github/workflows/scorecard.yml) scores the repository's
security practices on `main` and weekly, and reports to the Security tab.

`.github/workflows/magneton-installer.yml` runs on the free `ubuntu-24.04-arm`
runner: safe checks, ARM64 package build, image construction, generic smoke,
full emulated installation, target inspection and the emulated kernel-update
test. Pull requests that change installer inputs run the offline installation
with the GNOME desktop selection and upload reports. To produce a downloadable
candidate, trigger the workflow from the Actions tab (workflow_dispatch) or commit a change to
`.github/installer-build-request`. Candidate images and SHA256SUMS are retained
for seven days.

## Downloading a CI image on Windows

Run from the checkout with Rust, curl and an authenticated GitHub CLI.
Decompression uses the Docker development image on Windows and `zstd` on Linux.

```
cargo run --locked --bin tillyos -- image download --run-id <run-id>
cargo run --locked --bin tillyos -- image decompress build/images/github-<run-id>
```

Without `--run-id` the latest successful unexpired installer run on `main` is used.
Pass `--reports-only` to fetch reports through HTTPS range requests.
The downloader verifies GitHub's artifact SHA256 and the compressed-image checksum;
decompression publishes the raw `.img` only after its raw SHA256 matches. The raw
`.img` is the Rufus input.

To retrieve the checksums and verification reports on their own, use the
`tillyos-magneton-installer-reports` artifact on the run page or download it
with authenticated GitHub CLI:

```
gh run download <run-id> --name tillyos-magneton-installer-reports --dir build/reports/github-<run-id>
```

The reports describe the CI candidate. Use the full download and image checksum
checks to verify a local image. For older runs without the reports artifact,
the full download includes the reports under `reports/`.
