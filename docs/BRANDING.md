# TillyOS branding

TillyOS is ordinary Debian 13 with a thin branding layer. Everything uses
mechanisms Debian already provides for derivatives; no Debian package is
patched, forked or overwritten. The installer puts every TillyOS package,
branding included, on every installation with no opt-out (see
[TillyOS packages](DEBIAN-INSTALLER.md#tillyos-packages)). Removing the
packages on an installed system still returns a standard Debian desktop. Artwork rules are in the [style guide](../images/STYLE-GUIDE.md).

## Packages

All three are architecture-independent binary packages built from the
repository's existing `debian/` source (`dpkg-buildpackage --build=all`).
Artwork masters stay in [images/](../images/) and [themes/](../themes/);
[branding/](../branding/) holds the configuration and a Makefile that renders
PNG exports at build time. Generated files are never committed.

| Package | Contents | Mechanism |
| --- | --- | --- |
| `tillyos-branding` | Default light/dark wallpapers (TillyOS Iris and Amethyst), lock screen and login background, vendor logos, emblems, application icons (16–512 px, scalable, symbolic), GNOME defaults | desktop-base `desktop-theme` and `vendor-logos` alternatives (priority 60, Debian's own are 50); a GSettings vendor override |
| `tillyos-wallpapers` | 15 more GNOME background entries (23 files): the abstract TillyOS collection and illustrated Ruby and Dusty scenes | Files in `/usr/share/backgrounds/tillyos` and a `gnome-background-properties` list; recommended by `tillyos-branding` |
| `tillyos-plymouth-theme` | Static logo on the boot surface colour, text prompts for disk passwords and messages | Plymouth's `script` module; installed on every installation but not selected (see the Plymouth gate in the roadmap) |

The wallpapers are a separate package because they are about 23 MB; every
installation still gets them. The Plymouth theme is separate because selecting it rebuilds the
initramfs, which on Depthcharge writes the other kernel slot.

### What changes when tillyos-branding is installed

- desktop-base's automatic theme becomes `tillyos-theme`. The package
  provides wallpaper, lock screen and login assets to desktops and greeters
  that consume the corresponding desktop-base alternatives.
- Plasma's Debian wallpaper default follows that theme through
  `desktop-plasma5-wallpaper`. Plasma can also find **TillyOS** as a
  standalone wallpaper pack under `/usr/share/wallpapers/TillyOS`, even
  when an administrator selects a different Debian desktop theme. The
  pack reuses the same light and dark SVGs as GNOME.
- `/usr/share/images/vendor-logos` points to the TillyOS logos. GDM's default
  greeter shows `logo-text-version-64.png` from there, so the login screen
  shows the TillyOS lockup without any GDM change.
- `20_tillyos-branding.gschema.override` sets the GNOME defaults: the
  dark-style wallpaper (Debian leaves it at GNOME's Adwaita image), the
  `purple` accent colour (the closest GNOME accent to TillyOS lavender), a
  48 px pointer, tap to click, traditional touchpad scrolling, and the dash
  favourites Chrome, Mailspring, VS Code, Terminal and Files. The dark
  wallpaper default applies independently of the system theme alternative.

These are defaults only. A wallpaper, accent colour, pointer size, scrolling
direction, dash or theme the user has chosen is kept, and so is an
administrator's manual `update-alternatives` selection. Nothing runs at login or startup. There are no services and no
GNOME extensions.

Administrators can run `sudo update-alternatives --config desktop-theme`
to choose a system artwork pack and
`sudo update-alternatives --config vendor-logos` to choose the logo
independently. Users can select wallpapers from their desktop settings.

Magneton boots with Depthcharge. For Debian systems that use GRUB, the
TillyOS theme links its GRUB directory to the Ceratopsian artwork supplied by
Debian 13's desktop-base. Both background ratios and the colour script keep
resolving when the TillyOS theme is active.

## Boot splash

Signed Magneton kernels currently boot with `console=tty0 quiet` and no
`splash`, so no Plymouth theme is shown, Debian's included. Turning on the
splash is a Tier 3 boot change and stays a manual step until it is tested on
Magneton:

```sh
sudo apt install tillyos-plymouth-theme
sudo plymouth-set-default-theme tillyos
# add "splash" to /etc/kernel/cmdline, then rebuild the initramfs:
sudo update-initramfs -u
```

`update-initramfs` makes depthcharge-tools write the kernel slot that is not
booted as a one-shot try, with the current slot kept as the fallback. Still
unmeasured: initramfs and kernel-image size, boot time, DRM handover with
`console=tty0`, and password prompts.

The theme shows a static image only: no animation, no progress bar and no
added delay. Without a graphics device, Plymouth uses its text splash. When
the selected theme is removed, Plymouth falls back to Debian's default theme.
The package then refreshes the initramfs without editing Plymouth's
configuration file.

## Decisions

- **Distribution identification:** `/etc/os-release` is owned by `base-files`
  and stays Debian's (`ID=debian`, `VERSION_ID=13`). Third-party software,
  APT sources, security updates and support tools therefore keep detecting
  Debian. GNOME's About page names Debian accordingly, which is accurate: TillyOS installs
  Debian. Adding an `ID_LIKE` derivative or a `LOGO` field would mean diverting
  a `base-files` file, and is not done.
- **Debian Installer:** the Magneton installer uses Debian's graphical (GTK)
  frontend, with the text (newt) frontend as fallback. The graphical banner
  shows the TillyOS lockup: the image build renders
  [tillyos-installer.svg](../images/banners/tillyos-installer.svg) and its
  high-contrast [dark variant](../images/banners/tillyos-installer-dark.svg)
  over Debian's `logo_debian.png` and `logo_debian_dark.png` in the initrd
  overlay. The banners are 800×75 with plain edges, because the installer
  stretches the edge columns to the screen width. Nothing else is changed:
  titles, questions and the text frontend still come from Debian's packages
  and translated templates, so Debian's attribution stays visible.
- **GDM:** apart from the vendor logo, there is no supported way to restyle the
  greeter without replacing the GNOME Shell theme, so it is left unchanged.
- **Launcher icon:** the GNOME Shell "Show Apps" icon belongs to the shell
  theme. It is left unchanged.
- **Mascots:** Ruby (the mascot) and Dusty (her cat) appear only in the
  optional illustrated wallpapers, never in defaults or system UI.

## Building and testing

```sh
make test
docker build --target tools-package -f docker/Dockerfile -t tillyos-package:trixie .
mkdir -p build/packages
docker run --rm --user "$(id -u):$(id -g)" \
    -v "$PWD/build/packages:/workspace" -v "$PWD:/workspace/source" \
    -w /workspace/source tillyos-package:trixie dpkg-buildpackage --build=all --no-sign
cargo build --locked --bin tillyos --target-dir build/package-test-driver
docker run --rm -v "$PWD/build/packages:/packages:ro" \
    -v "$PWD/build/package-test-driver/debug/tillyos:/usr/local/bin/tillyos:ro" \
    "$(awk '/^FROM/ { print $2; exit }' docker/Dockerfile)" tillyos package test branding /packages
```

The package build validates the GSettings override with
`glib-compile-schemas --strict`. `tillyos package test branding`
runs as root only inside a disposable Debian 13 container. It checks:

- installation, desktop and vendor alternatives, Plasma wallpaper discovery
  paths and Debian's GRUB links;
- light and dark GSettings defaults, existing user wallpapers and accent,
  and Debian release identification;
- that every installed file is owned by its own package;
- that an upgrade keeps an administrator's manual choice;
- that removal restores Debian's alternatives and defaults and leaves no files;
- that every wallpaper entry resolves;
- that Plymouth's initramfs hook copies the theme and the label plugin, and
  still succeeds after removal.

CI runs it after the package build; the native ARM64 result is the required one.

To add a wallpaper, put it under `themes/{light,dark}/background/` and add a
line to [branding/wallpapers.list](../branding/wallpapers.list). `make test`
fails if a wallpaper file is not listed.

## Open work

Artwork and branding work is tracked in issues labelled
[`area: branding`](https://github.com/macg4dave/TillyOS/issues?q=is%3Aissue+is%3Aopen+label%3A%22area%3A+branding%22),
for example full-resolution illustrated wallpapers
([#35](https://github.com/macg4dave/TillyOS/issues/35)) and the on-device
branding and Plymouth checks ([#23](https://github.com/macg4dave/TillyOS/issues/23)).
