# shellcheck shell=bash
# Sourced before any build stage can download, mount or modify an image.
if [[ $# != 3 ]]; then
  echo "Usage: $0 chromebook_corsola aarch64 trixie" >&2
  echo 'Only Lenovo Magneton (82XJ), Debian 13 ARM64 is supported.' >&2
  exit 1
fi
. scripts/target-functions.sh
ib_check_arch_release "$2" "$3" || exit 1
[[ "$1" == chromebook_corsola && -f systems/chromebook_corsola/arch.txt ]] || {
  echo "Unsupported system: $1 (only Magneton via chromebook_corsola)" >&2; exit 1;
}
