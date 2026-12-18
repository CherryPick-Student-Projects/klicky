"""Focused tests for the optional sound-pack authoring tool."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from tools import build_sound_pack


class SliceTableTests(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory(prefix="klicky-slice-tests-")
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        self.table = self.root / "slices.csv"

    def read(self, rows):
        self.table.write_text("key,start_ms,duration_ms\n" + rows, encoding="utf-8-sig")
        return build_sound_pack.read_slices(self.table, 100)

    def test_explicit_ranges_include_the_exact_end_of_the_audio(self):
        self.assertEqual(self.read("KeyA,0,15\nSpace,15,85\n"), {"KeyA": [0, 15], "Space": [15, 85]})

    def test_keypad_uses_names_emitted_by_klicky(self):
        self.assertEqual(self.read("KpReturn,0,40\nKpDelete,40,60\n"),
                         {"KpReturn": [0, 40], "KpDelete": [40, 60]})
        for key in ("KpEnter", "KpDecimal", "KpNumLock"):
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "unknown key"):
                self.read(f"{key},0,40\n")

    def test_invalid_rows_are_rejected(self):
        for rows, reason in (
            ("", "at least one slice"),
            ("NotAKey,0,10\n", "unknown key"),
            ("Space,0,10\nSpace,10,10\n", "duplicate key"),
            ("KeyA,-1,10\n", "whole, nonnegative"),
            ("KeyA,0,0\n", "nonempty range"),
            ("KeyA,99,2\n", "within the audio"),
        ):
            with self.subTest(rows=rows), self.assertRaisesRegex(ValueError, reason):
                self.read(rows)

    def test_destination_is_reserved_and_failed_copy_is_cleaned_up(self):
        staging = self.root / "staging"
        staging.mkdir()
        (staging / "sound.ogg").write_bytes(b"audio bytes")
        (staging / "config.json").write_text("{}", encoding="utf-8")
        destination = self.root / "pack"

        destination.mkdir()
        with self.assertRaises(FileExistsError):
            build_sound_pack.publish_pack(staging, destination)
        self.assertEqual(list(destination.iterdir()), [])
        destination.rmdir()

        with patch.object(build_sound_pack.shutil, "copyfileobj", side_effect=OSError("copy failed")):
            with self.assertRaisesRegex(OSError, "copy failed"):
                build_sound_pack.publish_pack(staging, destination)
        self.assertFalse(destination.exists())
        self.assertEqual((staging / "sound.ogg").read_bytes(), b"audio bytes")
