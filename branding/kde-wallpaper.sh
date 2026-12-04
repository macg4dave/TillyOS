#!/bin/sh
# Install one wallpaper as a KDE Plasma wallpaper package (KPackage):
#   kde-wallpaper.sh DESTDIR NAME LIGHT DARK
# LIGHT and DARK are repository-relative files or "-" (no variant: the other
# file is used in both styles). Plasma lists packages in /usr/share/wallpapers
# and switches between images/ and images_dark/ with the colour scheme.
# Prints the package's directory name.
set -eu
destdir=$1 name=$2 light=$3 dark=$4
[ "$light" != - ] || light=$dark
[ "$dark" != - ] || dark=$light
id=$(printf '%s' "$name" | tr -c 'A-Za-z0-9' '-' | tr -s '-' | sed 's/^-//; s/-$//')
dir=$destdir/usr/share/wallpapers/$id
size() {
    # Plasma picks the image whose WIDTHxHEIGHT file name best fits the screen.
    case $1 in
        *.svg) echo 1920x1080 ;;
        # PNG: big-endian width and height follow the 8-byte signature and
        # the IHDR chunk's length and type.
        *.png) od -An -tu1 -j16 -N8 "$1" | awk 'NF == 8 {
                   printf "%dx%d\n", (($1 * 256 + $2) * 256 + $3) * 256 + $4,
                                     (($5 * 256 + $6) * 256 + $7) * 256 + $8 }' ;;
    esac
}
install_image() {
    ext=${2##*.}
    px=$(size "../$2")
    [ -n "$px" ] || { echo "kde-wallpaper.sh: unknown size of $2" >&2; exit 1; }
    install -D -m0644 "../$2" "$dir/contents/$1/$px.$ext"
}
install_image images "$light"
[ "$dark" = "$light" ] || install_image images_dark "$dark"
cat >"$dir/metadata.json" <<EOF
{
    "KPlugin": {
        "Id": "$id",
        "Name": "$name",
        "License": "GPL-3.0-only",
        "Authors": [
            {
                "Name": "TillyOS contributors"
            }
        ]
    }
}
EOF
chmod 0644 "$dir/metadata.json"
echo "$id"
