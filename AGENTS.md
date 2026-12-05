# Where to build and test TillyOS

- Use the Chromebook for hands-on hardware testing, debugging, log collection, and lightweight smoke checks. Use prebuilt ARM64 packages and installer images from the x86 development box or GitHub Actions when testing on the device.
- Run full workspace builds and test suites, Debian package builds, installer image builds, and QEMU installer tests on the x86 development box or in GitHub Actions. Use a native ARM64 CI runner when a check requires native ARM64 execution.

# TillyOS hardware packages

`tillyos-basesystem` is the required ARM64 hardware-support package for TillyOS Chromebooks. The installer installs it automatically, including offline and without a software-selection prompt. It brings in the Magneton kernel and DKMS fixes, MediaTek firmware, Chromebook keyboard support, ALSA configuration, and the tested Mesa graphics stack.

- Include fixes and dependencies required for supported hardware to work by default. Examples include graphics drivers and their APT policy, audio routing profiles, firmware, keyboard mapping, and system-level hardware integration.
- Use the existing package that owns a subsystem when possible. Keep kernel and DKMS fixes in `tillyos-kernel-magneton` and keyboard controls in `tillyos-settings`. Have `tillyos-basesystem` depend on the packages that provide required hardware support.
- Keep optional applications, desktop choices, themes, wallpapers, development tools, and temporary diagnostics outside the base system. Apply hardware fixes at the scope that needs them and preserve user preferences.
- Keep the offline package lock and the installed APT policy in sync. For backports, scope the preference to the packages that need it and include the compatible package set on the DVD. Use a separate temporary preference if the installer needs one before the package is installed.
- Keep early installer hooks for hardware setup needed before packages are installed. Package persistent hardware files so future updates can manage them. Verify offline dependency resolution and test the affected hardware on a supported Chromebook when available.

# Tracking work: GitHub issues and the TillyOS Roadmap project

**Use GitHub, not docs, for anything issue-like.** Open work, bugs, findings, investigations, test plans for a specific change, test results and hardware evidence go in GitHub issues (and their comments) on the [TillyOS Roadmap project](https://github.com/users/macg4dave/projects/2). Questions and announcements go in [Discussions](https://github.com/macg4dave/TillyOS/discussions). Use `gh` for all of this.

Repository docs only explain how TillyOS works and how to build, test, install and release it. They change when the code or process changes. [HARDWARE.md](HARDWARE.md) is the one status page: a one-line state per component with issue links.

- **Before starting work**, search for an existing issue (`gh issue list --search "<words>" --state all`). Read it and its comments for context. Older evidence (before 0.5.0) is in the docs at commit `0e29cf15`, which the issues link to.
- **Don't add TODO lists, "next steps", "pending" or "remaining" sections, status tables, dated session logs or investigation write-ups to docs.** Put them in an issue and, where a doc needs to mention the work, link the issue with a full URL (`[#12](https://github.com/macg4dave/TillyOS/issues/12)`). A bare `#12` is not a link in a repository file.
- **If you find issue-like content in a doc**, move it to an issue (new or existing), replace it in the doc with a link, and tell the user.
- **Open an issue** when the user asks, or when work uncovers a defect, a follow-up test or an upstream report that the current change will not finish. Tell the user which issues you opened. Write a short problem statement, links to the evidence in the repo, and a **Done when:** line.
- **Labels and milestones:** one type label (`bug`, `enhancement` or `documentation`), one or more `area: …` labels, `security` or `upstream` where they apply. Use milestone `0.5.x beta fixes` for problems that affect beta testers now, and `1.0.0` for release gates. Leave the milestone empty otherwise. New labels need a matching entry in [docs/REPOSITORY-SETTINGS.md](docs/REPOSITORY-SETTINGS.md).
- **Commits:** reference the issue, and use `Fixes #N` in the commit message only when the change fully resolves it on `main`. For hardware issues, a code change is not enough: comment what changed and leave the issue open until the owner has verified it on the device.
- **Hardware and test results:** post them as a comment on the issue the test belongs to: date, image SHA-256 or commit, kernel, commands run, pass/fail, and redacted log excerpts (attach longer logs as files). If a component's state changed, update its line in [HARDWARE.md](HARDWARE.md) in the same commit as the change, or on its own.
- **Project board:** issues added to the repository are added to the project automatically and closed issues move to *Done*. Set *Status* to *In progress* when you start an issue and the user has asked you to work on it.
- **Tester reports** arrive from the issue forms labelled `needs-triage`. Triage them as [docs/RELEASING.md](docs/RELEASING.md#triage) describes.
- **Issues are public.** Never post passwords, keys, serial numbers, Wi-Fi network names, email addresses or raw logs that may contain them. Summarise logs instead. Report security vulnerabilities privately through a [security advisory](https://github.com/macg4dave/TillyOS/security/advisories/new), never in a public issue.
- Don't close, reopen, relabel or delete other people's issues, or post on them, unless the user asks.
