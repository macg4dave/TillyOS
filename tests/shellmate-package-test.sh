#!/bin/sh
# Install, use, upgrade and remove the shellmate package from a signed APT
# archive built by apps/build-archive.sh. Needs the Debian mirror. Runs as
# root in a disposable Debian 13 container only (see the shellmate workflow):
#   docker run --rm -v "$PWD/build/shellmate-package:/packages:ro" \
#       -v "$PWD/apps:/apps:ro" -v "$PWD/tests:/tests:ro" \
#       debian:13-slim sh /tests/shellmate-package-test.sh
# Shell snippets for the test users are single-quoted on purpose.
# shellcheck disable=SC2016
set -eu

[ -f /.dockerenv ] || [ -n "${TILLYOS_DISPOSABLE:-}" ] || {
    echo "Refusing to run outside a disposable container" >&2
    exit 1
}

fail() {
    echo "FAIL: $*" >&2
    exit 1
}
ok() { echo "ok: $*"; }
installed() { [ "$(dpkg-query -W -f '${db:Status-Abbrev}' "$1" 2>/dev/null)" = "ii " ]; }
update() {
    apt-get update >/tmp/update.log 2>&1 || {
        cat /tmp/update.log >&2
        fail "apt update failed"
    }
    if grep -E '^(W|E|Err):' /tmp/update.log; then fail "apt update reported problems"; fi
}

# Bash as USER with a clean login-like environment; extra VAR=value words
# go before the bash arguments: run USER [VAR=value...] [--] bash-args...
run() {
    user=$1
    shift
    home=$(getent passwd "$user" | cut -d: -f6)
    set -- HOME="$home" USER="$user" LOGNAME="$user" TERM=xterm-256color LANG=C.UTF-8 \
        PATH=/usr/local/bin:/usr/bin:/bin "$@"
    runuser -u "$user" -- env -i "$@"
}
# Prints the ShellMate this interactive shell loaded, or "none"; stderr is
# kept in /tmp/stderr.
probe() { # USER [VAR=value | bash option]...
    user=$1
    shift
    vars='' options=''
    for arg; do
        case $arg in
            *=*) vars="$vars $arg" ;;
            *) options="$options $arg" ;;
        esac
    done
    # shellcheck disable=SC2086
    run "$user" $vars bash $options -i -c 'echo "${SHELLMATE_SYSTEM:-none}"' 2>/tmp/stderr </dev/null
}
expect() { # WANT USER [VAR=value...] [bash options]
    want=$1
    shift
    got=$(probe "$@") || fail "$*: shell failed: $(cat /tmp/stderr)"
    [ "$got" = "$want" ] || fail "$*: expected '$want', got '$got'"
}
# Interactive Bash without a terminal says so; anything else is an error.
clean_stderr() {
    if grep -Ev 'cannot set terminal process group|no job control in this shell' /tmp/stderr |
        grep -Ei 'error|not found|no such file|unexpected|shellmate:|warning'; then
        fail "$1: errors from an interactive shell"
    fi
}
checksums() { sha256sum /etc/skel/.bashrc /etc/skel/.profile /home/alice/.bashrc /home/alice/.profile; }

