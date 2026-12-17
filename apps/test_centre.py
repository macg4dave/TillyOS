"""Run with python3 apps/test_centre.py. No system changes or network required."""
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent
centre = runpy.run_path(str(ROOT / "centre"))
groups = centre["catalogue"](ROOT / "catalogue.tsv")


class CentreTests(unittest.TestCase):
    def test_recommendations_and_no_duplicate_apps(self):
        defaults = {key for key, group in groups.items() if group[-1]}
        self.assertEqual(defaults, {"essentials", "localsend", "editor", "drawing", "media",
                                    "vscode", "tools", "files", "monitor"})
        recommended = {app for key in defaults for app in groups[key][2]}
        self.assertTrue({"drawing", "localsend", "vim", "jq", "wget"} <= recommended)
        self.assertNotIn("org.localsend.localsend_app", (ROOT / "flatpak/extra.list").read_text())
        apps = [app for group in groups.values() for app in group[2]]
        self.assertEqual(len(apps), len(set(apps)))
        self.assertEqual(centre["apply"](["office", "--help"], groups), 2)

    def test_localsend_release_tag_uses_debian_version(self):
        with patch("subprocess.check_output", return_value="1.19.1+66"), \
             patch("subprocess.run") as call:
            call.return_value.returncode = 0
            centre["download"]("localsend", {"localsend"})
            version = centre["DOWNLOADS"]["localsend"][1].split("/download/v")[1].split("/")[0]
            call.assert_called_once_with(["dpkg", "--compare-versions", "1.19.1+66", "ge", version])

    def test_every_row_has_a_group_and_applications(self):
        self.assertLessEqual(centre["COLUMN_NAMES"].keys(), groups.keys())
        for key, (_, title, *_) in groups.items():
            with self.subTest(group=key):
                purpose, software = centre["columns"](key, title)
                self.assertTrue(purpose.strip() and software.strip())
                self.assertNotIn(" — ", purpose + software)

    def test_desktop_integration(self):
        choose = centre["desktop_packages"]
        self.assertEqual(choose("phone", ["kdeconnect"], {"gnome-shell"}),
                         ["gnome-shell-extension-gsconnect"])
        self.assertEqual(choose("phone", ["kdeconnect"], {"plasma-desktop"}), ["kdeconnect"])
        self.assertIn("plasma-discover-backend-flatpak",
                      choose("flatpak", ["flatpak"], {"plasma-desktop"}))

    def test_associations_preserve_preferences(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "mimeapps.list"
            path.write_text("# Keep me\n[Default Applications]\ntext/plain=existing.desktop;\n")
            for _ in range(2):
                centre["defaults"]({"geany", "mailspring", "vlc"}, path)
            text = path.read_text()
            self.assertIn("# Keep me", text)
            self.assertIn("text/plain=existing.desktop;", text)
            self.assertEqual(text.count("x-scheme-handler/mailto=Mailspring.desktop;"), 1)
            self.assertIn("video/mp4=vlc.desktop;", text)
            self.assertNotIn("google-chrome", text)

    def test_chrome_failure_does_not_suppress_mail(self):
        actions = []

        def offline(*_):
            raise OSError("offline")

        def remember(*args):
            actions.append(args)

        install = centre["install"]
        with patch.dict(install.__globals__, repository=offline, download=remember,
                        installed=lambda: {"mailspring"}, run=remember, defaults=remember):
            self.assertFalse(install("essentials", groups))
        self.assertEqual(actions[0][0], "essentials")
        self.assertIn("tillyos-apps-essentials", actions[1])

    def test_retry_incomplete_group(self):
        calls = []
        states = iter([{"tillyos-apps-vscode"}, set(), {"code"}])
        install = centre["install"]
        with patch.dict(install.__globals__, installed=lambda: next(states),
                        repository=lambda *_: None, run=lambda *args: calls.append(args)):
            self.assertTrue(install("vscode", groups))
        self.assertEqual(calls[-1][-1], "code")


if __name__ == "__main__":
    unittest.main()
