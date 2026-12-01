# shellcheck shell=bash
ib_check_arch_release() {
  case "$1" in
    armv7l|aarch64) POSSIBLE_TARGET_HOST=aarch64 ;;
    i686|x86_64) POSSIBLE_TARGET_HOST=x86_64 ;;
    riscv64) POSSIBLE_TARGET_HOST=riscv64 ;;
    *) echo "Unsupported architecture: $1" >&2; return 1 ;;
  esac
  case "$2" in
    bookworm|trixie|forky|jammy|noble) ;;
    *) echo "Unsupported release: $2" >&2; return 1 ;;
  esac
  if [[ $1 == i686 && ( $2 == jammy || $2 == noble ) ]] ||
     [[ $1 == riscv64 && $2 != trixie && $2 != forky ]]; then
    echo "Unsupported architecture/release: $1 $2" >&2; return 1
  fi
  HOST_ARCH=$(uname -m) || return 1
  [[ "$HOST_ARCH" == "$1" || "$HOST_ARCH" == "$POSSIBLE_TARGET_HOST" ]] || {
    echo "Host $HOST_ARCH cannot build $1" >&2; return 1;
  }
}
