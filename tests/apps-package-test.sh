#!/bin/sh
# Install, upgrade and remove the TillyOS application collections from a
# signed APT archive built by apps/build-archive.sh, on this architecture.
# Needs the network (Debian, Google, Microsoft and Flathub). Runs as root in
# a disposable Debian 13 container only (see the apps workflow):
#   docker run --rm -v "$PWD/build/apps-packages:/packages:ro" \
#       -v "$PWD/apps:/apps:ro" -v "$PWD/tests:/tests:ro" \
#       debian:13-slim sh /tests/apps-package-test.sh
set -eu

[ -f /.dockerenv ] || [ -n "${TILLYOS_DISPOSABLE:-}" ] || {
    echo "Refusing to run outside a disposable container" >&2
    exit 1
}

fail() { echo "FAIL: $*" >&2; exit 1; }
ok() { echo "ok: $*"; }
installed() { [ "$(dpkg-query -W -f '${db:Status-Abbrev}' "$1" 2>/dev/null)" = "ii " ]; }
recommends() {
    dpkg-deb -f /packages/"$1"_*_all.deb Recommends | tr ',' '\n' | sed 's/[[:space:]]//g; /^$/d'
}
# apt update must report no warnings or errors at all.
update() {
    apt-get update >/tmp/update.log 2>&1 || { cat /tmp/update.log >&2; fail "apt update failed"; }
    if grep -E '^(W|E|Err):' /tmp/update.log; then fail "apt update reported problems"; fi
}
state() { tillyos-apps status | awk -v p="$1" '$2 == p { print $1 }'; }

arch=$(dpkg --print-architecture)
[ "$arch" = arm64 ] || fail "TillyOS is ARM64 only; run this test on arm64 (got $arch)"
export DEBIAN_FRONTEND=noninteractive
echo "== architecture $arch"
apt-get update -qq
apt-get install -y -qq --no-install-recommends apt-utils gpg gpg-agent curl ca-certificates xz-utils >/dev/null

echo "== signed archive"
export GNUPGHOME=/root/gnupg
mkdir -m 700 "$GNUPGHOME"
gpg --batch --quiet --passphrase '' --quick-gen-key 'TillyOS test archive' ed25519 sign never
key=$(gpg --with-colons --list-secret-keys | awk -F: '$1 == "fpr" { print $10; exit }')
sh /apps/build-archive.sh /packages /srv/archive "$key" >/dev/null
install -m 0644 /srv/archive/tillyos-archive-keyring.asc /usr/share/keyrings/tillyos-test.asc
cat >/etc/apt/sources.list.d/tillyos.sources <<'EOF'
Types: deb
URIs: file:/srv/archive
Suites: trixie
Components: main
Signed-By: /usr/share/keyrings/tillyos-test.asc
EOF
update
apt-cache policy tillyos-apps | grep -q 'file:/srv/archive trixie/main' || fail "archive not used"
ok "archive verifies with its key"

# The same archive signed by another key must be refused.
cp -r /srv/archive /srv/forged
GNUPGHOME=/root/forged
export GNUPGHOME
mkdir -m 700 "$GNUPGHOME"
gpg --batch --quiet --passphrase '' --quick-gen-key 'Forged' ed25519 sign never
gpg --batch --yes --clearsign -o /srv/forged/dists/trixie/InRelease /srv/forged/dists/trixie/Release
sed -i 's|file:/srv/archive|file:/srv/forged|' /etc/apt/sources.list.d/tillyos.sources
apt-get update >/tmp/forged.log 2>&1 || true
grep -q '^[WE]:.*/srv/forged' /tmp/forged.log || { cat /tmp/forged.log; fail "no signature error"; }
apt-cache policy tillyos-apps | grep -q 'file:/srv/forged' && fail "forged archive is in use"
sed -i 's|file:/srv/forged|file:/srv/archive|' /etc/apt/sources.list.d/tillyos.sources
GNUPGHOME=/root/gnupg
update
ok "archive with another key's signature refused"

