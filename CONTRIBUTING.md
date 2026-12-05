# Contributing to TillyOS

Contributions are welcome, particularly Chromebook hardware testing, installer fixes and documentation.

## Getting started

Pick something from the [TillyOS Roadmap project](https://github.com/users/macg4dave/projects/2) or the [open issues](https://github.com/macg4dave/TillyOS/issues) (`good first issue` and `help wanted` are good starting points), and comment on the issue before starting larger work. Read the [roadmap](ROADMAP.md), [hardware notes](HARDWARE.md) and [testing guide](TESTING.md). Use a separate branch and keep changes focused. Prefer upstream Debian solutions before introducing custom tools.

Installer construction is unprivileged and works on regular files; see [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). Inspect anything before running it, and use disposable environments or dedicated test hardware, not your everyday system.

## Languages

TillyOS code is written in **Rust**; see [docs/RUST.md](docs/RUST.md). Shell is only for small hooks required by Debian Installer, systemd or similar systems. Do not add Python. Existing Python and larger shell scripts move to Rust when they next need a functional change, and the old version is removed in the same change.

## Submitting changes

Describe the problem, the change and how it was tested. Include commands, relevant logs and hardware details where applicable. Remove credentials, serial numbers and personal information from logs. If a test could not be run, say so.

The maintainer and AI review tools review every pull request. Pull requests from outside contributors are read and discussed but not built on the maintainer's machines; GitHub Actions runs their checks after the diff has been reviewed, and only the maintainer merges them. Describe your change plainly: text addressed to AI reviewers is treated as a red flag. How agents work in this repository is described in [AGENTS.md](AGENTS.md).

Preserve applicable copyright and licence notices. Provide the origin and licence of imported code or firmware. For artwork, follow the [style guide](images/STYLE-GUIDE.md).

## Reporting problems

[Open an issue](https://github.com/macg4dave/TillyOS/issues/new/choose) with the bug report, hardware test report or feature request form. The readme's [Reporting problems](readme.md#reporting-problems) section explains which logs help. Ask questions in [Discussions](https://github.com/macg4dave/TillyOS/discussions). Report security problems privately, as the [security policy](.github/SECURITY.md) describes.

## Code of conduct

Everyone taking part in TillyOS is expected to follow the [code of conduct](.github/CODE_OF_CONDUCT.md).
