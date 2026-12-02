# TillyOS changelog

## Unreleased
- Require driver-declared firmware to contain regular-file data at the kernel's firmware path; reject empty files, directories, dangling links and misleading suffix matches.
- Preserve an external tool's failure status and stderr when it closes piped input early, instead of hiding its diagnostic behind a broken-pipe error.
- Make Compose's VM architecture follow `DEV_PLATFORM`, matching the compiled tools on ARM64 hosts; remove unused inherited builder environment variables and the obsolete development cache mount (existing Docker volumes are preserved).
- Refuse diagnostic or unknown media before creating emulated installation disks: that test requires immutable standard media, while diagnostic logging intentionally writes FAT.
- Reject a FIT with any unhashed payload, even when other payloads have valid hashes; retain hash recomputation and algorithm checks.
- Replace the shell hardware report with Rust `tillyos hardware report`, correct the missing SDIO Wi-Fi diagnostics and add privacy-tested SDIO/RFKill/link-state inventory; package the command as `tillyos-tools` using Debian's standard tools.
- Validate the Magneton SDIO wireless driver and its complete kmod dependency chain, executable WPA support, signed regulatory database and all three DTB host/power-sequence links; publish a separate wireless prerequisite report without claiming physical Wi-Fi success.
- Use a pinned Debian 7.3.4 backports kernel and matching MediaTek firmware with trixie Debian Installer; keep the installed kernel on backports, preserve speaker protection and hide the unused data partition from Windows.
- Make `main` the TillyOS development branch (merged from magneton-testing); stop tracking Velvet OS upstream.
- Remove the Velvet-based preconfigured image builder, Velvet kernel/tools/APT repository pins, the legacy custom eMMC installer, local VM build and upstream-comparison tooling. The installer is now solely the official Debian Installer with a Magneton overlay; history remains in Git.
- Retarget the Windows downloader to the installer artifact on `main`; rewrite installer, development and testing documentation with Rufus steps and a physical test plan.
- Rename the project and GitHub repository to TillyOS; retain the upstream reference and attribution.
- Remove unsupported release/architecture overlays, unused package helpers, unrelated display samples and obsolete boot paths; keep the working Magneton baseline and safety tooling.
- Replace the multi-device issue template and obsolete upstream TODO lists with the Magneton-only project direction.
- Record user-reported physical external/internal Debian boot and eMMC installation; initial installer permissions and partition handling were defective.
- Rework Corsola partition synchronisation, busy-target checks, command packaging and IHAVEABACKUP confirmation; updated-image verification is in progress.
- Add a persistent local ARM64 system VM workflow and image catalogue, sharing the native build/validation pipeline; local execution verification is in progress.
- Extend the resumable candidate downloader with ordered parallel ranges and latest-success discovery.
- Produce a native ARM64 Corsola/Trixie candidate with signed-kernel/DTB/filesystem checks and an independently validated virtual installation; publish only a temporary workflow artifact with checksums and manifests.
- Add Windows artifact report/range download tools and offline integrity/extraction tests; physical boot/install and persistent firmware policy remain unverified.
- Add Debian development container, native ARM64 candidate workflow, shared build/preflight/validation tools, dynamic loop lifecycle and verified Corsola downloads. Candidate execution and physical validation remain separate gates.
- Audit the Corsola build path, upstream solutions and isolated VM safety gates; record build and audio-default blockers.
- Reject empty/unknown architecture and unsupported i686 Ubuntu in the shared build guard; add 18 safe regression cases to make test.
- Add Magneton development rules, roadmap, hardware matrix and installation planning.
- Add a safe local check/test interface, passive hardware report and diagnostic smoke checks.
- Align GitHub Actions with the local test gate; document test tiers and handoff.
- No custom Debian image, firmware modification or installer change has been released.
