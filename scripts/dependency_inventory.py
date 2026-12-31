#!/usr/bin/env python3
"""Report locked normal/build dependency graphs, keeping independent tools apart."""

import argparse
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LINUX = "x86_64-unknown-linux-gnu"
WINDOWS = "x86_64-pc-windows-msvc"
MAC = ("x86_64-apple-darwin", "aarch64-apple-darwin")
MATRIX = {
    "Cargo.toml": (LINUX, WINDOWS, *MAC),
    "packaging/linux-tray/Cargo.toml": (LINUX,),
    "tools/windows-qualification/Cargo.toml": (LINUX, WINDOWS),
}


def inventory(tree):
    """Count each name/version once, including direct edges printed as repeats."""
    packages = {}
    versions = {}
    for index, line in enumerate(tree.splitlines()):
        label, separator, features = line.removesuffix(" (*)").partition("|")
        match = re.fullmatch(r"(\d+)@([A-Za-z0-9_-]+) v(\S+)(?: \(.*\))?", label)
        if not match or not separator or (int(match[1]) == 0) != (index == 0):
            raise ValueError(f"Unexpected cargo tree row {index + 1}")
        depth, name, version = match.groups()
        if depth == "0":
            continue
        key = f"{name} {version}"
        entry = packages.setdefault(key, {"direct": False, "features": set()})
        entry["direct"] |= depth == "1"
        entry["features"].update(filter(None, features.split(",")))
        versions.setdefault(name, set()).add(version)
    if not tree:
        raise ValueError("Cargo returned an empty graph")
    for entry in packages.values():
        entry["features"] = sorted(entry["features"])
    direct = sum(entry["direct"] for entry in packages.values())
    return {
        "direct": direct,
        "transitive_only": len(packages) - direct,
        "total": len(packages),
        "duplicates": {k: sorted(v) for k, v in versions.items() if len(v) > 1},
        "packages": packages,
    }


def run(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True, encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", action="store_true", help="include package features")
    args = parser.parse_args()
    graphs = []
    for manifest, targets in MATRIX.items():
        for target in targets:
            tree = run(
                "cargo", "tree", "--locked", "--manifest-path", manifest,
                "--target", target, "--edges", "normal,build",
                "--prefix", "depth", "--format", "@{p}|{f}", "--color", "never",
            )
            graphs.append({"manifest": manifest, "target": target, **inventory(tree)})
    compiler = run("rustc", "-vV").splitlines()
    host = next(line.split()[1] for line in compiler if line.startswith("host:"))
    cargo = run("cargo", "--version").strip()
    if args.json:
        print(json.dumps({"cargo": cargo, "host": host, "graphs": graphs},
                         sort_keys=True, indent=2))
        return
    print(f"{cargo} on {host}")
    print("manifest\ttarget\tdirect\ttransitive-only\ttotal\tmultiple versions")
    for graph in graphs:
        duplicates = ", ".join(
            f"{name} {'/'.join(versions)}"
            for name, versions in sorted(graph["duplicates"].items())
        )
        print(graph["manifest"], graph["target"], graph["direct"],
              graph["transitive_only"], graph["total"], duplicates or "-", sep="\t")


if __name__ == "__main__":
    main()
