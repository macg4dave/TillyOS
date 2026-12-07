# Application collections

Optional Debian metapackages that install curated applications on TillyOS
(ARM64, Debian 13). The applications come from Debian, or from their vendors.
TillyOS maintains only the selection. On Debian's **Software selection**
screen, choose any of the internet, media, office, system tools and
development collections from the TillyOS archive. Select the first four
to get the same applications as the `tillyos-apps` bundle.
During installation, LibreOffice is included through the TillyOS office
collection. Selecting a Debian desktop task alone skips LibreOffice.

| Package | Installs |
| --- | --- |
| `tillyos-apps` | internet, media, office and tools |
| `tillyos-apps-full` | `tillyos-apps` and `tillyos-apps-dev` |
| `tillyos-apps-internet` | Firefox ESR, Thunderbird, Transmission, Remmina |
| `tillyos-apps-media` | VLC, GIMP, Inkscape, Audacity, Shotcut |
| `tillyos-apps-office` | LibreOffice Writer, Calc and Impress, Document Scanner, Xournal++, KeePassXC |
| `tillyos-apps-tools` | curl, wget, htop, vim, jq, tmux, ripgrep, fzf and other CLI tools; GParted, Disks, Disk Usage, Backups; Flatpak, Flatseal |
| `tillyos-apps-dev` | Rust, Cargo, Clippy, rustfmt, build-essential, Git, GitHub CLI, Debian packaging and installer image tools, Docker Compose and Buildx, ARM64 QEMU, and general development tools |
| `tillyos-apps-extra` | Google Chrome and VS Code (vendor repositories), Flathub apps |
| `tillyos-repo-google-chrome`, `tillyos-repo-vscode` | the vendor's APT repository |

The standard collections install applications from Debian 13's archive.
`tillyos-apps-dev` also enables Microsoft's signed VS Code APT repository.
Run `sudo apt update` to make VS Code available for installation.

The extra collection installs VS Code from the medium with Microsoft's
repository enabled. The installer prepares a comment-only
`/etc/apt/sources.list.d/vscode.sources` before software selection and
provides `gpg`. The `code` package can then configure the source and key
without asking. It uses any existing source for the same repository,
including the source installed by `tillyos-apps-dev`. The installer removes
the placeholder if it is still unused at the end of installation.

`tillyos-apps-full` leaves out `extra` on purpose: it needs third-party
repositories and contains proprietary software.

## Using them

