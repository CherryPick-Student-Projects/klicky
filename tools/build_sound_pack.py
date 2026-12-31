#!/usr/bin/env python3
"""Build a Klicky sound pack from an existing OGG and explicit slice rows."""
import argparse
import csv
from fractions import Fraction
import json
from pathlib import Path
import shutil
from string import ascii_uppercase, digits
import subprocess
import sys
import tempfile

COLUMNS = ["key", "start_ms", "duration_ms"]
# Match the supported key names in docs/SOUND_PACKS.md.
KEYS = {
    *(f"Key{letter}" for letter in ascii_uppercase),
    *(f"Num{digit}" for digit in digits),
    *(f"Kp{digit}" for digit in digits),
    *(f"F{number}" for number in range(1, 13)),
    *"""Escape Function Backspace Return Tab Space Delete Insert Home End PageUp
        PageDown UpArrow DownArrow LeftArrow RightArrow ShiftLeft ShiftRight
        ControlLeft ControlRight Alt AltGr MetaLeft MetaRight CapsLock Comma Dot
        Slash SemiColon Quote LeftBracket RightBracket BackSlash BackQuote Minus
        Equal KpPlus KpMinus KpMultiply KpDivide KpReturn KpDelete
        NumLock PrintScreen ScrollLock Pause""".split(),
}


def read_slices(table, length_ms):
    defines = {}
    with table.open(encoding="utf-8-sig", newline="") as handle:
        reader = csv.reader(handle, strict=True)
        if next(reader, None) != COLUMNS:
            raise ValueError("expected CSV header key,start_ms,duration_ms")
        for row in reader:
            line = reader.line_num
            if len(row) != 3:
                raise ValueError(f"line {line}: expected three columns")
            key, start, duration = (field.strip() for field in row)
            if key not in KEYS:
                raise ValueError(f"line {line}: unknown key {key!r}")
            if key in defines:
                raise ValueError(f"line {line}: duplicate key {key!r}")
            if not all(value and all(char in digits for char in value) for value in (start, duration)):
                raise ValueError(f"line {line}: timestamps must be whole, nonnegative milliseconds")
            start, duration = int(start), int(duration)
            if duration == 0 or start + duration > length_ms:
                raise ValueError(f"line {line}: {key} needs a nonempty range within the audio")
            defines[key] = [start, duration]
    if not defines:
        raise ValueError("the table needs at least one slice")
    return defines


def run_check(arguments):
    result = subprocess.run(arguments, capture_output=True, text=True, encoding="utf-8", timeout=120, check=False)
    if result.returncode:
        raise ValueError(result.stderr.strip() or result.stdout.strip() or f"{arguments[0]} failed")
    return result.stdout


def audio_length_ms(audio, ffprobe):
    entries = run_check([
        ffprobe, "-v", "error", "-protocol_whitelist", "file", "-f", "ogg",
        "-show_entries", "stream=codec_name,duration_ts,time_base",
        "-of", "json", str(audio),
    ])
    streams = json.loads(entries)["streams"]
    if len(streams) != 1 or streams[0].get("codec_name") != "vorbis":
        raise ValueError("expected one Vorbis audio stream in the OGG file")
    try:
        stream = streams[0]
        length = int(stream["duration_ts"]) * Fraction(stream["time_base"]) * 1000
    except (KeyError, TypeError, ValueError, ZeroDivisionError) as error:
        raise ValueError("could not determine the OGG duration") from error
    if length <= 0:
        raise ValueError("the OGG file has no positive duration")
    return length


def publish_pack(staged, destination):
    # Reserve the name atomically. A concurrent creator gets a failure too.
    destination.mkdir()
    created = []
    try:
        for name in ("sound.ogg", "config.json"):
            with (staged / name).open("rb") as source, (destination / name).open("xb") as output:
                created.append(destination / name)
                shutil.copyfileobj(source, output)
    except BaseException:
        for path in reversed(created):
            path.unlink()
        if not any(destination.iterdir()):
            destination.rmdir()
        raise


def build_pack(audio, table, destination, klicky, ffprobe):
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(f"destination already exists: {destination}")
    if not audio.is_file() or audio.suffix.lower() != ".ogg" or not table.is_file():
        raise ValueError("provide an existing .ogg file and CSV table")
    with tempfile.TemporaryDirectory(prefix=".klicky-pack-", dir=destination.parent) as temporary:
        staged = Path(temporary)
        staged_audio = staged / "sound.ogg"
        shutil.copyfile(audio, staged_audio)
        defines = read_slices(table, audio_length_ms(staged_audio, ffprobe))
        config = {"name": destination.name, "key_define_type": "single", "defines": defines}
        (staged / "config.json").write_text(json.dumps(config, indent=2) + "\n", encoding="utf-8")
        run_check([klicky, "validate-pack", str(staged)])
        publish_pack(staged, destination)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("audio", type=Path, help="existing Vorbis .ogg file")
    parser.add_argument("table", type=Path, help="CSV with key,start_ms,duration_ms columns")
    parser.add_argument("destination", type=Path, help="new pack directory")
    parser.add_argument("--klicky", default="klicky", help="Klicky executable with validate-pack")
    parser.add_argument("--ffprobe", default="ffprobe", help="FFmpeg's ffprobe executable")
    args = parser.parse_args()
    try:
        build_pack(args.audio, args.table, args.destination.absolute(), args.klicky, args.ffprobe)
    except (OSError, ValueError, csv.Error, subprocess.TimeoutExpired) as error:
        parser.exit(1, f"Could not create sound pack: {error}\n")
    print(f"Created sound pack: {args.destination}")


if __name__ == "__main__":
    main()
