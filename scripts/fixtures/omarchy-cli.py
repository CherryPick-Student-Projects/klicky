import json
import os
from pathlib import Path
import sys
import time

root = Path(os.environ["KLICKY_TEST_FIXTURE_DIR"])
path = root / "state.json"
state = json.loads(path.read_text())
args = sys.argv[1:]
if args == ["status", "--json"]:
    print(json.dumps(state))
elif args in (["update", "--check"], ["update", "--check", "--json"]):
    log = root / "updates.jsonl"
    attempt = len(log.read_text().splitlines()) if log.exists() else 0
    with log.open("a") as calls:
        calls.write(json.dumps(args) + "\n")
    mode = json.loads((root / "update-modes.json").read_text())[attempt]
    if mode == "offline":
        sys.exit("Update check failed: offline")
    if mode == "older":
        sys.exit("error: unrecognized subcommand 'update'")
    if mode == "stalled":
        time.sleep(40)
        sys.exit(1)
    if mode in ("oversize", "oversize_stderr"):
        print("x" * 5000, file=sys.stderr if mode == "oversize_stderr" else sys.stdout)
        sys.exit(0)
    if mode == "invalid":
        print("no release summary")
        sys.exit(0)
    time.sleep(0.25)
    latest = "0.8.0" if mode == "current" else "0.9.0"
    summary = "Installed: 0.8.0\nLatest stable: " + latest + "\nInstallation: pacman\n"
    summary += "This build is at or ahead of the latest stable release." if mode == "current" else "A newer stable release is available."
    summary += "\n\nCheck pacman for availability."
    if "--json" in args:
        print(json.dumps(dict(schema_version=1, installed="0.8.0", latest=latest, newer=mode != "current", route="pacman", summary=summary)))
    else:
        print(summary)
elif args == ["audio", "status"]:
    print(json.dumps(dict(schema_version=1, requested=dict(mode="system_default"), active=dict(backend="pulse_audio", id="test-output", name="Test output"), availability="available", manual_paused=False, can_select=True, can_enumerate=True, can_retry=True)))
elif args == ["audio", "outputs"]:
    print(json.dumps(dict(schema_version=1, devices=[dict(backend="pulse_audio", id="test-output", name="Test output")], default_id="test-output", suggested_speakers_id=None)))
elif args and args[0] in ("volume", "switch"):
    time.sleep(0.15)
    with (root / "actions.jsonl").open("a") as log:
        log.write(json.dumps(args) + "\n")
    if args == ["volume", "0.3"]:
        sys.exit(1)
    if args[0] == "volume":
        state["volume"] = float(args[1])
    else:
        state["sound_pack"] = args[-1]
    path.write_text(json.dumps(state))
else:
    with (root / "actions.jsonl").open("a") as log:
        log.write(json.dumps(args) + "\n")
    sys.exit(2)
