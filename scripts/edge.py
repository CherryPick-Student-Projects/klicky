#!/usr/bin/env python3
"""Build and promote an Edge prerelease. Never invoked by the stable updater."""
import argparse
import base64
import hashlib
import json
import os
import re
import shutil
import subprocess
import tomllib
from datetime import datetime, timezone
from pathlib import Path

REPO = "Muneer320/klicky"
INDEX = "edge-index"
RETAIN = 3
MANIFEST = "EDGE.json"
BASE = f"https://github.com/{REPO}/releases/download"
SHA = re.compile("[0-9a-f]{40}")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def api(endpoint, method="GET", **fields):
    path = f"repos/{REPO}/{endpoint}"
    if method == "GET":
        require(not fields, "unexpected GET body")
        return json.loads(subprocess.check_output(["gh", "api", path, "--method", "GET"]))
    require(method in ("PATCH", "PUT") and fields, "unexpected Edge API request")
    return json.loads(subprocess.check_output(
        ["gh", "api", path, "--method", method, "--input", "-"],
        input=json.dumps(fields).encode(),
    ))


def require_trusted(env, revision):
    """Check the protected push without supplying any public manifest fields."""
    require(env["GITHUB_REPOSITORY"] == REPO and env["GITHUB_EVENT_NAME"] == "push"
            and env["GITHUB_REF"] == "refs/heads/master"
            and env["GITHUB_REF_PROTECTED"] == "true", "not a protected upstream master push")
    require(SHA.fullmatch(revision) and revision == env["GITHUB_SHA"], "wrong checkout")


def relevant(paths):
    # Include notices and packaged guides even when they are Markdown.
    files = {"scripts/assemble-release.py", "Cargo.toml", "Cargo.lock", "build.rs", ".gitattributes", "LICENSE",
             "ACKNOWLEDGEMENTS.md", "docs/WINDOWS.md", "docs/klicky.1", "README.md"}
    roots = ("src/", "sounds/", ".cargo/", "assets/branding/", "packaging/macos/",
             "packaging/windows/", "packaging/debian/", "packaging/systemd/",
             "packaging/udev/", "packaging/completions/", "packaging/man/",
             "scripts/build-windows-", "scripts/windows-", "scripts/install-macos")
    return any(path in files or path.startswith(roots) for path in paths)


def plan(env):
    revision = git("rev-parse", "HEAD")
    require_trusted(env, revision)
    before = env["BEFORE"]
    require(SHA.fullmatch(before), "invalid push base")
    changes = subprocess.check_output(
        ["git", "diff", "--no-renames", "--name-only", "-z", before, revision]
    )
    if not relevant(os.fsdecode(changes).split("\0")):
        return False
    pulls = api(f"commits/{revision}/pulls")
    return any(pr["merged_at"] and pr["base"]["ref"] == "master"
               and pr["base"]["repo"]["full_name"] == REPO
               and pr["merge_commit_sha"] == revision for pr in pulls)


def digest(path):
    require(path.is_file() and not path.is_symlink() and path.stat().st_size > 0,
            f"missing or invalid asset: {path.name}")
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def names(version):
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version), "invalid version")
    return {
        "windows-x64-portable": f"klicky-{version}-windows-x64.zip",
        "linux-amd64-extract": f"klicky_{version}-1_amd64.deb",
        "macos-source": f"klicky-{version}-source.tar.gz",
    }


def stage(source, output, expected, revision, tree, version, run, attempt):
    manifest = source / "RELEASE-MANIFEST.json"
    require(all(re.fullmatch(r"[0-9]+", value) for value in (run, attempt)), "invalid run identity")
    checksum = digest(manifest)
    require(checksum == expected, "qualification manifest changed")
    data = json.loads(manifest.read_bytes())
    require(data["product"] == "Klicky" and data["version"] == version
            and data["source_revision"] == revision and data["source_tree"] == tree
            and data["windows_signing"] == "unsigned" and data["macos_distribution"] == "source",
            "candidate identity mismatch")
    entries = {item["name"]: item for item in data["assets"]}
    require(len(entries) == len(data["assets"]), "duplicate asset")
    output.mkdir()
    assets = {}
    for platform, name in names(version).items():
        item = entries[name]
        path = source / name
        sha256, size = digest(path), path.stat().st_size
        require(sha256 == item["sha256"] and size == item["bytes"],
                f"changed candidate: {name}")
        shutil.copyfile(path, output / name)
        assets[platform] = {"name": name, "sha256": sha256, "bytes": size}
    info = {
        "channel": "edge", "schema": 1, "revision": revision, "tree": tree,
        "version": version, "tag": f"edge-{revision}", "assets": assets,
        "qualified_at": datetime.now(timezone.utc).isoformat(),
        "run": run, "attempt": attempt, "qualification_sha256": checksum,
        "windows_signing": "unsigned",
    }
    (output / MANIFEST).write_bytes((json.dumps(info, indent=2, sort_keys=True) + "\n").encode())
    return digest(output / MANIFEST)