Once the TillyOS archive is configured ([below](#the-tillyos-apt-archive)):

```sh
sudo apt install tillyos-apps          # or tillyos-apps-dev, tillyos-apps-full ...
tillyos-apps status                    # what each collection provides here
```

Collections **recommend** their applications. Removing one application
(`sudo apt remove vlc`) leaves the collection installed. `apt upgrade` keeps
that application removed, but does install applications newly added to a
collection. Removing a collection leaves its applications installed, and
`sudo apt autoremove` then offers to remove them. Installing with
`--no-install-recommends` (or `APT::Install-Recommends "false"`) installs no
applications.

Third-party applications need their repository first, then `apt update`:

```sh
sudo apt install tillyos-repo-google-chrome tillyos-repo-vscode
sudo apt update
sudo apt install tillyos-apps-extra    # already installed? install google-chrome-stable code by name
tillyos-apps flatpak                   # Flathub apps; --user for your account only, --dry-run to look
```

APT does not reinstall a collection that is already installed just because
more of its applications have become available. `tillyos-apps status` prints
the command to use in that case.

`tillyos-apps status` labels each application `installed`, `available`,
`needs-repo`, `unsupported` (not offered for arm64), or `unknown`. `unknown`
means a configured repository's package lists are missing: run
`sudo apt update` and read its errors. That is a temporary repository
failure, not a missing application.

## Vendor repositories

Each `tillyos-repo-*` package writes a deb822 `.sources` file with its own
`Signed-By` keyring. It writes nothing if the vendor has no build for this
architecture, or if a source for that repository already exists. Its
configuration follows the vendor's own package, so the two never conflict:

- **Chrome** (`google-chrome.sources`, `/usr/share/keyrings/google-chrome.gpg`)
  uses the same file, URI and keyring that `google-chrome-stable` writes. Once
  Chrome is installed, it rewrites those files and keeps its key current
  itself.
- **VS Code** (`tillyos-vscode.sources`, `/usr/share/keyrings/tillyos-vscode.gpg`)
  uses names that `code` does not manage. `code` leaves the existing source
  alone and does not delete it when it is removed.

Removing a `tillyos-repo-*` package removes the files only if it still owns
them. To add a repository again, run `sudo tillyos-apps repo-add google-chrome`
(or `vscode`). No maintainer script runs APT, and nothing uses `apt-key` or
`trusted.gpg.d`.

## The TillyOS APT archive

The [apps workflow](../.github/workflows/apps.yml) builds and lints the
packages on a native ARM64 runner. It then runs
`tillyos package test apps /packages` there, against a
throwaway signed archive. That test covers:

- every application resolving on arm64
- real installation, removal and upgrade
- the publication version guard
- both vendor repositories with their real packages
- Flathub architecture filtering and offline errors

The workflow runs weekly too, to catch upstream changes such as renamed
packages or rotated keys. After the test passes on `main`, it checks whether
all the tested package versions are already in the archive. Add a new
`apps/debian/changelog` entry to ship application collection changes.
The workflow publishes new versions to GitHub Pages through the shared
[publish workflow](../.github/workflows/apt-publish.yml):
`https://macg4dave.github.io/TillyOS`, suite `trixie`, component `main`.
The [ShellMate workflow](../.github/workflows/shellmate.yml) publishes
`shellmate` to the same archive ([ShellMate](SHELLMATE.md)). The
[core packages workflow](../.github/workflows/core-packages.yml) publishes
the packages built from `debian/` (`tillyos-basesystem`, `-settings`,
`-tools`, `-branding`, `-wallpapers`, `-plymouth-theme`, `-archive`), so
existing installations get fixes to them with `apt upgrade`. It runs on every
push to `main` but builds only a `debian/changelog` version the archive does
not have yet: to ship a change, add a changelog entry. `tillyos-kernel-magneton`
is published only by the [kernel workflow](../.github/workflows/magneton-kernel.yml),
after a hardware verdict.
`tillyos package archive` refuses to republish changed
content under an already published version, so every change reaches users as
an ordinary APT upgrade. Each publish replaces only its own packages and keeps
the rest, checked against the signed index. Publication requires a readable
live package index. To initialise a new archive, run `tillyos package archive`
without a published URL and supply the complete initial package set.
If GitHub Pages loses the site, run the
[restore workflow](../.github/workflows/apt-restore.yml) with the ID of the last run
that deployed the archive. It verifies that run's Pages artifact, which GitHub keeps
for one day, and deploys it unchanged.
To withdraw a package, publish
once with `DROP="package ..."` set for `tillyos package archive`.

The archive is signed by the ed25519 key
`6A5E 3BEB 666D D32C 6C80  8A5F 6C1D 5AD2 89A7 FBF0`. Its public half is
[apps/keys/tillyos-archive-keyring.asc](../apps/keys/tillyos-archive-keyring.asc),
and the workflow refuses to sign with any other key. The private key is the
repository secret `TILLYOS_APT_SIGNING_KEY`, with an offline backup kept by
the maintainer. To rotate the key, replace both, and publish the new public
key to users before the archive is signed with it.

Users add the archive like this. Check that the fingerprint `gpg` prints
matches the one above:

```sh
sudo curl -fsSLo /usr/share/keyrings/tillyos-archive-keyring.asc \
  https://macg4dave.github.io/TillyOS/tillyos-archive-keyring.asc
gpg --show-keys /usr/share/keyrings/tillyos-archive-keyring.asc
printf '%s\n' 'Types: deb' 'URIs: https://macg4dave.github.io/TillyOS' 'Suites: trixie' \
  'Components: main' 'Signed-By: /usr/share/keyrings/tillyos-archive-keyring.asc' |
  sudo tee /etc/apt/sources.list.d/tillyos.sources
sudo apt update
```

These commands write the same files as the `tillyos-archive` package, which
every new installation gets: it configures this source for
[ShellMate](SHELLMATE.md). The installer does not offer the collections yet.

## Changing a collection

1. Edit the `Recommends` of the collection in
   [apps/debian/control](../apps/debian/control), or the
   [Flathub list](../apps/flatpak/extra.list). Use a Debian 13 package where
   one exists, then a vendor APT repository, then a Flathub-verified app.
2. Add a new version to [apps/debian/changelog](../apps/debian/changelog)
   (`dch -v 0.2.0` in `apps/`).
3. Build with `make apps-packages`. Run the test in a disposable ARM64
   container: native ARM64, or on an x86-64 host with
   `docker run --platform linux/arm64`, as in the workflow.

A new vendor repository needs a `repos/NAME.conf`, the key in `keys/`, and a
`tillyos-repo-NAME` package with the same postinst and postrm as the
existing ones. First read how the vendor's own package writes its repository
configuration. A second source for the same URI with a different
`Signed-By` breaks `apt update`. Refresh vendor keys from the URLs in
[apps/debian/copyright](../apps/debian/copyright) when the weekly test reports
a signature error.
