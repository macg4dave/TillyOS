#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Source only the argument guard. Never execute a privileged build stage.
count=0
check() {
    local expected=$1 host=$2 status=0
    shift 2
    if (
        uname() {
            [[ "$host" != unavailable ]] || return 1
            printf '%s\n' "$host"
        }
        export POSSIBLE_TARGET_HOST=$host
        set -- "$@"
        # shellcheck source=scripts/args-and-arch-check-functions.sh
        . scripts/args-and-arch-check-functions.sh
    ) >/dev/null 2>&1; then
        status=0
    else
        status=$?
    fi
    if [[ "$status" != "$expected" ]]; then
        printf 'FAIL: host=%s args=[%s] expected=%s actual=%s\n' "$host" "$*" "$expected" "$status" >&2
        exit 1
    fi
    count=$((count + 1))
}

check 1 aarch64
check 1 aarch64 chromebook_corsola aarch64
check 1 aarch64 chromebook_corsola aarch64 trixie extra
check 0 aarch64 chromebook_corsola aarch64 trixie
check 0 aarch64 chromebook_corsola armv7l trixie
check 0 armv7l chromebook_snow armv7l bookworm
check 0 x86_64 chromebook_x86_uefi x86_64 trixie
check 0 x86_64 chromebook_x86_mbr i686 bookworm
check 0 i686 chromebook_x86_mbr i686 trixie
check 0 riscv64 starfive_visionfive2 riscv64 trixie
check 1 x86_64 chromebook_corsola aarch64 trixie
check 1 armv7l chromebook_corsola aarch64 trixie
check 1 aarch64 chromebook_corsola '' trixie
check 1 aarch64 chromebook_corsola unsupported trixie
check 1 aarch64 chromebook_corsola 'aarch64 x86_64' trixie
check 1 x86_64 chromebook_x86_mbr i686 jammy
check 1 x86_64 chromebook_x86_mbr i686 noble
check 1 unavailable chromebook_corsola aarch64 trixie
check 1 aarch64 unknown aarch64 trixie
check 1 aarch64 ../chromebook_corsola aarch64 trixie
check 1 aarch64 chromebook_snow aarch64 trixie
check 1 aarch64 chromebook_corsola aarch64 unsupported
check 1 aarch64 chromebook_corsola aarch64 ../trixie
check 1 riscv64 starfive_visionfive2 riscv64 bookworm
printf 'PASS: %s argument guard cases (no build stages executed).\n' "$count"
