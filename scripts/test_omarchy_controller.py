"""Exercise the real QML controller without starting an audio/input engine."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent


class ControllerTests(unittest.TestCase):
    @unittest.skipUnless(shutil.which("quickshell"), "requires the Omarchy Quickshell runtime")
    def test_polling_actions_and_failures_preserve_confirmed_state(self):
        with tempfile.TemporaryDirectory(prefix="klicky-qml-") as directory:
            root = Path(directory)
            (root / "controller").mkdir()
            for name in ("Controller.qml", "Audio.js", "VolumeDraft.qml"):
                shutil.copy2(ROOT / "packaging/omarchy-bar" / name, root / "controller" / name)
            shutil.copy2(ROOT / "scripts/fixtures/omarchy-controller.qml", root / "shell.qml")
            cli = root / "fixture-cli"
            cli.write_text(f"#!{sys.executable}\n" + (ROOT / "scripts/fixtures/omarchy-cli.py").read_text())
            cli.chmod(0o700)
            (root / "state.json").write_text(json.dumps(dict(schema_version=1, running=True, process_exists=True, paused=False, autostart=True, volume=0.1, sound_pack="eg-oreo", packs=["eg-oreo", "eg-crystal-purple"])))
            runtime = root / "runtime"
            runtime.mkdir(mode=0o700)
            env = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), QT_QPA_PLATFORMTHEME="", QT_STYLE_OVERRIDE="Fusion", QT_QPA_PLATFORM="offscreen", KLICKY_TEST_CLI=str(cli), KLICKY_TEST_FIXTURE_DIR=str(root))
            result = subprocess.run(["quickshell", "--no-color", "-p", str(root / "shell.qml")], env=env, text=True, capture_output=True, timeout=25)
            output = result.stdout + result.stderr
            self.assertIn("KLICKY-TEST-PASS", output, output)
            self.assertNotIn("KLICKY-TEST-FAIL", output, output)
            self.assertNotIn("TypeError", output, output)
            self.assertNotIn("ReferenceError", output, output)
            actions = [json.loads(line) for line in (root / "actions.jsonl").read_text().splitlines()]
            self.assertEqual(actions, [["volume", "0.2"], ["volume", "0.25"], ["switch", "--", "eg-crystal-purple"], ["volume", "0.3"]])


if __name__ == "__main__":
    unittest.main()