echo "== every standard application resolves on $arch"
apt-get install -s tillyos-apps-full >/tmp/full.sim || fail "tillyos-apps-full does not resolve"
missing=
for collection in internet media office tools dev; do
    for app in $(recommends "tillyos-apps-$collection"); do
        grep -q "^Inst $app " /tmp/full.sim || installed "$app" || missing="$missing $app"
    done
done
[ -z "$missing" ] || fail "not installable on $arch:$missing"
for collection in tillyos-apps tillyos-apps-internet tillyos-apps-media tillyos-apps-office \
    tillyos-apps-tools tillyos-apps-dev; do
    grep -q "^Inst $collection " /tmp/full.sim || fail "tillyos-apps-full lacks $collection"
done
grep -q '^Inst tillyos-apps-extra ' /tmp/full.sim && fail "tillyos-apps-full pulls in third-party applications"
ok "tillyos-apps-full: $(grep -c '^Inst ' /tmp/full.sim) packages, all recommended applications included"

echo "== install, remove one application, upgrade, remove the collection"
apt-get install -y -qq tillyos-apps-tools >/dev/null
for app in $(recommends tillyos-apps-tools); do installed "$app" || fail "$app not installed"; done
[ "$(state jq)" = installed ] || fail "status does not show jq installed"
ok "tillyos-apps-tools installed every application"
apt-get remove -y -qq htop >/dev/null
installed tillyos-apps-tools || fail "removing htop removed the collection"
[ "$(state htop)" = available ] || fail "status does not offer htop again"
ok "an application can be removed on its own"

# Version guard: changed content at a published version is refused.
mkdir /tmp/v2
cp /packages/tillyos-apps-common_*_all.deb /packages/tillyos-apps-tools_*_all.deb /tmp/v2/
dpkg-deb -R /tmp/v2/tillyos-apps-tools_*_all.deb /tmp/tools
rm /tmp/v2/tillyos-apps-tools_*_all.deb
sed -i 's/^Recommends: /Recommends: hello, /' /tmp/tools/DEBIAN/control
dpkg-deb -b /tmp/tools /tmp/v2/tillyos-apps-tools_same_all.deb >/dev/null
if sh /apps/build-archive.sh /tmp/v2 /srv/rejected "$key" file:///srv/archive >/tmp/guard.log 2>&1; then
    fail "changed package published at an unchanged version"
fi
grep -q 'differs from the published package' /tmp/guard.log || { cat /tmp/guard.log; fail "wrong guard error"; }
version=$(dpkg-deb -f /tmp/v2/tillyos-apps-tools_same_all.deb Version)
sed -i "s/^Version: .*/Version: $version+test1/" /tmp/tools/DEBIAN/control
rm /tmp/v2/tillyos-apps-tools_same_all.deb
dpkg-deb -b /tmp/tools /tmp/v2/tillyos-apps-tools_new_all.deb >/dev/null
sh /apps/build-archive.sh /tmp/v2 /srv/archive2 "$key" file:///srv/archive >/tmp/guard.log
grep -q "^unchanged: tillyos-apps-common $version" /tmp/guard.log || fail "published package not reused"
for deb in /srv/archive/pool/main/*.deb; do
    case "${deb##*/}" in
        tillyos-apps-tools_*) continue ;;
    esac
    cmp -s "$deb" "/srv/archive2/pool/main/${deb##*/}" ||
        fail "partial publish lost or changed ${deb##*/}"
done
ok "republishing requires a new version and preserves packages from other builds"

sed -i 's|file:/srv/archive$|file:/srv/archive2|' /etc/apt/sources.list.d/tillyos.sources
update
apt-get upgrade -y -qq --with-new-pkgs >/dev/null
expect_version=$(dpkg-query -W -f '${Version}' tillyos-apps-tools)
[ "$expect_version" = "$version+test1" ] || fail "collection not upgraded ($expect_version)"
installed hello || fail "upgrade did not install the newly recommended hello"
installed htop && fail "upgrade reinstalled the removed htop"
ok "apt upgrade adds new applications and keeps removed ones removed"

