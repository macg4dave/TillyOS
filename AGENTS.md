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
