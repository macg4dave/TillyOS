#!/bin/sh
# Build a TillyOS release image locally and publish it as a GitHub release.
#
# Usage, from the checkout root (Linux, or Git Bash on Windows with Docker):
#   sh tools/release.sh 1.0.0            # or: make release VERSION=1.0.0
#   DRY_RUN=1 sh tools/release.sh 1.0.0  # everything except tag, push, upload
#
# The release is built from a fresh clone of the commit HEAD names, never from
# the working tree, so uncommitted edits cannot reach a release. Downloads
# (the pinned Debian installer, kernel, firmware and DVD package pool) and
# Cargo's registry are shared with the checkout's build/ directory; the
# compilation and the packages are the clone's own.
#
# Requirements: git, docker, gh (logged in, push rights), coreutils.
# See docs/RELEASING.md for the checklist before running this.
set -eu

fail() {
    printf 'release: %s\n' "$*" >&2
    exit 1
}
log() { printf '==> %s\n' "$*"; }

version=${1:-}
case $version in
    '' | *[!0-9.]* | .* | *. | *..*) fail "usage: tools/release.sh X.Y.Z (got '$version')" ;;
esac
[ "$(printf '%s' "$version" | tr -cd . | wc -c)" -eq 2 ] || fail "version must be X.Y.Z"
tag=v$version
dry_run=${DRY_RUN:-}

root=$(git rev-parse --show-toplevel)
cd "$root"
# Docker on Windows needs Windows paths; Git Bash must not rewrite them.
export MSYS_NO_PATHCONV=1
host_path() { (cd "$1" && { pwd -W 2>/dev/null || pwd; }); }

for tool in git docker gh sha256sum split; do
    command -v "$tool" >/dev/null 2>&1 || fail "$tool is not installed"
done
gh auth status >/dev/null 2>&1 || fail "gh is not logged in (gh auth login)"

# --- What is released -------------------------------------------------------
commit=$(git rev-parse HEAD)
log "Release $tag from commit $commit"
git fetch --quiet --tags origin
[ -n "$(git branch -r --contains "$commit" 2>/dev/null)" ] ||
    fail "commit $commit is not on GitHub; push it first"
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    fail "tag $tag already exists"
fi
if gh release view "$tag" >/dev/null 2>&1; then
    fail "GitHub release $tag already exists"
fi

deb_version=$(git show "$commit:debian/changelog" | sed -n '1s/^[^(]*(\([^)]*\)).*/\1/p')
[ "$deb_version" = "$version" ] ||
    fail "debian/changelog is at '$deb_version', not $version (add a $version entry and commit it)"
