"""Refresh ARM64 download estimates using python3-apt and an empty target status.

Use trixie, updates, security and the signed browser and editor repositories.
The DVD pool approximates what is already available during installation.
"""
from pathlib import Path
import json

import apt
import apt_pkg

root = Path(__file__).resolve().parent
dvd = root.parent / "systems/chromebook_corsola/installer/dvd-packages.lock.json"
available = {p["package"] for p in json.loads(dvd.read_text())["packages"]}
catalogue = root / "catalogue.tsv"
rows = [line.split("\t") for line in catalogue.read_text().splitlines()]
cache = apt.Cache()
if apt_pkg.config.find("APT::Architecture") != "arm64" or any(p.is_installed for p in cache):
    raise SystemExit("Use an isolated ARM64 APT configuration with empty status")

# Upstream .deb release files pinned in centre, outside Debian's package lists.
assets = {"localsend": 24645086, "mailspring": 187884416, "webmin": 25644358}
packages = {name.lstrip("*"): apps.split() for _, name, _, apps, _ in rows}
for row in rows:
    key = row[1].lstrip("*")
    names = set(packages[key])
    if key == "dev":
        for part in ("git", "rust", "cpp", "docker", "tools", "files", "virtual"):
            names.update(packages[part])
    cache.clear()
    for name in sorted(names - assets.keys()):
        cache[name].mark_install()
    if cache.broken_count:
        raise SystemExit(f"Unresolved dependencies for {key}")
    total = sum(assets.get(name, 0) for name in names)
    total += sum(p.candidate.size for p in cache.get_changes()
                 if p.marked_install and p.name not in available)
    row[4] = str(max(1, total))
catalogue.write_bytes("".join("\t".join(row) + "\n" for row in rows).encode())
