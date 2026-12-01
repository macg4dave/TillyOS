#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
for file in AGENTS.md ROADMAP.md HARDWARE.md HANDOFF.md TESTING.md CHANGELOG.md docs/DEBIAN-INSTALLER.md docs/DEVELOPMENT.md systems/chromebook_corsola/installer.lock.json systems/chromebook_corsola/installer/firmware.lock.json systems/chromebook_corsola/installer/overlay/preseed.cfg; do
    test -s "$file" || { printf 'Missing: %s\n' "$file" >&2; exit 1; }
done
# Use a temporary list so find errors cannot be silently lost in process substitution.
list=$(mktemp)
trap 'rm -f -- "$list"' EXIT
find systems/chromebook_corsola tools tests -type f -name '*.sh' -print0 >"$list"
count=0
while IFS= read -r -d '' script; do
    bash -n "$script"
    count=$((count + 1))
done <"$list"
printf 'Parsed %s shell scripts; required files present.\n' "$count"
python3 - <<'PY'
from pathlib import Path
import re
from urllib.parse import unquote, urlsplit
documents = [Path(name) for name in ("AGENTS.md", "ROADMAP.md", "HARDWARE.md", "HANDOFF.md", "TESTING.md", "CHANGELOG.md", "readme.md")]
documents += list(Path("docs").glob("*.md"))
for document in documents:
    for target in re.findall(r"\]\(([^)\s]+)\)", document.read_text(encoding="utf-8")):
        parsed = urlsplit(target)
        if parsed.scheme or not parsed.path:
            continue
        if not (document.parent / unquote(parsed.path)).exists():
            raise SystemExit(f"Broken local documentation link: {document} -> {target}")
print("Local documentation links resolve.")
PY