apt-get remove -y -qq tillyos-apps-tools >/dev/null
installed jq || fail "removing the collection removed jq"
apt-get autoremove -s | grep -q '^Remv jq ' || fail "jq not autoremovable after the collection"
ok "removing the collection keeps its applications, which autoremove can then remove"
apt-get install -y -qq tillyos-apps-tools >/dev/null

echo "== tillyos-apps-extra and vendor repositories"
apt-get install -y -qq tillyos-apps-extra >/dev/null
for app in google-chrome-stable code; do
    installed "$app" && fail "$app installed without its repository"
    [ "$(state "$app")" = needs-repo ] || fail "status: $app should need its repository"
done
ok "extra installs without vendor repositories; status names the repository packages"

sources=/etc/apt/sources.list.d
apt-get install -y -qq tillyos-repo-google-chrome tillyos-repo-vscode >/dev/null
for file in google-chrome.sources tillyos-vscode.sources; do
    head -n 1 "$sources/$file" | grep -q '^# Added by tillyos-repo-' || fail "$file not added"
done
grep -qx "Architectures: $arch" "$sources/google-chrome.sources" || fail "wrong architecture"
[ "$(state code)" = unknown ] || fail "status: lists not yet downloaded should be unknown"
update
for app in google-chrome-stable code; do
    [ "$(state "$app")" = available ] || fail "$app not available for $arch"
done
ok "Google and Microsoft repositories verify with the packaged keys"

apt-get install -y -qq google-chrome-stable code >/dev/null
head -n 1 "$sources/google-chrome.sources" | grep -q '^# Added by tillyos-repo-' &&
    fail "Chrome did not take over its repository file"
[ -e "$sources/vscode.sources" ] && fail "code added a second repository"
update
[ "$(grep -l 'dl.google.com' "$sources"/* | wc -l)" -eq 1 ] || fail "duplicate Chrome sources"
ok "vendor packages installed; one source each and apt update is clean"

apt-get remove -y -qq code >/dev/null
update
[ "$(state code)" = available ] || fail "Microsoft repository lost when code was removed"
apt-get purge -y -qq tillyos-repo-vscode tillyos-repo-google-chrome >/dev/null
[ ! -e "$sources/tillyos-vscode.sources" ] || fail "Microsoft repository left behind"
[ ! -e /usr/share/keyrings/tillyos-vscode.gpg ] || fail "Microsoft key left behind"
[ -e "$sources/google-chrome.sources" ] || fail "Chrome's own repository was removed"
update
apt-get purge -y -qq google-chrome-stable >/dev/null
[ ! -e "$sources/google-chrome.sources" ] || fail "Chrome repository left after purging Chrome"
update
ok "repository packages remove only what they still own"

echo "== Flathub applications"
tillyos-apps flatpak --dry-run >/tmp/flatpak.log
cat /tmp/flatpak.log
grep -q '^would install: io.missioncenter.MissionCenter$' /tmp/flatpak.log || fail "Mission Center not offered"
grep -q '^unsupported: com.discordapp.Discord ' /tmp/flatpak.log || fail "Discord (x86-64 only) not reported unsupported"
flatpak remotes --system --columns=name | grep -qx flathub && fail "dry run added Flathub"
if https_proxy=http://127.0.0.1:9 tillyos-apps flatpak --dry-run >/tmp/offline.log 2>&1; then
    fail "unreachable Flathub not reported"
fi
grep -q 'could not' /tmp/offline.log || { cat /tmp/offline.log; fail "wrong offline error"; }
ok "Flathub: unsupported applications and unreachable Flathub are reported differently"

echo "== removal"
apt-get purge -y -qq tillyos-apps-extra tillyos-apps-tools tillyos-apps-common >/dev/null
[ ! -e /usr/share/tillyos-apps ] || fail "/usr/share/tillyos-apps left behind"
[ -z "$(dpkg --audit)" ] || fail "dpkg --audit reports problems"
echo "All application collection checks passed on $arch."
