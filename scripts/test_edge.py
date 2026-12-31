import base64
import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts import edge

REV = "b" * 40
TREE = "c" * 40
OLD = "a" * 40
VERSION = "0.9.0"


class EdgeTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.dist = self.root / "out"
        assets = []
        for name in edge.names(VERSION).values():
            path = self.root / name
            path.write_bytes(name.encode())
            assets.append(dict(name=name, bytes=path.stat().st_size, sha256=edge.digest(path)))
        source = dict(product="Klicky", source_revision=REV, source_tree=TREE, version=VERSION,
                      windows_signing="unsigned", macos_distribution="source", assets=assets)
        self.manifest = self.root / "RELEASE-MANIFEST.json"
        self.manifest.write_text(json.dumps(source))
        self.expected = edge.digest(self.manifest)
        self.index = dict(channel="edge", schema=1, history=[], watermark=None)
        self.env = dict(GITHUB_REPOSITORY=edge.REPO, GITHUB_EVENT_NAME="push",
                        GITHUB_REF="refs/heads/master", GITHUB_REF_PROTECTED="true",
                        GITHUB_SHA=REV, GITHUB_RUN_ID="42", GITHUB_RUN_ATTEMPT="1",
                        BEFORE=OLD, APPROVED="enabled")

    def stage(self):
        sha = edge.stage(self.root, self.dist, self.expected, REV, TREE, VERSION, "42", "1")
        self.env["VERIFIED_EDGE"] = sha
        return edge.verify(self.dist, sha, REV)

    def test_api_keeps_request_body_out_of_arguments(self):
        path = f"repos/{edge.REPO}/contents/current.json"
        with patch.object(subprocess, "check_output", return_value=b"{}") as request:
            edge.api("contents/current.json")
            request.assert_called_once_with(["gh", "api", path, "--method", "GET"])
            for method in ("PATCH", "PUT"):
                fields = {"message": "--repo other/project"}
                edge.api("contents/current.json", method, **fields)
                request.assert_called_with(
                    ["gh", "api", path, "--method", method, "--input", "-"],
                    input=json.dumps(fields).encode(),
                )
            request.reset_mock()
            with self.assertRaises(ValueError):
                edge.api("contents/current.json", "DELETE", sha=OLD)
            request.assert_not_called()

    def test_scope_and_push_identity(self):
        self.assertFalse(edge.relevant(["docs/CLI.md", "CHANGELOG.md"]))
        for path in ("sounds/LICENSE.md", "src/main.rs", "docs/klicky.1", "Cargo.lock",
                     "scripts/assemble-release.py"):
            self.assertTrue(edge.relevant([path]))
        for key, value in (("GITHUB_REPOSITORY", "fork/klicky"), ("GITHUB_EVENT_NAME", "pull_request"),
                           ("GITHUB_REF", "refs/tags/v1"), ("GITHUB_REF_PROTECTED", "false")):
            with self.subTest(key=key), self.assertRaises(ValueError):
                edge.require_trusted({**self.env, key: value}, REV)

    def test_checkout_must_match_event(self):
        for command in ("plan", "stage", "verify", "publish"):
            with self.subTest(command=command), patch("sys.argv", ["edge.py", command]), \
                    patch.dict(edge.os.environ, self.env, clear=True), \
                    patch.object(edge, "git", return_value=OLD) as git:
                with self.assertRaisesRegex(ValueError, "wrong checkout"):
                    edge.main()
                git.assert_called_once_with("rev-parse", "HEAD")

    def test_stage_uses_checkout_identity_and_only_public_run_fields(self):
        env = dict(self.env, VERIFIED_MANIFEST=self.expected, GH_TOKEN="private")
        with patch("sys.argv", ["edge.py", "stage"]), patch.dict(edge.os.environ, env, clear=True), \
                patch.object(edge, "git", side_effect=[REV, TREE]) as git, \
                patch.object(Path, "read_text", return_value=f'[package]\nversion = "{VERSION}"'), \
                patch.object(edge, "stage", return_value="digest") as stage, patch("builtins.print"):
            edge.main()
            self.assertEqual([c.args for c in git.call_args_list],
                             [("rev-parse", "HEAD"), ("rev-parse", "HEAD^{tree}")])
            stage.assert_called_once_with(Path("candidate"), Path("edge-dist"), self.expected,
                                          REV, TREE, VERSION, "42", "1")

    def test_public_manifest_allowlist(self):
        source = json.loads(self.manifest.read_bytes())
        source["internal"] = "private"
        source["assets"][0]["internal"] = "private"
        self.manifest.write_text(json.dumps(source))
        self.expected = edge.digest(self.manifest)
        info, _ = self.stage()
        self.assertEqual(set(info), {"channel", "schema", "revision", "tree", "version", "tag",
                                     "assets", "qualified_at", "run", "attempt", "qualification_sha256",
                                     "windows_signing"})
        self.assertEqual(info["qualification_sha256"], self.expected)
        self.assertEqual(info["tree"], TREE)
        self.assertEqual((info["run"], info["attempt"]), ("42", "1"))
        for asset in info["assets"].values():
            self.assertEqual(set(asset), {"name", "sha256", "bytes"})

    def test_reject_non_numeric_run_metadata(self):
        for run, attempt in (("private", "1"), ("42", "private")):
            with self.subTest(run=run, attempt=attempt), self.assertRaisesRegex(ValueError, "invalid run"):
                edge.stage(self.root, self.dist, self.expected, REV, TREE, VERSION, run, attempt)
            self.assertFalse(self.dist.exists())

    def test_reviewed_merge_required(self):
        pr = dict(merged_at="yesterday", merge_commit_sha=REV,
                  base=dict(ref="master", repo=dict(full_name=edge.REPO)))
        with patch.object(edge, "git", return_value=REV), \
                patch.object(subprocess, "check_output", return_value=b"src/engine.rs\0"), \
                patch.object(edge, "api", return_value=[pr]):
            self.assertTrue(edge.plan(self.env))
            pr["merge_commit_sha"] = OLD
            self.assertFalse(edge.plan(self.env))

    def test_reject_other_source_with_matching_digest(self):
        source = json.loads(self.manifest.read_bytes())
        for field in ("source_revision", "source_tree"):
            with self.subTest(field=field):
                self.manifest.write_text(json.dumps({**source, field: OLD}))
                self.expected = edge.digest(self.manifest)
                with self.assertRaisesRegex(ValueError, "candidate identity mismatch"):
                    self.stage()
                self.assertFalse(self.dist.exists())

    def test_reject_changed_qualification_and_assets(self):
        original = self.manifest.read_bytes()
        self.manifest.write_bytes(original + b" ")
        with self.assertRaisesRegex(ValueError, "manifest changed"):
            self.stage()
        self.manifest.write_bytes(original)
        (self.root / edge.names(VERSION)["linux-amd64-extract"]).write_bytes(b"partial")
        with self.assertRaisesRegex(ValueError, "changed candidate"):
            self.stage()

    def test_staged_tampering_and_unapproved_routes(self):
        self.stage()
        extra = self.dist / "setup.exe"
        extra.write_bytes(b"installer")
        with self.assertRaisesRegex(ValueError, "unexpected payload"):
            edge.verify(self.dist, self.env["VERIFIED_EDGE"], REV)
        extra.unlink()
        (self.dist / edge.names(VERSION)["macos-source"]).write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "invalid asset"):
            edge.verify(self.dist, self.env["VERIFIED_EDGE"], REV)

    def test_retention_replay_and_rollback(self):
        info, _ = self.stage()
        history = self.index
        ancestry = []
        for n in range(1, 6):
            rev = f"{n:040x}"
            history = edge.advance(history, dict(info, revision=rev), "f" * 64, ancestry)
            ancestry.append(rev)
        self.assertEqual([x["revision"] for x in history["history"]], ancestry[-3:][::-1])
        history["history"].pop(0)  # Operator rollback leaves the high-water mark intact.
        for rev in (ancestry[-1], ancestry[-2], OLD):
            with self.assertRaises(ValueError):
                edge.advance(history, dict(info, revision=rev), "f" * 64, ancestry[:-1])
        self.assertEqual(history["watermark"], ancestry[-1])

    def test_resume_after_disabling_downloads(self):
        info, _ = self.stage()
        disabled = dict(self.index, watermark=OLD)
        with self.assertRaises(ValueError):
            edge.advance(disabled, info, "f" * 64, [])
        resumed = edge.advance(disabled, info, "f" * 64, [REV, OLD])
        self.assertEqual(resumed["watermark"], REV)
        self.assertEqual(len(resumed["history"]), 1)

    def test_handoff_and_publish_require_the_same_run_attempt_and_tree(self):
        self.stage()
        with patch.object(edge, "git", return_value=TREE):
            info, _ = edge.verify_run(self.dist, self.env, REV)
            self.assertEqual(info["revision"], REV)
        for override, tree in (({"GITHUB_RUN_ID": "43"}, TREE),
                               ({"GITHUB_RUN_ATTEMPT": "2"}, TREE), ({}, OLD)):
            for action in ("verify", "publish"):
                with self.subTest(action=action, override=override, tree=tree), \
                        patch("sys.argv", ["edge.py", action]), \
                        patch.dict(edge.os.environ, {**self.env, **override}, clear=True), \
                        patch.object(edge, "Path", return_value=self.dist), \
                        patch.object(edge, "git", side_effect=[REV, tree]), \
                        patch.object(edge, "api") as api:
                    with self.assertRaisesRegex(ValueError, "different qualification run"):
                        edge.main()
                    api.assert_not_called()

    def publish(self, fault=None):
        info, hashes = self.stage()
        release = dict(tag_name=info["tag"], target_commitish=REV, draft=True, prerelease=True,
                       immutable=False, assets=[dict(name=k, state="uploaded", digest="sha256:" + v)
                                                for k, v in hashes.items()])
        if fault == "digest":
            release["assets"][0]["digest"] = "sha256:bad"
        if fault == "stable":
            release["prerelease"] = False
        self.writes = []

        def server(path, method="GET", **kwargs):
            if method == "PUT":
                self.assertEqual(path, "contents/current.json")
                self.assertEqual(kwargs["sha"], "original")
                self.assertEqual(kwargs["branch"], "edge-index")
                if fault == "race":
                    raise RuntimeError("index advanced")
                self.writes.append(json.loads(base64.b64decode(kwargs["content"])))
            elif method == "PATCH":
                self.assertEqual(kwargs, dict(draft=False, prerelease=True, make_latest="false"))
                if fault == "interrupt":
                    raise RuntimeError("cancelled")
                release.update(draft=False, immutable=fault != "mutable")
            elif path == "contents/current.json?ref=edge-index":
                return dict(sha="original", content=base64.b64encode(json.dumps(self.index).encode()))
            elif path.startswith("git/ref/tags/"):
                return {"object": {"sha": OLD if fault == "tag" else REV}}
            else:
                self.assertEqual(path, "releases/123")
                return release

        with patch.object(edge, "api", side_effect=server), \
                patch.object(edge, "git", side_effect=[REV, TREE, REV, ""]), \
                patch.object(subprocess, "run") as create, \
                patch.object(subprocess, "check_output", return_value=b'{"databaseId":123}'):
            edge.publish(self.dist, self.env)
            args = create.call_args.args[0]
            for flag in ("--draft", "--prerelease", "--latest=false"):
                self.assertIn(flag, args)
            self.assertNotIn("--clobber", args)

    def test_success(self):
        self.publish()
        self.assertEqual(len(self.writes), 1)
        current = self.writes[0]["history"][0]
        self.assertEqual(current["revision"], REV)
        self.assertEqual(current["sha256"], self.env["VERIFIED_EDGE"])
        self.assertEqual(len(current["downloads"]), 3)

    def test_failure_cannot_advance_index(self):
        for fault in ("interrupt", "digest", "stable", "mutable", "tag", "race"):
            with self.subTest(fault=fault):
                with self.assertRaises((ValueError, RuntimeError)):
                    self.publish(fault)
                self.assertFalse(self.writes)
                self.dist = self.root / fault

    def test_missing_approval(self):
        with patch.object(edge, "git", return_value=REV), patch.object(edge, "api") as api:
            with self.assertRaisesRegex(ValueError, "disabled"):
                edge.publish(self.dist, dict(self.env, APPROVED=""))
            api.assert_not_called()
