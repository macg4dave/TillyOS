#!/bin/sh
# Build the shellmate Debian package from an upstream ShellMate release.
#
#   shellmate/build-package.sh resolve            print tag=, commit=, version=
#   shellmate/build-package.sh build OUTPUT_DIR   build OUTPUT_DIR/shellmate_*_all.deb
#
# The upstream project (https://github.com/macg4dave/ShellMate) is never
# copied into TillyOS. By default the latest stable GitHub release is used.
# A workflow resolves it once and passes it on, so every step of one build
# uses the same release:
#
#   SHELLMATE_TAG     release tag, e.g. v4.0.0 (default: the latest release)
#   SHELLMATE_COMMIT  the commit that tag must point to (checked when set)
#   SHELLMATE_SHA256  the SHA-256 the release tarball must have (checked when
#                     set; the workflow passes the one whose GitHub build
#                     provenance attestation it verified)
#   GITHUB_TOKEN      optional, for the GitHub API rate limit
#
# The Debian version is <upstream version>-<shellmate/revision>. Raise the
# revision when the packaging in shellmate/debian changes.
# The release tarball is checked against the release's SHA256SUMS, its
# VERSION and COMMIT files against the tag and commit (upstream's downstream
# packaging contract), and every shell file with bash -n.
# Needs curl, jq, tar, bash, dpkg-dev and debhelper.
set -eu
export LC_ALL=C

repo=${SHELLMATE_REPO:-macg4dave/ShellMate}
api=https://api.github.com/repos/$repo
here=$(cd "$(dirname "$0")" && pwd)

fail() {
    echo "shellmate: $*" >&2
    exit 1
}

get() { # URL OUTPUT
    if [ -n "${GITHUB_TOKEN:-}" ] && [ "${1#"$api"}" != "$1" ]; then
        curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -H "Authorization: Bearer $GITHUB_TOKEN" \
            -H 'Accept: application/vnd.github+json' -o "$2" "$1"
    else
        curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$2" "$1"
    fi
}

# Sets tag, commit, upstream, version and date (RFC 2822, from the release).
resolve() {
    work=$1
    if [ -n "${SHELLMATE_TAG:-}" ]; then
        get "$api/releases/tags/$SHELLMATE_TAG" "$work/release.json" ||
            fail "no release $SHELLMATE_TAG in $repo"
    else
        get "$api/releases/latest" "$work/release.json" ||
            fail "cannot look up the latest release of $repo"
    fi
    tag=$(jq -r '.tag_name // ""' "$work/release.json")
    # A stable release: published, not a draft or pre-release, vX.Y.Z.
    jq -e '.draft == false and .prerelease == false' "$work/release.json" >/dev/null ||
        fail "$tag is a draft or pre-release"
    upstream=$(printf '%s\n' "$tag" | sed -n 's/^v\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)$/\1/p')
    [ -n "$upstream" ] || fail "release tag '$tag' is not vX.Y.Z"
    get "$api/commits/$tag" "$work/commit.json" || fail "cannot resolve $tag to a commit"
    commit=$(jq -r '.sha // ""' "$work/commit.json")
    printf '%s\n' "$commit" | grep -Eq '^[0-9a-f]{40}$' || fail "bad commit for $tag: '$commit'"
    if [ -n "${SHELLMATE_COMMIT:-}" ] && [ "$commit" != "$SHELLMATE_COMMIT" ]; then
        fail "$tag now points to $commit, not $SHELLMATE_COMMIT; it was moved during the build"
    fi
    revision=$(tr -d '[:space:]' <"$here/revision")
    printf '%s\n' "$revision" | grep -Eq '^[1-9][0-9]*$' || fail "shellmate/revision is not a number"
    version=$upstream-$revision
    published=$(jq -r '.published_at // ""' "$work/release.json")
    date=$(date -u -R -d "$published") || fail "bad release date '$published'"
}

