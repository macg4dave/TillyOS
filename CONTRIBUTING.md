# Contributing to TillyOS

Contributions are welcome, particularly Chromebook hardware testing, installer fixes and documentation.

## Getting started

Read the [roadmap](ROADMAP.md), [hardware notes](HARDWARE.md) and [development rules](AGENTS.md). Use a separate branch and keep changes focused. Prefer upstream Debian solutions before introducing custom tools.

Installer construction is unprivileged and works on regular files; see [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). Inspect anything before running it, and use disposable environments or dedicated test hardware, not your everyday system.

## Languages

TillyOS code is written in **Rust**; see [docs/RUST.md](docs/RUST.md). Shell is only for small hooks required by Debian Installer, systemd or similar systems. Do not add Python. Existing Python and larger shell scripts move to Rust when they next need a functional change, and the old version is removed in the same change.

## Submitting changes

Describe the problem, the change and how it was tested. Include commands, relevant logs and hardware details where applicable. Remove credentials, serial numbers and personal information from logs. If a test could not be run, say so.

Preserve applicable copyright and licence notices. Provide the origin and licence of imported code or firmware. For artwork, follow the [style guide](images/STYLE-GUIDE.md).

## Reporting problems

Use the hardware or installer issue template once GitHub Issues is enabled. Include the model, board codename, image version, expected behaviour, actual behaviour and reproduction steps. For security-sensitive issues, do not post secrets or exploit details publicly.
