"""Private installer regression fixtures; never launch an engine or edit the real HOME."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent
SPEC = importlib.util.spec_from_file_location('tray_setup', ROOT / 'scripts/install-linux-tray.py')
tray = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tray)


@unittest.skipUnless(os.name == 'posix', 'requires Unix filesystem semantics')
class TrayInstallerTests(unittest.TestCase):
    def prepare(self, root):
        home = root / 'user=work % quoted'
        home.mkdir()
        env = dict(HOME=str(home), XDG_DATA_HOME=str(home / 'data'), XDG_CONFIG_HOME=str(home / 'config'))
        helper = root / 'helper'
        helper.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$HOME/launched"\n')
        helper.chmod(0o700)
        args = argparse.Namespace(cli=str(helper), binary=str(helper), autostart=True, no_autostart=False, flat_menu=None)
        return home, env, args

    def test_desktop_launch_handles_equal_percent_and_spaces_in_home(self):
        if not shutil.which('gio'):
            self.skipTest('requires Gio desktop launcher')
        with tempfile.TemporaryDirectory(prefix='klicky-launch-') as directory:
            root = Path(directory)
            home, env, args = self.prepare(root)
            with patch.dict(os.environ, env):
                paths, manifest = tray.locations()
                tray.install(args, paths, manifest, ({}, None))
                result = subprocess.run(['gio', 'launch', str(paths['desktop'])], capture_output=True, text=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                for _ in range(100):
                    if (home / 'launched').exists():
                        break
                    time.sleep(.01)
                self.assertEqual((home / 'launched').read_text().splitlines(), ['--cli', args.cli, '--icon', str(paths['icon'])])

    def test_disabling_autostart_checks_preflight_even_during_editor_rename(self):
        with tempfile.TemporaryDirectory(prefix='klicky-tray-race-') as directory:
            home, env, args = self.prepare(Path(directory))
            with patch.dict(os.environ, env):
                paths, manifest = tray.locations()
                tray.install(args, paths, manifest, ({}, None))
                ownership = tray.read_manifest(manifest, paths)
                args.autostart = False
                args.no_autostart = True
                replace = tray.FileTransaction.replace
                captured = []
                def race(transaction, path, expected, payload):
                    # A desktop editor temporarily removes its destination while
                    # another installation payload is being committed.
                    if not captured:
                        captured.append(paths['autostart'].read_bytes())
                        paths['autostart'].unlink()
                    if path == paths['autostart']:
                        path.write_bytes(b'external editor replacement')
                    return replace(transaction, path, expected, payload)
                with patch.object(tray.FileTransaction, 'replace', race):
                    with self.assertRaises(ValueError):
                        tray.install(args, paths, manifest, ownership)
                self.assertEqual(paths['autostart'].read_bytes(), b'external editor replacement')
                self.assertEqual(tray.read_manifest(manifest, paths), ownership)
                # The missing entry was not silently accepted as owned removal.
                self.assertIn('autostart', json.loads(manifest.read_text())['files'])

    def test_recovery_links_keep_writes_from_open_descriptors(self):
        with tempfile.TemporaryDirectory(prefix='klicky-tray-fd-') as directory:
            path = Path(directory) / 'owned'
            path.write_bytes(b'old')
            expected = tray.snapshot(path)
            with path.open('r+b') as writer:
                with tray.FileTransaction() as transaction:
                    transaction.replace(path, expected, (b'new', 0o600))
                writer.seek(0)
                writer.write(b'late editor data')
                writer.flush()
            self.assertEqual(path.read_bytes(), b'new')
            retained = [p for p in Path(directory).rglob('*') if p.is_file() and p != path]
            self.assertTrue(any(p.read_bytes() == b'late editor data' for p in retained))


if __name__ == '__main__':
    unittest.main()
