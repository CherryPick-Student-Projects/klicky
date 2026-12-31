"""Exercise the read-only GNOME report without a desktop or live session bus."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.name == "posix", "requires a POSIX shell")
class SessionReport(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.bin = Path(directory.name)
        self.stub("gdbus", """
case "$*" in
    *ShellVersion) echo "(<'48.1'>,)" ;;
    *NameHasOwner*StatusNotifierWatcher) echo "(false,)" ;;
    *) exit 1 ;;
esac
""")
        self.stub("gnome-extensions", """
[ "$1" = info ] && [ "$2" = tray@example.org ] || exit 1
echo "  Name: AppIndicator"
echo "  Path: private-directory"
echo "  Version: 60"
echo "  State: DISABLED"
""")

    def stub(self, name, body):
        command = self.bin / name
        command.write_text("#!/bin/sh\n" + body, encoding="utf-8")
        command.chmod(0o700)

    def report(self, *args, desktop="ubuntu:GNOME", session="wayland"):
        return subprocess.run(
            ["sh", Path(__file__).with_name("check-gnome-session.sh"), *args],
            env={"PATH": f"{self.bin}:/usr/bin:/bin", "XDG_CURRENT_DESKTOP": desktop,
                 "XDG_SESSION_TYPE": session},
            capture_output=True, text=True,
        )

    def test_missing_host_and_disabled_extension_are_visible(self):
        for session in ("wayland", "x11"):
            result = self.report("tray@example.org", session=session)
            self.assertEqual(result.returncode, 0, result.stderr)
            for field in ("48.1", session, "Version: 60", "DISABLED", "(false,)", "Unverified"):
                self.assertIn(field, result.stdout)
            self.assertNotIn("private-directory", result.stdout)

    def test_wrong_session_or_unavailable_bus(self):
        self.assertEqual(self.report(desktop="KDE").returncode, 1)
        self.assertEqual(self.report(session="tty").returncode, 1)
        self.stub("gdbus", "exit 1")
        self.assertEqual(self.report("tray@example.org").returncode, 1)

    def test_missing_invalid_or_unknown_extension(self):
        self.assertEqual(self.report().returncode, 2)
        self.assertEqual(self.report("--help").returncode, 2)
        self.assertEqual(self.report("unknown@example.org").returncode, 1)
