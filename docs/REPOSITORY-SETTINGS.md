# GitHub repository settings

These settings are managed in GitHub rather than in source files. This page
records how the repository is set up, so it can be checked or rebuilt.

## General

- Description: TillyOS is a Debian-based Linux distribution for Chromebooks,
  focused on native hardware support, straightforward installation and a clean
  Debian experience.
- Website: blank until a TillyOS site exists.
- Topics: linux, debian, chromebook, linux-distribution, tillyos,
  debian-installer, arm64, mediatek, open-source.
- Features: Issues and Discussions on. Wiki off: documentation lives in the
  repository, where it is reviewed with the code.
- Pull requests: merged branches are deleted automatically.
- Social preview: export [the banner](../images/banners/tillyos-github.svg) to
  a 1280 × 640 PNG and upload it in *Settings → General → Social preview*
  (this cannot be set through the API).

## Issues and Discussions

- Issue forms in [`.github/ISSUE_TEMPLATE`](../.github/ISSUE_TEMPLATE): bug
  report, hardware test report and feature request. Blank issues are off.
  Questions go to Discussions and security problems to private reporting.
- Labels used by the forms and for triage: `bug`, `enhancement`, `hardware`,
  `test-report`, `needs-triage`, `beta-feedback`, `security`, and area labels
  `area: installer`, `area: audio`, `area: graphics`, `area: wifi-bluetooth`,
  `area: power-suspend`, `area: keyboard-touchpad`, `area: settings`,
  `area: packaging`, `area: kernel`. `hardware` also stands in for the type
  label on a device test that has not found a defect yet.
- Additional labels: `area: branding`, `upstream` (work that belongs in Debian,
  Linux or another upstream project).
- Project: [TillyOS Roadmap](https://github.com/users/macg4dave/projects/2),
  linked to the repository. Its workflows add new issues automatically and move
  closed issues to *Done*. How AI agents use it is in [AGENTS.md](../AGENTS.md).
- Milestones: one per planned image release (for example `0.5.x beta fixes`,
  `1.0.0`).
- Discussions categories: GitHub's defaults (Announcements, General, Ideas,
  Polls, Q&A, Show and tell). Release announcements go in Announcements.

## Security

- Private vulnerability reporting: on (*Security → Report a vulnerability*);
  see [SECURITY.md](../.github/SECURITY.md).
- Dependabot: alerts and security updates on; version updates for GitHub
  Actions through [dependabot.yml](../.github/dependabot.yml).
- Secret scanning and push protection: on.
- Actions secrets: `TILLYOS_APT_SIGNING_KEY` signs the APT archive
  ([APPS.md](APPS.md)); `TILLYOS_RELEASE_SIGNING_KEY` signs stable release
  checksums ([RELEASING.md](RELEASING.md#release-signing-key)). Each must match
  the public key committed in the repository.

## Rulesets

- **main**: no deletion and no force pushes. Repository admins can bypass.
  Pull requests are not required while the project has one maintainer.
- **Release tags** (`refs/tags/v*`): no deletion or update, so a published
  release always points at the commit it was built from. Repository admins can
  bypass, which is needed to clean up a failed release upload
  (see [RELEASING.md](RELEASING.md)).
