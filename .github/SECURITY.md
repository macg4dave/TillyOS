# Security policy

## Supported versions

TillyOS is in beta. Security fixes are made on `main` and reach installed
systems as package updates from the TillyOS APT archive. A new installer image
is released when an installer problem needs one.

| Version | Supported |
| --- | --- |
| Latest release (currently 0.5.x beta) | Yes |
| `main` branch | Yes |
| Older releases and test images | No: update the installed system, or reinstall from the latest release |

## Reporting a vulnerability

**Do not report security problems in public issues, discussions or pull
requests.**

Report them privately through GitHub:
[**Report a vulnerability**](https://github.com/macg4dave/TillyOS/security/advisories/new)
(Security tab, then *Report a vulnerability*). Only the maintainers can see
the report.

Please include:

- the TillyOS release or commit, and the affected package or file;
- what an attacker could do, and what they need first (local user, network
  access, physical access);
- steps to reproduce, or a proof of concept;
- any fix you suggest.

TillyOS is a volunteer project. The maintainers aim to acknowledge a report
within 7 days and to agree a disclosure date with you once the problem is
understood. You will be credited in the advisory unless you ask not to be.

## Scope

In scope: what TillyOS builds and publishes, including:

- the installer image and its Debian Installer overlay and hooks;
- the TillyOS Debian packages (`tillyos-*`, `shellmate` packaging) and the
  signed TillyOS APT archive;
- TillyOS Settings and its polkit actions;
- the release and build tooling, and GitHub Actions workflows.

Report upstream problems upstream. Report problems in Debian packages to the
[Debian security team](https://www.debian.org/security/), and problems in
the Linux kernel or firmware to their maintainers. If you are not sure where
a problem belongs, report it here privately and we will help pass it on.

## Known limitations

These are documented design limits of the beta, not vulnerabilities:

- Installer media with a diagnostic log volume start SSH for testers
  (user `installer`, password `tillyos`). Use these media offline or on a
  network you trust. Standard media without the diagnostic volume leave
  installer SSH off.
- TillyOS boots in Chromebook Developer Mode with developer-key signing. That
  gives boot compatibility, not verified-boot protection.