changes=$(git show "$commit:CHANGELOG.md" | awk -v v="$version" '
    $0 ~ "^## " { if (found) exit; found = ($2 == v || $2 == "v" v || $2 == "[" v "]") ; next }
    found')
[ -n "$(printf '%s' "$changes" | tr -d '[:space:]')" ] ||
    fail "CHANGELOG.md has no '## $version' section with the release notes"

out=$root/build/release/$tag
src=$out/source
assets=$out/assets
rm -rf "$out"
mkdir -p "$assets" "$root/build/cargo" "$root/build/images"

log "Cloning $commit"
git clone --quiet --no-local --no-checkout "$root" "$src"
git -C "$src" -c advice.detachedHead=false checkout --quiet --detach "$commit"
mkdir -p "$src/build/cargo" "$src/build/images"

# --- Build ------------------------------------------------------------------
log "Building the container images"
docker build -q --target cross-package -f docker/Dockerfile -t tillyos-cross-package:trixie "$src" >/dev/null
docker build -q --platform linux/arm64 --target dev -f docker/Dockerfile -t magneton-dev:trixie "$src" >/dev/null

src_host=$(host_path "$src")
cargo_host=$(host_path "$root/build/cargo")
images_host=$(host_path "$root/build/images")
output=build/images/release-$tag
rm -rf "${root:?}/${output:?}"

log "Building the TillyOS, application and ShellMate packages"
docker run --rm --init --security-opt no-new-privileges:true --cap-drop ALL \
    -v "$src_host:/tmp/source" -v "$cargo_host:/tmp/source/build/cargo" \
    -w /tmp/source -e CARGO_HOME=/tmp/source/build/cargo -e PACKAGE_ARCH=arm64 \
    tillyos-cross-package:trixie sh tools/package-build.sh

log "Building and validating the installer image (about 30 minutes)"
docker run --rm --init --platform linux/arm64 \
    -v "$src_host:/workspace" -v "$cargo_host:/workspace/build/cargo" \
    -v "$images_host:/workspace/build/images" -w /workspace \
    magneton-dev:trixie make installer-build DEBUGVOL= INSTALLER_FLAGS= OUTPUT="$output"

built=$root/$output
image=tillyos-magneton-debian13-dvd-installer-arm64.img
[ -f "$built/$image.zst" ] || fail "the build produced no $image.zst"
(cd "$built" && sha256sum --check --quiet SHA256SUMS) || fail "build checksums do not match"

# --- Assets -----------------------------------------------------------------
name=tillyos-$version-magneton-dvd-arm64.img
cp "$built/$image.zst" "$assets/$name.zst"
cp "$built/reports/build-report.txt" "$assets/tillyos-$version-build-report.txt"
cp "$built/reports/source.json" "$assets/tillyos-$version-source.json"
raw_sha=$(awk -v f="$image" '$2 == f || $2 == "*" f { print $1 }' "$built/SHA256SUMS")
[ -n "$raw_sha" ] || fail "no checksum for $image in the build's SHA256SUMS"
zst_sha=$(sha256sum "$assets/$name.zst" | cut -d' ' -f1)

# GitHub refuses release files of 2 GiB or more: split larger images.
limit=2147483648
size=$(wc -c <"$assets/$name.zst" | tr -d ' ')
parts=
if [ "$size" -ge "$limit" ]; then
    log "Image is $size bytes; splitting into parts under 2 GiB"
    (cd "$assets" && split -b 2000m -d -a 2 "$name.zst" "$name.zst.part" && rm "$name.zst")
    parts=$(cd "$assets" && ls "$name.zst.part"*)
fi

(
    cd "$assets"
    printf '%s  %s\n' "$raw_sha" "$name"
    printf '%s  %s\n' "$zst_sha" "$name.zst"
    for f in $parts tillyos-"$version"-build-report.txt tillyos-"$version"-source.json; do
        sha256sum "$f"
    done
) >"$assets/SHA256SUMS"

if [ -n "$parts" ]; then
    download="Download every \`$name.zst.partNN\` file and join them:

\`\`\`sh
cat $name.zst.part* > $name.zst
\`\`\`"
else
    download="Download \`$name.zst\`."
fi

notes=$out/notes.md
cat >"$notes" <<EOF
TillyOS $version: Debian 13 for Magneton Chromebooks (MediaTek MT8186, ARM64).

## Changes

$changes

## Install

$download Check it and decompress it:

\`\`\`sh
sha256sum --check --ignore-missing SHA256SUMS
zstd -d $name.zst
\`\`\`

Write \`$name\` to a USB stick or SD card of at least 4 GB (it erases the
stick), then follow the [installation guide](https://github.com/macg4dave/TillyOS/blob/$tag/readme.md).
The image carries everything a default installation needs, so no network is
required; with one, the installer also uses Debian's mirror and security
updates.

## Build

- Source: commit \`$commit\` (tag \`$tag\`), built with \`tools/release.sh\`
- Image SHA-256: \`$raw_sha\` (\`$name\`)
- Build report and pinned sources: \`tillyos-$version-build-report.txt\`, \`tillyos-$version-source.json\`
EOF

log "Release $tag is ready in $assets"
ls -l "$assets"

if [ -n "$dry_run" ]; then
    log "DRY_RUN: not tagging, pushing or uploading. Notes: $notes"
    exit 0
fi

# --- Publish ----------------------------------------------------------------
printf 'Publish TillyOS %s publicly on GitHub (tag %s at %s)? [y/N] ' "$version" "$tag" "$commit"
read -r answer || answer=
case $answer in
    y | Y | yes | YES) ;;
    *) fail "not published; the release files stay in $assets" ;;
esac

git tag -a "$tag" -m "TillyOS $version" "$commit"
git push origin "refs/tags/$tag"
# gh uploads every file before it publishes the release.
set -- "$assets"/*
gh release create "$tag" --verify-tag --latest \
    --title "TillyOS $version" --notes-file "$notes" "$@"
log "Published: $(gh release view "$tag" --json url --jq .url)"
