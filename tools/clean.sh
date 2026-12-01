#!/usr/bin/env bash
set -euo pipefail
# Only empty transient directories: never recursively delete cached trees or images.
base=${IB_BASE:-/compile/local}
[[ $base == /* && $base != / && -d $base && ! -L $base ]] || exit 1
exec 9>"$base/.imagebuilder.lock"
flock -n 9 || { echo 'Build workspace is busy' >&2; exit 1; }
for dir in "$base/imagebuilder-mnt" "$base"/inspect.* "$base"/preflight.*; do
  [[ -d $dir && ! -L $dir ]] || continue
  if findmnt -rn -o TARGET | grep -Fqx "$dir"; then echo "Still mounted: $dir" >&2; exit 1; fi
  rmdir -- "$dir"
done
echo 'Removed empty transient directories only; caches, roots and images retained.'
