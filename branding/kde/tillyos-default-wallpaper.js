// TillyOS: give each desktop that still shows Plasma's default wallpaper a
// TillyOS SVG wallpaper picked at random. Plasma runs this update script once
// per user, also on the first login; a wallpaper the user chose is kept.
// The list is filled in when tillyos-branding is built (branding/Makefile).
const wallpapers = [@WALLPAPERS@];
const choice = wallpapers[Math.floor(Math.random() * wallpapers.length)];
const image = "file:///usr/share/wallpapers/" + choice + "/";

for (const desktop of desktops()) {
    if (desktop.wallpaperPlugin !== "org.kde.image") {
        continue;
    }
    desktop.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    const current = String(desktop.readConfig("Image", "") || "");
    // Breeze names its default by package ID. Plasma can also save its
    // installed location. Leave other packages and custom images alone.
    const breezeDefault = current === "Next"
        || /^(?:file:\/\/)?\/usr\/share\/wallpapers\/Next\/?$/.test(current);
    if (current !== "" && !breezeDefault) {
        continue;
    }
    desktop.writeConfig("Image", image);
}
