# shellcheck shell=bash
# Downstream policy: one target architecture and one Debian release.
ib_check_arch_release() {
  [[ "$1" == aarch64 ]] || {
    echo "Unsupported architecture: $1 (Magneton requires aarch64)" >&2; return 1;
  }
  [[ "$2" == trixie ]] || {
    echo "Unsupported release: $2 (only Debian 13 trixie is supported)" >&2; return 1;
  }
  export POSSIBLE_TARGET_HOST=aarch64
  HOST_ARCH=$(uname -m) || return 1
  [[ "$HOST_ARCH" == aarch64 ]] || {
    echo "Host $HOST_ARCH cannot build $1" >&2; return 1;
  }
}
