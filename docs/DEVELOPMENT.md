# TillyOS development

TillyOS builds one thing: a Debian 13 ARM64 Debian Installer image for the
Lenovo IdeaPad Slim 3 Chromebook 14M868 (Magneton). Construction is unprivileged
and works on regular files only; no loop devices, mounts or physical disks.
What the image contains and why is in [DEBIAN-INSTALLER.md](DEBIAN-INSTALLER.md).

TillyOS code is written in Rust ([RUST.md](RUST.md)): the Cargo workspace in
`crates/` provides the `tillyos` command (installer acquire, build, validate and
target inspection). Remaining Python and shell tools move to Rust when they next
need a functional change. The development container provides Debian trixie's
`rustc`, `cargo`, `clippy` and `rustfmt`; Cargo downloads and build output go
to ignored `build/cargo` and `build/target`.

## Local development (Windows, WSL2 or Linux)

Use Docker Desktop's Linux engine on Windows/WSL2, or Docker Engine + Compose on
Linux. From the repository root:

```
docker compose build dev vm
docker compose run --rm -T dev make test
docker compose run --rm -T dev make installer-build OUTPUT=build/images/tillyos-installer
```

The Debian 13 base is pinned by digest in docker/Dockerfile; tool packages are
listed in tools/build-packages.txt and their installed versions are recorded in
each build's `reports/host-packages.tsv`. Set `DEV_PLATFORM=linux/arm64` on an
ARM64 host (default `linux/amd64`). The development container runs as UID 1000,
drops all capabilities and mounts no devices or Docker socket.

Pinned Debian inputs are cached under ignored `build/images/` (the official d-i
image as `debian-installer-<version>/`, firmware under `dependencies/`) and are
re-verified against the locks on reuse. An existing output directory is refused;
choose a new `OUTPUT`. Generated images never go into Git or Git LFS.

## Emulated installation tests

The `vm` image adds QEMU. These tests boot Debian's installer kernel on QEMU's
generic `virt` machine (not Depthcharge, not Magneton hardware) with newly created
regular-file disks inside the `vm` container's Docker volume:

```
docker compose run --rm -T vm bash tests/installer-smoke.sh build/images/tillyos-installer
docker compose run --rm -T vm build/target/release/tillyos test install build/images/tillyos-installer /vm/install-1
docker compose run --rm -T vm build/target/release/tillyos installer inspect-target /vm/install-1 /vm/install-1/reports
docker compose run --rm -T vm build/target/release/tillyos test kernel-update /vm/install-1
```

The `tillyos` binary used here is the one `make installer-build` compiled in
the dev container (the `vm` container mounts the checkout read-only).
`tillyos test install` needs network access to deb.debian.org and takes roughly
30–90 minutes under TCG emulation. It uses a random password whose hash stays in
the private test directory. See TESTING.md for what each test does and does not prove.

## Native ARM64 GitHub Actions

`.github/workflows/magneton-installer.yml` runs on the free `ubuntu-24.04-arm`
runner: safe gate, construction, generic smoke, full emulated installation,
target inspection and the emulated kernel-update test. It uploads the compressed
image, SHA256SUMS and reports for seven days. Trigger it from the Actions tab
(workflow_dispatch) or by committing a change to `.github/installer-build-request`.

## Downloading a CI image on Windows

```
python tools/images.py download --run-id <run-id>
python tools/images.py decompress build/images/github-<run-id>
```

Without `--run-id` the latest successful unexpired installer run on `main` is used.
The downloader verifies GitHub's artifact SHA256 and the compressed-image checksum;
decompression publishes the raw `.img` only after its raw SHA256 matches. The raw
`.img` is the Rufus input.
