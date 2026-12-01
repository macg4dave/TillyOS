#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# shellcheck source=scripts/board-functions.sh
. scripts/board-functions.sh
for sku in 393216 393217 393218 393219 393220 393221; do
  printf 'google,steelix-sku%s\ngoogle,steelix\nmediatek,mt8186\n' "$sku" | ib_is_magneton_compatible
done
for compatible in google,steelix-sku131072 google,steelix mediatek,mt8186 google,steelix-sku393221-extra; do
  if printf '%s\n' "$compatible" | ib_is_magneton_compatible; then
    echo "Non-Magneton accepted: $compatible" >&2; exit 1
  fi
done
echo 'PASS: six upstream Magneton SKU aliases; generic/wrong Steelix and prefix matches rejected.'
