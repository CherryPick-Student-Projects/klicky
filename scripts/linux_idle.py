#!/usr/bin/env python3
"""Sample an existing Linux Klicky engine without sending it control requests."""

import argparse
import json
import os
import time
from pathlib import Path
from typing import NamedTuple


class Sample(NamedTuple):
    time_ns: int
    start_ticks: int
    process_ticks: int
    thread_ns: int
    slices: int
    voluntary: int
    involuntary: int


def stat(path):
    # comm may contain whitespace and closing parentheses. Fields after it
    # start at 3 (state). Read utime, stime and starttime (14, 15 and 22).
    fields = path.read_bytes().rsplit(b") ", 1)[1].split()
    if fields[0] in (b"Z", b"X"):
        raise ValueError("engine exited")
    return int(fields[19]), int(fields[11]) + int(fields[12])


def sample(proc):
    start, _ = stat(proc / "stat")
    leader = proc / "task" / proc.name
    runtime, _, slices = map(int, (leader / "schedstat").read_text().split())
    status = {}
    for line in (leader / "status").read_bytes().splitlines():
        key, _, value = line.partition(b":")
        if key.endswith(b"ctxt_switches"):
            status[key] = int(value)
    end, ticks = stat(proc / "stat")
    if start != end:
        raise ValueError("PID changed during sampling")
    return Sample(time.monotonic_ns(), start, ticks, runtime, slices,
                  status[b"voluntary_ctxt_switches"], status[b"nonvoluntary_ctxt_switches"])


def interval(before, after, hz):
    if before.start_ticks != after.start_ticks:
        raise ValueError("PID was reused")
    elapsed = after.time_ns - before.time_ns
    if elapsed <= 0 or any(b < a for a, b in zip(before[2:], after[2:])):
        raise ValueError("clock or counter went backwards")
    seconds = elapsed / 1e9
    return {
        "seconds": seconds,
        "process_cpu_percent": 100 * (after.process_ticks - before.process_ticks) / hz / seconds,
        "main_cpu_percent": 100 * (after.thread_ns - before.thread_ns) / elapsed,
        "main_slices_per_second": (after.slices - before.slices) / seconds,
        "main_voluntary_per_second": (after.voluntary - before.voluntary) / seconds,
        "main_involuntary_per_second": (after.involuntary - before.involuntary) / seconds,
    }


def measure(proc, seconds, count):
    hz = os.sysconf("SC_CLK_TCK")
    before = sample(proc)
    rows = []
    for _ in range(count):
        time.sleep(seconds)
        after = sample(proc)
        rows.append(interval(before, after, hz))
        before = after
    return {"clock_ticks_per_second": hz, "intervals": rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pid", type=int, help="foreground klicky start PID")
    parser.add_argument("--seconds", type=int, default=10)
    parser.add_argument("--count", type=int, default=5)
    args = parser.parse_args()
    if args.pid <= 0 or not 1 <= args.seconds <= 600 or not 1 <= args.count <= 100:
        parser.error("require a positive PID, 1–600 seconds and 1–100 intervals")
    try:
        report = measure(Path("/proc") / str(args.pid), args.seconds, args.count)
    except (OSError, ValueError, IndexError, KeyError) as exc:
        parser.error(f"cannot read stable Linux scheduler counters: {exc}")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