# Download and check the release tarball; prints the unpacked source path.
fetch() {
    work=$1
    name=shellmate-$upstream
    base=https://github.com/$repo/releases/download/$tag
    mkdir "$work/download" "$work/source"
    get "$base/$name.tar.gz" "$work/download/$name.tar.gz" || fail "cannot download $name.tar.gz"
    get "$base/SHA256SUMS" "$work/download/SHA256SUMS" || fail "cannot download SHA256SUMS"
    (cd "$work/download" && grep -E "^[0-9a-f]{64}  \*?$name\.tar\.gz\$" SHA256SUMS | sha256sum -c --strict) >&2 ||
        fail "$name.tar.gz does not match the release's SHA256SUMS"
    if [ -n "${SHELLMATE_SHA256:-}" ]; then
        [ "$(sha256sum <"$work/download/$name.tar.gz" | cut -d' ' -f1)" = "$SHELLMATE_SHA256" ] ||
            fail "$name.tar.gz is not the attested file ($SHELLMATE_SHA256)"
    fi
    # Only plain files and directories, all under $name/.
    tar -tzvf "$work/download/$name.tar.gz" | awk -v n="$name" '
        substr($1, 1, 1) !~ /^[-d]$/ { print "not a plain file: " $NF; bad = 1 }
        { path = $NF } path != n && path != n "/" && index(path, n "/") != 1 { print "outside " n ": " path; bad = 1 }
        path ~ /(^|\/)\.\.(\/|$)/ { print "unsafe path: " path; bad = 1 }
        END { exit bad }' >&2 || fail "unexpected entries in $name.tar.gz"
    tar -xzf "$work/download/$name.tar.gz" -C "$work/source" --no-same-owner --no-same-permissions
    src=$work/source/$name
    [ "$(tr -d '[:space:]' <"$src/VERSION")" = "$upstream" ] || fail "VERSION in $name.tar.gz is not $upstream"
    # Releases after 3.1.1 record the commit they were built from.
    if [ -f "$src/COMMIT" ]; then
        [ "$(tr -d '[:space:]' <"$src/COMMIT")" = "$commit" ] || fail "COMMIT in $name.tar.gz is not $commit"
    fi
    for file in .bash_profile profile.d/10-common.sh; do
        [ -f "$src/$file" ] || fail "$name.tar.gz lacks $file"
    done
    for file in "$src/.bash_profile" "$src"/profile.d/*.sh; do
        bash -n "$file" || fail "syntax error in ${file#"$src"/}"
    done
}

build() {
    out=$1 work=$2
    fetch "$work"
    cp -R "$here/debian" "$src/debian"
    # Modes from the checkout (or a Windows mount) must not matter.
    find "$src/debian" -type f -exec chmod 0644 {} +
    chmod 0755 "$src/debian/rules"
    cat >"$src/debian/changelog" <<EOF
shellmate ($version) trixie; urgency=medium

  * ShellMate $tag, packaged for TillyOS.
  * Upstream commit $commit.

 -- TillyOS contributors <noreply@github.com>  $date
EOF
    (cd "$src" && dpkg-buildpackage -b -us -uc) >&2
    mkdir -p "$out"
    deb=$work/source/shellmate_${version}_all.deb
    [ -f "$deb" ] || fail "dpkg-buildpackage did not produce ${deb##*/}"
    cp "$deb" "$out/"
    echo "built: $out/${deb##*/}" >&2
}

[ $# -ge 1 ] || fail "usage: $0 resolve | build OUTPUT_DIR"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
case $1 in
    resolve)
        resolve "$work"
        printf 'tag=%s\ncommit=%s\nversion=%s\n' "$tag" "$commit" "$version"
        ;;
    build)
        [ $# -eq 2 ] || fail "usage: $0 build OUTPUT_DIR"
        resolve "$work"
        echo "shellmate: $tag ($commit) as $version" >&2
        build "$2" "$work"
        ;;
    *) fail "usage: $0 resolve | build OUTPUT_DIR" ;;
esac
