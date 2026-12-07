# Releasing TillyOS

Each **major version** (1.0.0, 2.0.0, …) gets a new installation image,
built on GitHub Actions and published as a GitHub release. Between major versions,
fixes reach installed systems as package updates through the TillyOS APT
archive and Debian's own updates. A minor or patch image release
(`1.1.0`, `1.0.1`) uses the same steps when a new image is worth it.

Only publish an image after it has been tested on the hardware.

## Beta releases (0.Y.Z)

Any version with major number 0 (for example `0.5.0`) is a **beta, live-testing
release**. The release workflow treats it differently:

- The image keeps the 128 MiB `TILLYOSLOG` diagnostic log volume (the same
  `--debugvol` build as `make installer-build`), so testers can attach
  installer logs to bug reports. A 1.0 or later release ships without it.
- It is published as a GitHub **pre-release** titled `TillyOS X.Y.Z (beta)`,
  never marked as the latest release. Its notes start with a beta warning and
  explain how to collect the logs.

The steps below are the same for betas. The beta still needs its hardware
smoke test, but known gaps are acceptable when they are listed under
*Known issues* in the CHANGELOG section.

## Before the release

1. **Test** the image you intend to release on a Magneton Chromebook: install,
   boot, log in, Wi-Fi, sound, suspend and a kernel update
   ([DEBIAN-INSTALLER.md](DEBIAN-INSTALLER.md) has the physical test plan).
   Record limitations in the changelog.
2. **Version** the core Debian packages independently when their contents
   change. Add a `debian/changelog` entry using `YYYY.M.D.N`, with `N` starting
   at 1 each UTC day. The installer release uses its own `X.Y.Z` version.
3. **Release notes:** rename `## Unreleased` in [CHANGELOG.md](../CHANGELOG.md)
   to `## X.Y.Z` (the script uses that section, up to the next `## ` heading,
   as the release notes) and add a new empty `## Unreleased` above it. The
   notes are read on the release page, so write a short summary for users
   (what is new, known issues) and use absolute links
   (`https://github.com/macg4dave/TillyOS/blob/vX.Y.Z/…`): relative links break there.
4. **Commit and push** to `main`. The release is built from `main` as it is
   when the workflow starts.
5. Check redistribution rights and notices for anything new on the medium
   (vendor applications such as Google Chrome and VS Code are redistributed
   as their vendors publish them).

## Building and publishing

Releases are built and published by the
[Release workflow](../.github/workflows/release.yml) on GitHub's native ARM64
runners. Nothing is built or uploaded from your computer. Start it from the
**Actions → Release → Run workflow** page, or:

```sh
gh workflow run release.yml -f version=1.0.0             # build and publish
gh workflow run release.yml -f version=1.0.0 -f draft=true   # publish as a draft to check first
gh run watch                                             # follow it
```

The workflow runs three jobs, each with its own time limit: `build` (steps 1
and 2, and the beta smoke test), `install` (step 3, up to six hours under
emulation) and `publish` (steps 4 to 6, the only job that can write to the
repository). Each starts only if the one before it passed, and the image
passes between them as an artifact checked against the build's `SHA256SUMS`.
It takes from about an hour to several hours. It:

1. Refuses a version whose tag or release already exists, then checks the
   installer version against `CHANGELOG.md`
   (`tillyos release check X.Y.Z`).
2. Builds the TillyOS, application and ShellMate packages and the installer
   image with its structural validation: the same steps as the
   [installer candidate workflow](../.github/workflows/magneton-installer.yml),
   using freshly fetched build inputs and no GitHub Actions caches. A beta
   keeps the `TILLYOSLOG` log volume.
3. Tests the image in emulation: a full Debian Installer installation onto a
   throwaway disk, target inspection and a kernel update (and, for a beta, the
   installer smoke test with log readback). Their logs are kept as the
   `release-emulated-install-logs` artifact.
4. Prepares the release files (`tillyos release prepare`): the compressed image
   `tillyos-X.Y.Z-magneton-dvd-arm64.img.zst`, the build report, the pinned
   source list and `SHA256SUMS` (for the decompressed image too). GitHub
   accepts files under 2 GiB only; a larger image is split into
   `.zst.partNN` files and the notes explain how to join them.
5. Attests the files' build provenance, so anyone can check a download with
   `gh attestation verify <file> --repo macg4dave/TillyOS`.
6. Creates the tag `vX.Y.Z` at the built commit and publishes the release
   (marked latest, or as a pre-release for a beta; a draft if asked).

If a step fails, nothing is published. Fix the problem, push, and run the
workflow again. If a draft turns out to be wrong, delete it with
`gh release delete vX.Y.Z --cleanup-tag` before running it again.

### Building locally (fallback)

If GitHub Actions is unavailable, `make release VERSION=X.Y.Z` (or
`cargo run --locked --release --bin tillyos -- release X.Y.Z [--dry-run]`)
does the same build on a Linux or Windows computer with Docker, from a clean
clone of the pushed `HEAD`, and asks before it tags and uploads. It does not
run the emulated tests or attest the files, and uploading a 3–4 GB image from
a home connection can take hours.

## After the release

- The TillyOS packages of the release reach the APT archive through the
  package workflows on `main` (see [APPS.md](APPS.md)); check
  `apt policy tillyos-tools` on an installed system shows the corresponding
  core package version from `debian/changelog`.
- Verify the published files from a different computer:

  ```sh
  sha256sum --check --ignore-missing SHA256SUMS
  gh attestation verify tillyos-X.Y.Z-magneton-dvd-arm64.img.zst.part00 --repo macg4dave/TillyOS
  ```

- Post an announcement in the Discussions **Announcements** category that
  links to the release, and, for a beta, pin a feedback issue that lists what
  to test.
- Update the user-facing [release highlights](WHATS-NEW.md), the readme's short release summary, and the [download](DOWNLOAD.md) and [installation](INSTALL.md) pages when release channels, image names or requirements change. Keep release-specific limitations in the changelog and hardware results in HARDWARE.md.

## Triage

New issues arrive labelled `needs-triage` by the issue forms. For each one:
add an area label (`area: …`), confirm or close it, then remove
`needs-triage`. Add `beta-feedback` to anything found by beta testers, and
put fixes planned for the next image in its milestone. Fixes that only need
a package update go out through the APT archive without a new image.
