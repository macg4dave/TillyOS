# ShellMate

[ShellMate](https://github.com/macg4dave/ShellMate) adds helpers to interactive
Bash: `sysinfo`, `netinfo`, `extract`, `jdir`, `pathinfo`, `flushdns`, a short
welcome message and a listing after `cd`. Every new TillyOS installation gets
it as the Debian package `shellmate`, and APT keeps it up to date from the
[TillyOS archive](APPS.md#the-tillyos-apt-archive).

ShellMate is an independent upstream project. TillyOS keeps only the
packaging ([shellmate/](../shellmate/)), with no copy of the source. Every
build uses the latest stable upstream release, so a new upstream release
reaches users without any change to TillyOS.

## For users

Bash itself is unchanged. ShellMate loads into the interactive Bash shells of
accounts with a UID of 1000 or more: terminals, SSH logins and new users
alike. It never loads for root, system and service accounts, scripts,
non-interactive or POSIX-mode shells, or `TERM=dumb`. It loads before
`~/.bashrc`, so personal settings take precedence (Debian's default
`~/.bashrc` sets its own prompt, for example). Home directories are never
modified.

| To | Do |
| --- | --- |
| Turn it off for yourself | `mkdir -p ~/.config/shellmate && touch ~/.config/shellmate/disabled` |
| Turn it back on | `rm ~/.config/shellmate/disabled` |
| Start one shell without it, or with it (even as root) | `SHELLMATE=0 bash`, `SHELLMATE=1 bash` |
| Load it without its modules | `BASH_PROFILE_SAFE_MODE=1 bash` |
| Make it opt-in for everyone | `SHELLMATE_DEFAULT=disabled` in `/etc/default/shellmate`; users then opt in with `~/.config/shellmate/enabled` |
| Add it to an existing installation | add the [TillyOS archive](APPS.md#the-tillyos-apt-archive), then `sudo apt install shellmate` |
| Remove it | `sudo apt remove shellmate` |

ShellMate's own settings and `~/.config/shellmate/local.sh` work as upstream
documents, and `shellmate_doctor` shows where ShellMate was loaded from and
that APT updates it. Someone who runs ShellMate's standalone installer is told
about the system copy and gets a personal copy in `~/.shellmate`, linked from
`~/.bash_profile`. The system copy then steps aside for that user, so only
one copy loads. The standalone installer and updater
write only to the home directory, never to files that APT manages, and the
package does not include them.

## How the package works

Bash reads `/etc/bash.bashrc` for every interactive shell, and Debian's copy
of that file is a conffile of `bash` with no drop-in directory. The package
therefore diverts it with `dpkg-divert`, unchanged, to
`/etc/bash.bashrc.distrib`, and installs `/etc/bash.bashrc` as a link to
`/usr/share/shellmate/bash.bashrc`. That file runs Debian's file first, then
[session.bash](../shellmate/debian/tillyos/session.bash), which decides
whether to load ShellMate. The checks are cheap and run no external commands,
and a missing or failing ShellMate leaves an ordinary Bash shell. Bash
upgrades keep updating Debian's file at its diverted name. Local changes
belong there too.

The package follows ShellMate's
[downstream packaging contract](https://github.com/macg4dave/ShellMate/blob/master/docs/v2.0/compatibility_contract.md#downstream-packaging).
Upstream files are installed unchanged in `/usr/share/shellmate`: the
profile as `shellmate.bash`, `profile.d/` (the four directly runnable modules
executable), `VERSION` and `COMMIT`. TillyOS adds the one-line `PACKAGED`
note upstream reads. The upstream installer, updater and tool bootstrap
scripts are left out. Dependencies follow upstream's `dependencies.tsv`
(installed in `/usr/share/doc/shellmate`): `Recommends` for the tools most
helpers use (`bzip2`, `curl`, `iproute2`, `procps`, `unzip`, `wget`,
`xz-utils`), `Suggests` for the rest. The package is `Architecture: all`.

Removing the package deletes the link and puts Debian's file back, so no
reference to ShellMate is left. `/etc/default/shellmate` is a conffile: it
is kept across upgrades and removal, and deleted on purge.

## Builds and updates

The [ShellMate workflow](../.github/workflows/shellmate.yml) runs daily, on
request, and on changes to the packaging:

1. **Resolve.** It finds the latest stable GitHub release (not a draft or
   pre-release, tag `vX.Y.Z`) and the commit its tag points to. If the
   archive already has that version, a scheduled run stops here. A manual
   run with `force` builds anyway. Otherwise it verifies the tarball's
   GitHub build-provenance attestation: it must come from upstream's release
   workflow for that tag. Its SHA-256 is passed on to the build.
2. **Build.** In the pinned Debian 13 image,
   [build-package.sh](../shellmate/build-package.sh) downloads the release
   tarball and checks it against the attested SHA-256 and the release's
   `SHA256SUMS`. It rejects links and unexpected paths in the tarball,
   checks that `VERSION` and `COMMIT` match the tag and commit and that every
   shell file parses, and fails if the tag has moved since step 1. It then builds the package, and ShellCheck and lintian must
   pass.
3. **Test.** [shellmate-package-test.sh](../tests/shellmate-package-test.sh)
   runs on native ARM64, from a throwaway signed archive. It covers
   installation, existing and new users, login and non-login shells, root,
   service accounts, scripts and POSIX mode, every switch, a broken module, a
   missing ShellMate, a `bash` reinstall, an upgrade that keeps local
   configuration, removal, purge and reinstallation. It also checks that no
   personal or skeleton file changes, and runs ShellMate's own test suite,
   from its source at the packaged `COMMIT`, against `/usr/share/shellmate`.
4. **Publish.** Only from `main`, and only after the test passes, the shared
   [publish workflow](../.github/workflows/apt-publish.yml) adds the package
   to the signed archive and keeps everything else in it.

A failure at any step publishes nothing, so users keep the last good
package. The Debian version is `<upstream version>-<revision>`, with the
revision in [shellmate/revision](../shellmate/revision). Raise it when you
change anything in `shellmate/debian`. The archive refuses changed content
at a published version.

Locally (needs `curl`, `jq`, `dpkg-dev` and `debhelper`; on an x86-64 host
run the test with `docker run --platform linux/arm64`, as in the workflow):

```sh
make shellmate-package                       # latest release
SHELLMATE_TAG=v3.1.0 make shellmate-package  # a particular release
```

## On new installations

`tillyos-archive`, one of the [TillyOS packages](DEBIAN-INSTALLER.md#tillyos-packages)
every installation gets, adds the TillyOS archive to APT, with its key
trusted for that source only. Then
[08tillyos-shellmate.sh](../systems/chromebook_corsola/installer/overlay/usr/lib/finish-install.d/08tillyos-shellmate.sh)
installs `shellmate` from it. If the archive cannot be reached, the
installation still finishes, with plain Bash and a note in the installer
syslog, and `sudo apt install shellmate` adds ShellMate later. Target
inspection after the emulated installation requires `shellmate` and its
diversion.
