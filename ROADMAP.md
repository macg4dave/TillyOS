# Roadmap

The first goal is a reliable Debian installation on the initial Chromebook target. No release dates are promised.

## 1. Establish the baseline
- [ ] Identify and document the initial board, architecture and boot method.
- [ ] Audit inherited scripts, firmware, kernel patches and licences.
- [ ] Separate supported targets from legacy configurations.
- [ ] Resolve existing boot, account, keyring and IPv6 issues using Debian mechanisms.

## 2. Build the installer
- [ ] Produce a reproducible Debian Installer image with required firmware and drivers.
- [ ] Support standard user accounts, passwords, locale, keyboard and partitioning.
- [ ] Document safe installation and recovery steps.
- [ ] Test boot and installation in an appropriate isolated environment where feasible.

## 3. Test on hardware
- [ ] Install and reboot successfully on the initial physical Chromebook.
- [ ] Test graphics, keyboard, touchpad, networking, audio, storage, suspend and battery reporting.
- [ ] Verify updates and firmware handling.
- [ ] Record results in [HARDWARE.md](HARDWARE.md).

## 4. Prepare the first release
- [ ] Establish an isolated, repeatable image build in CI.
- [ ] Publish tested images with SHA256 checksums and installation instructions.
- [ ] Replace Debian screenshot references with actual TillyOS screenshots.
- [ ] Verify licensing and source availability for distributed components.

## Later
Expand to additional Chromebook models only when there is a way to test and maintain them.