arch=$(dpkg --print-architecture)
[ "$arch" = arm64 ] || fail "TillyOS is ARM64 only; run this test on arm64 (got $arch)"
export DEBIAN_FRONTEND=noninteractive
echo "== architecture $arch"
set -- /packages/shellmate_*_all.deb
if [ $# -ne 1 ] || [ ! -f "$1" ]; then fail "expected one shellmate_*_all.deb in /packages"; fi
deb=$1
version=$(dpkg-deb -f "$deb" Version)
[ "$(dpkg-deb -f "$deb" Architecture)" = all ] || fail "shellmate is not Architecture: all"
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
apt-cache policy shellmate | grep -q "Candidate: $version" || fail "shellmate $version not in the archive"
ok "shellmate $version available from the signed archive"

echo "== accounts before installation"
original=$(sha256sum </etc/bash.bashrc)
useradd -m -s /bin/bash alice
# alice's own settings must still win over ShellMate's.
cat >>/home/alice/.bashrc <<'EOF'
PS1='alice> '
alias ls='ls --alice'
ALICE_BASHRC=1
EOF
useradd -r -m -d /var/lib/svc -s /bin/bash svc
checksums >/tmp/before

echo "== install"
apt-get install -y -qq shellmate >/dev/null
installed shellmate || fail "shellmate not installed"
for tool in curl iproute2 procps unzip xz-utils; do
    installed "$tool" || installed wget || fail "recommended $tool not installed"
done
[ -L /etc/bash.bashrc ] || fail "/etc/bash.bashrc is not the shellmate link"
[ "$(sha256sum </etc/bash.bashrc.distrib)" = "$original" ] || fail "Debian's bash.bashrc changed"
dpkg-divert --list /etc/bash.bashrc | grep -q 'to /etc/bash.bashrc.distrib by shellmate' ||
    fail "bash.bashrc not diverted"
[ ! -e /usr/share/shellmate/scripts ] || fail "the standalone installer is shipped"
ok "installed; Debian's bash.bashrc diverted unchanged"
# Upstream's downstream packaging contract: PACKAGED note, release COMMIT,
# runnable modules executable, everything else only sourced.
grep -q '^TillyOS (apt): ' /usr/share/shellmate/PACKAGED || fail "no PACKAGED note"
commit=$(cat /usr/share/shellmate/COMMIT)
# Debian container images leave out /usr/share/doc, so read the .deb itself.
dpkg-deb --fsys-tarfile "$deb" | tar -xO ./usr/share/doc/shellmate/changelog.Debian.gz | gzip -dc |
    grep -q "Upstream commit $commit\." || fail "COMMIT $commit is not the packaged commit"
[ -x /usr/share/shellmate/profile.d/sysinfo.sh ] || fail "sysinfo.sh is not executable"
[ ! -x /usr/share/shellmate/profile.d/10-common.sh ] || fail "a sourced-only module is executable"
run alice /usr/share/shellmate/profile.d/sysinfo.sh --kv | grep -q '^os=Linux' || fail "sysinfo.sh --kv"
ok "PACKAGED note, COMMIT $commit, runnable modules"

echo "== interactive shells"
useradd -m -s /bin/bash bob
expect /usr/share/shellmate alice
clean_stderr alice
out=$(run alice bash -i -c 'declare -F sysinfo netinfo extract jdir motd shellmate_doctor >/dev/null &&
    echo "$PS1|$(alias ls)|$ALICE_BASHRC"' 2>/tmp/stderr </dev/null)
[ "$out" = "alice> |alias ls='ls --alice'|1" ] || fail "alice's ~/.bashrc does not win: $out"
clean_stderr "alice helpers"
ok "existing user: ShellMate helpers loaded, ~/.bashrc still applies last"
out=$(run alice bash -i -c 'echo "$SHELLMATE_PACKAGED_ROOT"; shellmate_doctor' 2>/dev/null </dev/null)
printf '%s
' "$out" | head -n1 | grep -qx /usr/share/shellmate || fail "SHELLMATE_PACKAGED_ROOT not exported"
printf '%s
' "$out" | grep -q '^packaged=TillyOS (apt)' || fail "shellmate_doctor does not report the package: $out"
ok "shellmate_doctor reports the TillyOS package"
expect /usr/share/shellmate bob
clean_stderr bob
ok "new user"
expect /usr/share/shellmate alice -l
clean_stderr "alice login"
[ "$(run alice bash -l -i -c 'echo "${SHELLMATE_SYSTEM:-none}"' 2>/dev/null </dev/null)" = /usr/share/shellmate ] ||
    fail "login shell"
ok "login shell"
expect none root
expect none svc
expect none root SHELLMATE=0
expect /usr/share/shellmate root SHELLMATE=1
ok "root and system accounts left alone unless SHELLMATE=1"
for args in "-c" "-l -c"; do
    # shellcheck disable=SC2086
    out=$(run alice PS1='$ ' bash $args 'echo "${SHELLMATE_SYSTEM:-none}"; declare -F sysinfo || true' 2>&1)
    [ "$out" = none ] || fail "non-interactive bash $args loaded ShellMate: $out"
done
printf 'echo "${SHELLMATE_SYSTEM:-none}"\n' >/tmp/script.sh
[ "$(run alice bash /tmp/script.sh 2>&1)" = none ] || fail "a script loaded ShellMate"
expect none alice --posix
expect none alice TERM=dumb
ok "scripts, non-interactive, POSIX and dumb-terminal shells unaffected"

echo "== turning it off and on"
expect none alice SHELLMATE=0
run alice bash -c 'mkdir -p ~/.config/shellmate && touch ~/.config/shellmate/disabled'
expect none alice
expect /usr/share/shellmate alice SHELLMATE=1
run alice bash -c 'rm ~/.config/shellmate/disabled'
expect /usr/share/shellmate alice
cp /etc/default/shellmate /tmp/default
sed -i 's/^SHELLMATE_DEFAULT=enabled/SHELLMATE_DEFAULT=disabled/' /etc/default/shellmate
expect none alice
run bob bash -c 'mkdir -p ~/.config/shellmate && touch ~/.config/shellmate/enabled'
expect /usr/share/shellmate bob
cp /tmp/default /etc/default/shellmate
# A personal copy from ShellMate's own installer: no second ShellMate.
useradd -m -s /bin/bash dave
mkdir /home/dave/.shellmate
cp -R /usr/share/shellmate/profile.d /usr/share/shellmate/VERSION /home/dave/.shellmate/
cp /usr/share/shellmate/shellmate.bash /home/dave/.shellmate/.bash_profile
ln -s /home/dave/.shellmate/.bash_profile /home/dave/.bash_profile
chown -R dave: /home/dave
expect none dave
ok "per-user, per-shell and system-wide switches; personal installs respected"

echo "== upstream test suite against the installed package"
# ShellMate's own tests, from its source at the packaged COMMIT, run against
# /usr/share/shellmate (SHELLMATE_ROOT, upstream's packaging contract).
apt-get install -y -qq --no-install-recommends make >/dev/null
mkdir /tmp/upstream
curl -fsSL "https://codeload.github.com/macg4dave/ShellMate/tar.gz/$commit" |
    tar -xz -C /tmp/upstream --strip-components=1
chown -R alice: /tmp/upstream
run alice SHELLMATE_ROOT=/usr/share/shellmate SHELLMATE_PROFILE=/usr/share/shellmate/shellmate.bash     make -C /tmp/upstream test >/tmp/upstream.log 2>&1 || {
    tail -n 40 /tmp/upstream.log >&2
    fail "upstream tests fail against the package"
}
ok "upstream make test passes against /usr/share/shellmate"

echo "== failures fall back to plain Bash"
printf 'if then\nexit 3\nset -e\nfalse\n' >/usr/share/shellmate/profile.d/zz-broken.sh
out=$(run alice bash -i -c 'echo alive' 2>/dev/null </dev/null) || fail "a broken module broke the shell"
[ "$out" = alive ] || fail "a broken module broke the shell: $out"
rm /usr/share/shellmate/profile.d/zz-broken.sh
mv /usr/share/shellmate/shellmate.bash /tmp/shellmate.bash
expect none alice
clean_stderr "ShellMate missing"
mv /tmp/shellmate.bash /usr/share/shellmate/shellmate.bash
ok "a broken module or a missing ShellMate leaves a working shell"

echo "== bash upgrade keeps both files"
apt-get install -y -qq --reinstall bash >/dev/null
[ -L /etc/bash.bashrc ] || fail "bash reinstall replaced the shellmate link"
[ "$(sha256sum </etc/bash.bashrc.distrib)" = "$original" ] || fail "bash reinstall lost Debian's file"
for leftover in /etc/bash.bashrc.dpkg-*; do
    [ ! -e "$leftover" ] || fail "conffile leftover: $leftover"
done
expect /usr/share/shellmate alice
ok "bash reinstalled through the diversion"

echo "== upgrade"
echo 'BASH_PROFILE_MOTD=0  # local change' >>/etc/default/shellmate
mkdir /tmp/repack /packages-next
dpkg-deb -R "$deb" /tmp/repack
next=$version+test1
sed -i "s/^Version: .*/Version: $next/" /tmp/repack/DEBIAN/control
dpkg-deb -b -Zxz /tmp/repack "/packages-next/shellmate_${next}_all.deb" >/dev/null
sh /apps/build-archive.sh /packages-next /srv/archive-next "$key" >/dev/null
sed -i 's|file:/srv/archive$|file:/srv/archive-next|' /etc/apt/sources.list.d/tillyos.sources
update
apt-get upgrade -y -qq >/dev/null
[ "$(dpkg-query -W -f '${Version}' shellmate)" = "$next" ] || fail "not upgraded to $next"
grep -q '^BASH_PROFILE_MOTD=0  # local change' /etc/default/shellmate || fail "local configuration lost"
if [ ! -L /etc/bash.bashrc ] || [ "$(sha256sum </etc/bash.bashrc.distrib)" != "$original" ]; then
    fail "diversion lost"
fi
[ "$(dpkg-divert --list | grep -c shellmate)" = 1 ] || fail "diversion duplicated"
expect /usr/share/shellmate alice
clean_stderr "after upgrade"
ok "upgraded; local configuration and diversion kept"

echo "== removal"
apt-get remove -y -qq shellmate >/dev/null
if [ ! -f /etc/bash.bashrc ] || [ -L /etc/bash.bashrc ]; then fail "Debian's bash.bashrc not restored"; fi
[ "$(sha256sum </etc/bash.bashrc)" = "$original" ] || fail "restored bash.bashrc differs"
[ ! -e /etc/bash.bashrc.distrib ] || fail "/etc/bash.bashrc.distrib left behind"
dpkg-divert --list | grep -q shellmate && fail "diversion left behind"
for user in alice bob root; do
    out=$(run "$user" bash -i -c 'declare -F sysinfo >/dev/null && echo loaded; echo alive' 2>/tmp/stderr </dev/null)
    [ "$out" = alive ] || fail "$user after removal: $out"
    clean_stderr "$user after removal"
done
[ -f /etc/default/shellmate ] || fail "configuration removed before purge"
apt-get purge -y -qq shellmate >/dev/null
[ ! -e /etc/default/shellmate ] || fail "configuration left after purge"
[ ! -e /usr/share/shellmate ] || fail "/usr/share/shellmate left after purge"
checksums | diff /tmp/before - || fail "personal or skeleton files changed"
ok "removal restores Debian's Bash; purge removes the configuration; home files untouched"

echo "== reinstall"
apt-get install -y -qq shellmate >/dev/null
expect /usr/share/shellmate alice
ok "installs again after purge"
echo "PASS: shellmate $version"
