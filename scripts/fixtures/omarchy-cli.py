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
    sys.exit(2)
