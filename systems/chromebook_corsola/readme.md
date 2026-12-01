# Magneton / Corsola boot integration

Downstream supports only Lenovo IdeaPad Slim 3 Chromebook 14M868 (82XJ),
Magneton, MediaTek MT8186 / Corsola, using original Depthcharge firmware.
The directory name is retained for compatibility with the existing image and
recovery tooling; it does not imply support for other Corsola devices.

The owner reports successful boot of the legacy image from external USB SSD and
internal eMMC. See [hardware evidence](../../HARDWARE.md) for the precise limits.
The new [official Debian Installer prototype](../../docs/DEBIAN-INSTALLER.md)
has passed artifact inspection and generic emulated menu startup only.

Keep speakers disabled: inherited upstream reports describe abnormal noises.
Both inherited codec configurations remain disabled by the platform policy.
No instructions here authorise enabling audio or bypassing speaker protection.

Kernel and legacy boot-tool sources are pinned in kernel.lock and packages.lock;
installer.lock.json pins Debian's unmodified installer research candidate.
Preserve DTBs, signed kernel packaging, root identification and a known-good
recovery route while evaluating Debian's packaged replacements.

Historical upstream family support and reports remain in
[Velvet OS](https://github.com/velvet-os/imagebuilder/tree/main/systems/chromebook_corsola),
including [Magneton issue 228](https://github.com/velvet-os/imagebuilder/issues/228).
Their reports are distinct from locally verified downstream functionality.