def verify(directory, expected, revision):
    path = directory / MANIFEST
    require(digest(path) == expected, "Edge manifest changed")
    info = json.loads(path.read_bytes())
    require(info["channel"] == "edge" and info["schema"] == 1
            and info["revision"] == revision and info["tag"] == f"edge-{revision}",
            "wrong channel or revision")
    hashes = {MANIFEST: expected}
    routes = names(info["version"])
    require(info["assets"].keys() == routes.keys(), "unexpected platform")
    for platform, name in routes.items():
        item = info["assets"][platform]
        require(item["name"] == name and digest(directory / name) == item["sha256"]
                and (directory / name).stat().st_size == item["bytes"], f"invalid asset: {name}")
        hashes[name] = item["sha256"]
    require({p.name for p in directory.iterdir()} == hashes.keys(), "unexpected payload")
    return info, hashes


def advance(index, info, checksum, ancestry):
    require(index["schema"] == 1 and index["channel"] == "edge", "wrong index")
    history = index["history"]
    watermark = index["watermark"]
    require(isinstance(history, list) and len(history) <= RETAIN, "invalid history")
    revision = info["revision"]
    if watermark is None:
        require(not history, "missing watermark")
    else:
        require(SHA.fullmatch(watermark) and watermark != revision
                and watermark in ancestry, "old, duplicate or divergent candidate")
    tag = f"edge-{revision}"
    entry = {
        "revision": revision, "version": info["version"], "qualified_at": info["qualified_at"],
        "manifest": f"{BASE}/{tag}/{MANIFEST}", "sha256": checksum,
        "downloads": {key: f"{BASE}/{tag}/{name}" for key, name in names(info["version"]).items()},
    }
    return {"schema": 1, "channel": "edge", "watermark": revision,
            "history": [entry, *history[:RETAIN - 1]]}


def check_release(release, info, hashes, draft):
    require(release["draft"] is draft and release["prerelease"] is True
            and release["tag_name"] == info["tag"]
            and release["target_commitish"] == info["revision"], "unexpected release identity")
    assets = release["assets"]
    require(len(assets) == len(hashes)
            and {a["name"]: a["digest"] for a in assets if a["state"] == "uploaded"}
            == {name: f"sha256:{value}" for name, value in hashes.items()},
            "uploaded bytes differ from verified payloads")
    if not draft:
        require(release.get("immutable") is True, "release immutability required")


def verify_run(directory, env, revision):
    info, hashes = verify(directory, env["VERIFIED_EDGE"], revision)
    require(info["run"] == env["GITHUB_RUN_ID"] and info["attempt"] == env["GITHUB_RUN_ATTEMPT"]
            and info["tree"] == git("rev-parse", "HEAD^{tree}"), "different qualification run")
    return info, hashes


def publish(directory, env):
    revision = git("rev-parse", "HEAD")
    require_trusted(env, revision)
    require(env.get("APPROVED") == "enabled", "publication disabled")
    info, hashes = verify_run(directory, env, revision)
    # Read once. A competing publisher or rollback must invalidate this write.
    file = api(f"contents/current.json?ref={INDEX}")
    index = json.loads(base64.b64decode(file["content"]))
    next_index = advance(index, info, hashes[MANIFEST],
                         git("rev-list", "--first-parent", "HEAD").splitlines())
    tag = info["tag"]
    require(not git("tag", "--list", tag), "tag already exists")
    notes = (
        f"Experimental Edge build of {revision}. May regress. Windows ZIP is unsigned. "
        "Use a disposable profile. Verify EDGE.json against the Edge index before use. "
        "Only the index selects the current build.\n\n"
        f"Qualification: https://github.com/{REPO}/actions/runs/{info['run']}"
    )
    subprocess.run([
        "gh", "release", "create", tag, "--repo", REPO, "--target", revision,
        "--draft", "--prerelease", "--latest=false", "--title", f"Klicky {info['version']} Edge {revision}",
        "--notes", notes, *(str(directory / name) for name in hashes),
    ], check=True)
    draft = json.loads(subprocess.check_output([
        "gh", "release", "view", tag, "--repo", REPO, "--json", "databaseId",
    ]))
    endpoint = f"releases/{int(draft['databaseId'])}"
    check_release(api(endpoint), info, hashes, True)
    api(endpoint, "PATCH", draft=False, prerelease=True, make_latest="false")
    check_release(api(endpoint), info, hashes, False)
    require(api(f"git/ref/tags/{tag}")["object"]["sha"] == revision, "different tag target")
    # Final side effect. Never retry a conflict with a freshly fetched blob SHA.
    content = (json.dumps(next_index, indent=2, sort_keys=True) + "\n").encode()
    api("contents/current.json", "PUT", branch=INDEX, sha=file["sha"],
        message=f"Select {tag}", content=base64.b64encode(content).decode())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["plan", "stage", "verify", "publish"])
    args = parser.parse_args()
    env = os.environ
    if args.command == "plan":
        print("eligible=" + str(plan(env)).lower())
        return
    if args.command == "publish":
        publish(Path("edge-dist"), env)
        return

    revision = git("rev-parse", "HEAD")
    require_trusted(env, revision)
    if args.command == "verify":
        verify_run(Path("edge-dist"), env, revision)
        return

    version = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    checksum = stage(Path("candidate"), Path("edge-dist"), env["VERIFIED_MANIFEST"],
                     revision, git("rev-parse", "HEAD^{tree}"), version,
                     env["GITHUB_RUN_ID"], env["GITHUB_RUN_ATTEMPT"])
    print(f"digest={checksum}")


if __name__ == "__main__":
    main()
