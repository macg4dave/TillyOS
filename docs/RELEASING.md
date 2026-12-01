# Preparing a release

Only publish installation images after the relevant hardware has been tested. There are no verified TillyOS release images established by this document.

## Release checklist

- Record the source commit, Debian version, architecture, board and build instructions.
- Build in an isolated environment using known package and firmware sources.
- Check redistribution rights, notices and corresponding source obligations.
- Test the actual image on the target device and document known limitations.
- Generate checksums for the exact distributed files, then verify them.
- Publish installation and recovery instructions alongside the image.
- Label experimental releases accurately. Replace placeholder screenshots with real captures.

Example checksum commands (run from the directory containing the actual release image):

```sh
sha256sum -- IMAGE_FILENAME > SHA256SUMS
sha256sum --check SHA256SUMS
```

Replace IMAGE_FILENAME with the actual filename. Do not publish dummy checksums. Automated syntax validation is not release qualification.
