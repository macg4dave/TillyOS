# Development rules for TillyOS

## Scope

TillyOS is a Debian-based distribution for selected Chromebooks, not a general-purpose continuation of the inherited image builder. Read [ROADMAP.md](ROADMAP.md) and [HARDWARE.md](HARDWARE.md) before changing scope.

- Prefer Debian Installer, Debian packages, APT and established upstream tools. Do not invent replacements for working Debian components.
- Keep hardware-specific code separate from generic installation logic. Reuse shared functions instead of copying them across targets.
- Do not add hardware targets without a documented need and a test plan. Existing configurations are not proof of support.
- Preserve upstream copyright notices, licence files and firmware redistribution requirements. Record upstream source and version for imported patches or binary components.
- Keep changes small, reviewable and reversible. Remove obsolete code only after checking callers, dependencies and licensing obligations.

## Installation and safety

- Users must choose their own username, password, locale, keyboard and installation target. Never ship a universal login or a hard-coded password.
- Use the standard Debian installation flow wherever practical. Do not bypass boot or storage checks.
- For custom destructive installation tools, show the selected target, explain what will be erased and require explicit confirmation (`IHAVEABACKUP`) before writing. Do not add unnecessary prompts to Debian Installer itself.
- Never run disk-writing scripts on the development host to test them. Use a disposable VM or a dedicated test device with a backup.
- Do not silently disable IPv6, security features, signature checks or normal package verification to work around bugs.
- Keep credentials, private logs, keys and machine-specific state out of the repository.

## Code quality and testing

- Follow the existing shell interpreter requirements. Quote paths and variables, check errors and clean up temporary resources.
- Prefer clear names and small functions. Explain unusual hardware constraints rather than narrating obvious code.
- Run `bash -n` on changed Bash scripts and the repository validation workflow. Syntax checks are not functional tests.
- Test builds in an isolated environment. Record exact commands, architecture, Debian version, image checksum and results.
- Mark tests that were not run; never invent successful builds, hardware tests or release artefacts.
- Update the relevant documentation in the same change. Keep screenshots labelled accurately.
- Follow [images/STYLE-GUIDE.md](images/STYLE-GUIDE.md) for branding. No tagline or unapproved mascot redesign.
