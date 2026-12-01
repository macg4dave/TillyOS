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

# Always initialise this value: an inherited value must not admit unknown targets.
case "${2}" in
  armv7l|aarch64) POSSIBLE_TARGET_HOST="aarch64" ;;
  i686|x86_64) POSSIBLE_TARGET_HOST="x86_64" ;;
  riscv64) POSSIBLE_TARGET_HOST="riscv64" ;;
  *)
    echo "unsupported target arch: ${2}" >&2
    exit 1
    ;;
esac

HOST_ARCH=$(uname -m) || exit 1
if [ "$HOST_ARCH" = "${2}" ] || [ "$HOST_ARCH" = "$POSSIBLE_TARGET_HOST" ]; then
  echo ""
  echo "the target arch ${2} is supported by the arch this system is running on: $HOST_ARCH - moving on"
  echo ""
else
  echo ""
  echo "the target arch ${2} is not supported by the arch this system is running on: $HOST_ARCH - giving up"
  echo ""
  exit 1
fi

if [ "${2}" = "i686" ] && { [ "${3}" = "jammy" ] || [ "${3}" = "noble" ]; }; then
  echo ""
  echo "the target arch i686 is only supported for debian as there is no i686 build of ubuntu - giving up"
  echo ""
  exit 1
fi
