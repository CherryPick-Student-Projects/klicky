import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts.linux_idle import Sample, interval, sample


class LinuxIdleTest(unittest.TestCase):
    def test_main_thread_counters_and_process_ticks(self):
        with tempfile.TemporaryDirectory() as root:
            proc = Path(root) / "123"
            task = proc / "task" / "123"
            task.mkdir(parents=True)
            fields = ["S"] + ["0"] * 19
            fields[11:13] = ["50", "37"]
            fields[19] = "409"
            (proc / "stat").write_text("123 (name ) with spaces) " + " ".join(fields))
            (task / "schedstat").write_text("5000000 12 76\n")
            (task / "status").write_text(
                "voluntary_ctxt_switches: 71\nnonvoluntary_ctxt_switches: 5\n"
            )
            with patch("time.monotonic_ns", return_value=900):
                self.assertEqual(sample(proc), Sample(900, 409, 87, 5000000, 76, 71, 5))

    def test_elapsed_time_and_tick_conversion(self):
        a = Sample(1, 42, 0, 0, 1, 2, 3)
        b = Sample(2_000_000_001, 42, 750, 10_000_000, 101, 92, 13)
        row = interval(a, b, 250)
        self.assertEqual(row["process_cpu_percent"], 150)
        self.assertEqual(row["main_cpu_percent"], 0.5)
        self.assertEqual(row["main_slices_per_second"], 50)
        self.assertEqual(row["main_voluntary_per_second"], 45)
        self.assertEqual(row["main_involuntary_per_second"], 5)

    def test_discard_invalid_intervals(self):
        a = Sample(1, 42, 2, 3, 4, 5, 6)
        b = a._replace(time_ns=2)
        for invalid in (a, b._replace(start_ticks=43), b._replace(slices=0)):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                interval(a, invalid, 100)
