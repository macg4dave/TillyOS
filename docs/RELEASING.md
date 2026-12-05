# Releasing TillyOS

Each **major version** (1.0.0, 2.0.0, …) gets a new installation image,
built locally and published as a GitHub release. Between major versions,
fixes reach installed systems as package updates through the TillyOS APT
archive and Debian's own updates. A minor or patch image release
(`1.1.0`, `1.0.1`) uses the same steps when a new image is worth it.

Only publish an image after it has been tested on the hardware.

## Beta releases (0.Y.Z)

Any version with major number 0 (for example `0.5.0`) is a **beta, live-testing
release**. `tillyos release` treats it differently:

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
2. **Version** the TillyOS packages: add a `debian/changelog` entry for exactly
   `X.Y.Z` (no `~dev` suffix), for example `dch -v 1.0.0 "TillyOS 1.0.0."`.
3. **Release notes:** rename `## Unreleased` in [CHANGELOG.md](../CHANGELOG.md)
   to `## X.Y.Z` (the script uses that section, up to the next `## ` heading,
   as the release notes) and add a new empty `## Unreleased` above it. The
   notes are read on the release page, so write a short summary for users
   (what is new, known issues) and use absolute links
   (`https://github.com/macg4dave/TillyOS/blob/vX.Y.Z/…`): relative links break there.
4. **Commit and push** to `main`. The script releases the commit `HEAD` names
   and refuses one that is not on GitHub.
5. Check redistribution rights and notices for anything new on the medium
   (vendor applications such as Google Chrome and VS Code are redistributed
   as their vendors publish them).

## Building and publishing

On the build computer (Linux, or Windows with Docker Desktop), with Rust and
git installed and logged in with `gh auth login` as an account that can push
to the repository:

```sh
DRY_RUN=1 make release VERSION=1.0.0   # build and prepare only
make release VERSION=1.0.0             # build, confirm, tag, publish
```

Without `make`:
`cargo run --locked --release --bin tillyos -- release 1.0.0 [--dry-run]`.

`tillyos release` ([release.rs](../crates/tillyos-cli/src/release.rs)):

1. Checks the version against `debian/changelog` and `CHANGELOG.md`, that the
   commit is on GitHub, and that neither the tag nor the release exists.
2. Clones that commit into `build/release/vX.Y.Z/source`. Uncommitted changes
   in the checkout are never built. Pinned downloads in `build/downloads` and the
   Cargo registry are shared with the checkout.
3. Builds the TillyOS, application and ShellMate packages (`cross-packages`
   container, native speed) and then the installer image with its structural
   validation (ARM64 development container), the same as `make packages` and
   `make installer-build DEBUGVOL=`. About 30–60 minutes.
4. Prepares `build/release/vX.Y.Z/assets`: the compressed image
   `tillyos-X.Y.Z-magneton-dvd-arm64.img.zst`, the build report, the pinned
   source list and `SHA256SUMS` (for the decompressed image too). GitHub
   accepts files under 2 GiB only; a larger image is split into
   `.zst.partNN` files and the notes explain how to join them.
5. Asks for confirmation, then creates the annotated tag `vX.Y.Z`, pushes it
   and publishes the release with `gh release create` (marked latest, or as a
   pre-release for a beta). gh uploads every file before the release becomes
   visible.

If the confirmation is declined or an upload fails, the files stay in
`build/release/vX.Y.Z/assets`. After a failed upload, delete the incomplete
release and tag on GitHub (`gh release delete vX.Y.Z --cleanup-tag`) and run
the script again.

## After the release

- The TillyOS packages of the release reach the APT archive through the
  package workflows on `main` (see [APPS.md](APPS.md)); check
  `apt policy tillyos-tools` on an installed system shows `X.Y.Z`.
- Start the next development version in `debian/changelog`
  (`X.Y.(Z+1)~dev1`).
- Verify the published files from a different computer:

  ```sh
  sha256sum --check --ignore-missing SHA256SUMS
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
