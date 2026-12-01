# shellcheck shell=bash
# this file is supposed to be sourced by the get-files, create-fs and create-image shell scripts

if [ "$#" != "3" ]; then
  echo ""
  echo "usage: ${0} system arch release"
  echo ""
  echo "possible system options:"
  for i in systems/*; do
    if [ -f "$i/arch.txt" ]; then
      printf -- '- %s - ' "${i##*/}"
      cat "$i/arch.txt"
    fi
  done
  echo ""
  echo "possible arch options:"
  echo "- armv7l - 32bit (can also be chosen for an aarch64 arch)"
  echo "- aarch64 - 64bit"
  echo "- i686 - 32bit (can also be chosen for an x86_64 arch)"
  echo "- x86_64 - 64bit"
  echo "- riscv64 - 64bit (only supported with trixie and forky)"
  echo ""
  echo "possible release options:"
  echo "- bookworm - debian bookworm (deprecated)"
  echo "- trixie - debian trixie (recommended)"
  echo "- forky - debian forky (experimental)"
  # no longer mention ubuntu support as its not properly maintained anymore
  # the ubuntu related code still remains in the tree for now in case someone
  # wants to work on it to bring it back
  #echo "- jammy - ubuntu jammy (deprecated)"
  #echo "- noble - ubuntu noble (wip)"
  echo ""
  echo "example: ${0} chromebook_kukui aarch64 trixie"
  echo ""
  exit 1
fi

. scripts/target-functions.sh
ib_check_arch_release "$2" "$3" || exit 1
[[ "$1" =~ ^[a-z0-9_]+$ && -f "systems/$1/arch.txt" ]] || {
  echo "Unsupported system: $1" >&2; exit 1;
}
board_arch=$(cat "systems/$1/arch.txt")
[[ "$board_arch" == "$2" || "$board_arch" == "$POSSIBLE_TARGET_HOST" ]] || {
  echo "System $1 does not support $2" >&2; exit 1;
}
