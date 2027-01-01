# Applications

TillyOS recommends a curated set of applications, described in one
[catalogue](../apps/catalogue.toml). TillyOS Software Centre offers them.

The installer installs no optional software and asks no software
questions: every installation gets the GNOME and Xfce desktops, ShellMate,
the TillyOS Game Pack and Software Centre from the installation medium. Install everything else,
such as Google Chrome, LibreOffice, Visual Studio Code or the KDE Plasma
desktop, in Software Centre once the computer is online.

After the first Settings wizard, **TillyOS Software Centre** opens once
per user. Close it to skip setup or open it later from the applications
menu. On **Recommended**, untick unwanted apps and choose **Install selected**.
**Install all** includes unticked recommendations too. Both skip installed
apps and ask for one password. Nothing installs automatically. To change
the list, set `recommended = true` on the relevant catalogue entries.

Software Centre downloads the 128 × 128 Papirus icons from this repository
in the background. It verifies the archive against the SHA-256 built into
the program and caches the icons under `$XDG_CACHE_HOME/tillyos-software`
(default `~/.cache/tillyos-software`). Until then it uses installed icons
and AppStream. The archive in `images/software-centre` includes the SVG
sources, mapping, rendering script and GPLv3 licence. It stays off the DVD.

**All apps** shows each application as a card with its icon, name and what it is for,
under six categories, with an Install or Remove button. Installed
applications have a green check, and **Installed** in the sidebar lists
them. You can keep browsing while it works. Several clicks wait in a queue
and run together after one password prompt. When something fails, the card
says why in plain words, and **Details** shows the commands' output.
Software Centre shows only applications built for this computer's
architecture. It reads what is installed from dpkg each time, so it agrees
with `apt`.

Removing is safe for the system. Software Centre removes an application's
own packages and its `tillyos-apps-*` package, with the dependencies that
only it needed, as `apt autoremove` would. Packages of Debian's base system
stay, and so do dependencies that were unneeded before. If APT would have to remove anything more, for
example a desktop or another application that needs the package, the card
says which software needs it and nothing is removed.

Existing personal file associations take precedence over the system
defaults for mail, browser, text and media.

## Using them

The catalogue describes every application: its name, summary, icon,
category, Debian packages, supported architectures, and
what Software Centre does beyond APT for it. Its header explains each field.
Each application has a `tillyos-apps-ID` package, so you can also install
it with APT, for example `sudo apt install tillyos-apps-office` for
LibreOffice. Run `tillyos-apps status` to inspect installed collections.
The older `tillyos-apps`, `tillyos-apps-full` and `tillyos-apps-extra`
bundles remain available for compatibility.

Use Software Centre for desktop integration, vendor downloads and the local
administration defaults. On fresh installations it restricts Cockpit's
socket to loopback, sets Webmin's access list to local clients and disables
Webmin discovery. Chrome and VS Code use signed vendor repositories.
LocalSend, Mailspring and Webmin use upstream Debian release files with SHA-256
pins in the catalogue. Install those applications again after a pin update
to get the newer release. These downloads have no automatic vendor
APT updates. Installing Flathub adds the Flathub remote.

The `tillyos-apps-*` packages **recommend** their application's packages.
Removing a package with APT (`sudo apt remove vlc`) leaves the
`tillyos-apps-*` package installed, and `apt upgrade` keeps the application
removed. Removing a `tillyos-apps-*` package leaves the application
installed, and `sudo apt autoremove` then offers to remove it. Installing
with `--no-install-recommends` (or `APT::Install-Recommends "false"`)
installs no applications.

Software Centre finds icons without shipping any. An installed application's
own icon comes from the icon theme. For the others it uses the icons in
Debian's AppStream metadata, which APT downloads with the package lists
when `appstream` is installed, as it is with GNOME. An application with
neither shows the first letter of its name.

To install Chrome and VS Code manually, enable their repositories first.

```sh
sudo apt install tillyos-repo-google-chrome tillyos-repo-vscode
sudo apt update
sudo apt install google-chrome-stable code
sudo apt install tillyos-apps-extra    # optional legacy Flathub list
tillyos-apps flatpak                   # Flathub apps; --user for your account only, --dry-run to look
```

APT does not reinstall a `tillyos-apps-*` package that is already installed
just because more of its packages have become available. `tillyos-apps status` prints
the command to use in that case.

`tillyos-apps status` labels each application `installed`, `available`,
`needs-repo`, `download` (Software Centre), `unsupported` (not offered for arm64), or `unknown`. `unknown`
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

- the classic bundles resolving on arm64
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
[game pack workflow](../.github/workflows/games.yml) looks daily for a new
release of the [TillyOS Game Pack](https://github.com/macg4dave/TillyOS_Games),
tests its `tillyos-games` package and publishes it there unchanged. To get a
release out sooner, run that workflow by hand. The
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
[ShellMate](SHELLMATE.md).

## Changing the catalogue

Adding, changing or removing an application is an edit to the catalogue: no
program changes.

1. Edit [catalogue.toml](../apps/catalogue.toml). Each package belongs to one
   application, and TillyOS's own packages and Debian's desktop tasks may
   not be in one; `tillyos apps generate --check` and the tests refuse a
   catalogue that breaks the rules in its header. Keep an application's `id`
   when renaming it: it names its package. When updating a release pin, set
   its `version`, `url` and `sha256` together.
2. Run `tillyos apps generate` to rebuild the `tillyos-apps-*` stanzas of
   [apps/debian/control](../apps/debian/control). Bump
   [apps/debian/changelog](../apps/debian/changelog).
3. Build with `make apps-packages`. Run the test in a disposable ARM64
   container: native ARM64, or on an x86-64 host with
   `docker run --platform linux/arm64`, as in the workflow.

A new vendor repository needs a `repos/NAME.conf`, its key in `keys/NAME.asc`, and a
`tillyos-repo-NAME` package with the same postinst and postrm as the
existing ones. First read how the vendor's own package writes its repository
configuration. A second source for the same URI with a different
`Signed-By` breaks `apt update`. Refresh vendor keys from the URLs in
[apps/debian/copyright](../apps/debian/copyright) when the weekly test reports
a signature error.
