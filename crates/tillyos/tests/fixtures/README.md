# Test fixtures

Unchanged files from the Debian packages the DVD lock pins
(`systems/chromebook_corsola/installer/dvd-packages.lock.json`), so the
installer hooks are tested against what they really edit. Refresh them when a
re-pin changes these packages.

| File | Source | Package SHA256 |
| --- | --- | --- |
| `debian-tasks.desc` | `/usr/share/tasksel/descs/debian-tasks.desc` from `tasksel-data` 3.81 | `d9914ef286d747f04dd630d0eb135573671a51834c77fcef1ae6390c48b4da2b` |
| `xfce4-panel-default.xml` | `/etc/xdg/xfce4/panel/default.xml` from `xfce4-panel` 4.20.4-1 (arm64) | `1001b52e19e95175fac111589337838558d3d8dba2ad0a94e124a45e02daaa7e` |

Both are GPL-2+ data files of their Debian packages (tasksel, xfce4-panel).
`fixtures_match_the_pinned_debian_packages` in `overlay.rs` fails when the
lock moves to another version of either package.