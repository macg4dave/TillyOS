## What and why

<!-- What does this change, and what problem does it solve? Link issues: "Fixes #123". -->

## How it was tested

<!-- Commands run and their results. Say which tests you could NOT run. -->

- [ ] `cargo run --locked --bin tillyos -- repo check`
- [ ] `cargo test --locked` (or the affected crates)
- [ ] Tested on a Magneton Chromebook (describe below), or not needed
- [ ] Tested in QEMU or a container (describe below), or not needed

## Checklist

- [ ] `CHANGELOG.md` has an entry under `## Unreleased` for user-visible changes.
- [ ] Documentation is updated, if behaviour or setup changed.
- [ ] Hardware fixes go in the package that owns the subsystem (see `AGENTS.md`).
- [ ] New code is Rust, or a small shell hook where Debian requires one (see `CONTRIBUTING.md`).
- [ ] Logs and screenshots contain no passwords, serial numbers or personal information.
- [ ] Imported code, firmware or artwork states its origin and licence.
- [ ] If AI tools wrote part of this change, I have read and tested it, and say so above.
