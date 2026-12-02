# shellcheck shell=bash
# Magneton identification for the remaining shell diagnostics. The list of
# compatibles is shared with the Rust tool: systems/chromebook_corsola/magneton-compatibles.txt
ib_magneton_list="$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/../systems/chromebook_corsola/magneton-compatibles.txt"

# Reads compatible strings on stdin; succeeds if any exactly names Magneton.
ib_is_magneton_compatible() {
  local compatible
  [[ -r $ib_magneton_list ]] || { echo "Missing $ib_magneton_list" >&2; return 2; }
  while IFS= read -r compatible; do
    [[ -n $compatible ]] || continue
    if grep -v '^#' "$ib_magneton_list" | grep -Fxq -- "$compatible"; then
      return 0
    fi
  done
  return 1
}
