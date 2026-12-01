# shellcheck shell=bash
# Linux v6.18 mt8186-corsola-magneton-sku39321{6,7,8}.dts defines these
# Steelix-named compatibility strings for Magneton. Generic Steelix is insufficient.
ib_is_magneton_compatible() {
  local compatible
  while IFS= read -r compatible; do
    case "$compatible" in
      google,magneton|google,steelix-sku393216|google,steelix-sku393217|google,steelix-sku393218|google,steelix-sku393219|google,steelix-sku393220|google,steelix-sku393221)
        return 0 ;;
    esac
  done
  return 1
}
