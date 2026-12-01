#!/usr/bin/env python3
"""Check project documentation and vector artwork without running build scripts."""
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
errors = []
documents = [
    "readme.md", "AGENTS.md", "ROADMAP.md", "HARDWARE.md",
    "CONTRIBUTING.md", "docs/RELEASING.md", "images/README.md",
    "images/STYLE-GUIDE.md", "images/screenshots/README.md", "LICENSE.md",
]
for name in documents:
    path = ROOT / name
    if not path.is_file():
        errors.append(f"Missing document: {name}")
        continue
    for target in re.findall(r"\]\(([^\s)]+)\)", path.read_text(encoding="utf-8")):
        if ":" in target or target.startswith("#"):
            continue
        target = target.split("#", 1)[0]
        if target and not (path.parent / target).exists():
            errors.append(f"{name}: missing local link {target}")

for path in sorted((ROOT / "images").rglob("*.svg")):
    try:
        root = ET.parse(path).getroot()
        if root.tag != "{http://www.w3.org/2000/svg}svg":
            errors.append(f"{path.relative_to(ROOT)}: not an SVG root")
    except ET.ParseError as exc:
        errors.append(f"{path.relative_to(ROOT)}: {exc}")

if errors:
    print("\n".join(errors), file=sys.stderr)
    sys.exit(1)
print("Project documents and SVGs validated.")
