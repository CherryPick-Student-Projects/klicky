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
    def test_update_checks_are_explicit_and_independent_of_playback(self):
        with tempfile.TemporaryDirectory(prefix="klicky-update-qml-") as directory:
            root = Path(directory)
            controller = root / "controller"
            controller.mkdir()
            for name in ("Controller.qml", "Audio.mjs", "Update.mjs"):
                shutil.copy2(ROOT / "packaging/omarchy-bar" / name, controller / name)
            shutil.copy2(ROOT / "scripts/fixtures/omarchy-update.qml", root / "shell.qml")
            cli = root / "fixture-cli"
            cli.write_text(f"#!{sys.executable}\n" + (ROOT / "scripts/fixtures/omarchy-cli.py").read_text())
            cli.chmod(0o700)
            state = json.dumps(dict(schema_version=1, running=True, process_exists=True,
                                    paused=True, autostart=True, volume=0.1,
                                    sound_pack="eg-oreo", packs=["eg-oreo"]))
            (root / "state.json").write_text(state)
            modes = ["current", "offline", "oversize", "stalled", "available", "older",
                     "invalid", "oversize_stderr", "current"]
            (root / "update-modes.json").write_text(json.dumps(modes))
            runtime = root / "runtime"
            runtime.mkdir(mode=0o700)
            env = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), QT_QPA_PLATFORM="offscreen",
                       KLICKY_TEST_CLI=str(cli), KLICKY_TEST_FIXTURE_DIR=str(root))
            result = subprocess.run(
                ["quickshell", "--no-color", "-p", str(root / "shell.qml")],
                env=env, text=True, capture_output=True, timeout=45,
            )
            output = result.stdout + result.stderr
            self.assertIn("KLICKY-UPDATE-PASS", output, output)
            for failure in ("KLICKY-UPDATE-FAIL", "TypeError", "ReferenceError"):
                self.assertNotIn(failure, output, output)
            updates = [json.loads(line) for line in (root / "updates.jsonl").read_text().splitlines()]
            self.assertEqual(updates, [["update", "--check", "--json"]] * len(modes))
            self.assertFalse((root / "actions.jsonl").exists())
            self.assertEqual((root / "state.json").read_text(), state)

    @unittest.skipUnless(shutil.which("quickshell"), "requires the Omarchy Quickshell runtime")
    def test_open_audio_choices_keep_keyboard_selection_during_refresh(self):
        source = (ROOT / "packaging/omarchy-bar/ControlsPanel.qml").read_text()
        update = source.split("  function updateAudioOptions() {", 1)[1].split("\n  }", 1)[0]
        with tempfile.TemporaryDirectory(prefix="klicky-qml-output-") as directory:
            root = Path(directory)
            shutil.copy2(ROOT / "packaging/omarchy-bar/Audio.mjs", root / "Audio.mjs")
            fixture = r'''import QtQuick
import Quickshell
import "Audio.mjs" as Audio
Item {
  property var audioOptions: []
  property string defaultAudioLabel: "Follow default"
  property var engine: QtObject {
    property var audioState: ({requested: {mode: "system_default"}, can_select: true})
    property var audioList: ({devices: [{backend: "pulse_audio", id: "a", name: "A"}, {backend: "pulse_audio", id: "b", name: "B"}]})
  }
  QtObject { id: audioSelect; property bool popupOpen: false }
  function updateAudioOptions() { __UPDATE__
  }
  Component.onCompleted: Qt.callLater(function() {
    updateAudioOptions()
    audioSelect.popupOpen = true
    const before = audioOptions
    const highlightedRow = 2
    engine.audioList = {devices: [engine.audioList.devices[1]]}
    updateAudioOptions()
    if (audioOptions !== before || audioOptions[highlightedRow].value !== "device:b") {
      console.error("KLICKY-TEST-FAIL: keyboard choice shifted during refresh"); Qt.quit(); return
    }
    const command = Audio.command(audioOptions[highlightedRow].value, engine.audioState, engine.audioList)
    if (!command || command[command.length - 1] !== "b") {
      console.error("KLICKY-TEST-FAIL: changed device identity"); Qt.quit(); return
    }
    audioSelect.popupOpen = false
    updateAudioOptions()
    if (audioOptions.length !== 2 || audioOptions[1].value !== "device:b") {
      console.error("KLICKY-TEST-FAIL: did not apply latest devices after closing"); Qt.quit(); return
    }
    console.log("KLICKY-TEST-PASS"); Qt.quit()
  })
}
'''
            (root / "shell.qml").write_text(fixture.replace("__UPDATE__", update))
            runtime = root / "runtime"
            runtime.mkdir(mode=0o700)
            env = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), QT_QPA_PLATFORMTHEME="", QT_STYLE_OVERRIDE="Fusion", QT_QPA_PLATFORM="offscreen")
            result = subprocess.run(["quickshell", "--no-color", "-p", str(root / "shell.qml")], env=env, text=True, capture_output=True, timeout=10)
            output = result.stdout + result.stderr
            self.assertIn("KLICKY-TEST-PASS", output, output)
            self.assertNotIn("KLICKY-TEST-FAIL", output, output)

    @unittest.skipUnless(shutil.which("quickshell"), "requires the Omarchy Quickshell runtime")
    def test_polling_actions_and_failures_preserve_confirmed_state(self):
        with tempfile.TemporaryDirectory(prefix="klicky-qml-") as directory:
            root = Path(directory)
            (root / "controller").mkdir()
            for name in ("Controller.qml", "Audio.mjs", "Update.mjs", "VolumeDraft.qml"):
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
