# Edge operator guide

This is a qualification runbook for [#498](https://github.com/Muneer320/klicky/issues/498).
Publication is off by default. Do not advertise downloads in #499 until maintainers
have qualified the workflow and approved the assets. Stable remains the default.

## Track and payloads

The [Edge workflow](../.github/workflows/edge.yml) qualifies protected upstream
`master` pushes whose tip is the merge commit of a merged upstream PR. Require
review on the branch. Direct pushes, force pushes, forks, tag pushes and PR
artifacts cannot supply a candidate. The [input list](../scripts/edge.py)
includes packaged notices, README and the manual. A guide-only edit outside
those inputs does not request a build.

| Route | Payload | Gate before publication |
| --- | --- | --- |
| Windows x64 | Unsigned portable ZIP | Windows core, static CRT bundle checks, exact-file Defender scan, extracted CLI check |
| Debian-compatible Linux amd64 | Private extraction of the DEB | Package build and lint, signed repository fixture, extracted CLI check |
| macOS Intel and Apple silicon | Source archive pinned to the commit | Lifecycle tests from the checkout, locked build and pack validation from the archive on both architectures |

The native release version stays unchanged. The distribution identity is the
version plus `edge-<full commit SHA>`. Keep different builds in different
directories even if their asset names match. No installer, MSIX, Store, APT,
Arch, Scoop, Homebrew, CLI updater or npm enrollment. No Edge tag starts the
stable `v*` release path.

## Enable in two stages

1. Set the upstream repository variable `EDGE_BUILDS=enabled` to qualify only.
   Each eligible push gets its own run. The read-only release workflow reuses
   full CI, platform builds, scan and assembly. RustSec and CodeQL must finish
   successfully. Inspect the saved CodeQL SARIF for findings before approval.
   A successful analysis job alone does not certify that there are no findings.
   The Windows scan report and source identity must match this run. No platform
   can substitute an older artifact or a green but skipped package job.
2. Inspect the run's `edge-<SHA>-<attempt>` artifact, retained for 14 days.
   The release assembler passes a digest of its manifest to staging. Staging
   independently checks the three selected payloads and produces `EDGE.json`
   with sizes, SHA-256 checksums, qualification time in UTC, tree, run ID and
   attempt. The revision comes from Git HEAD and must match the push SHA.
   `qualification_sha256` is the verified digest of `RELEASE-MANIFEST.json`.
   Each asset exposes only its filename, byte count and SHA-256 digest.
   Each handoff job downloads and unpacks the Actions artifact, then verifies
   the payload bytes, checkout tree, run ID and attempt before extracting the
   platform ZIP, DEB or source archive. Use the direct handoff below to test
   the artifact before approving it.

Only maintainers may enable publishing. Require immutable GitHub releases,
reviewed workflow changes, protected master, and a dedicated `edge-publication`
environment restricted to master with required reviewers and no self-approval.
If these protections are unavailable or incompatible with stable publishing,
leave publication off. Do not change stable settings to enable Edge.

Create a separate `edge-index` branch with only `current.json` initially
containing this document:

```json
{"schema":1,"channel":"edge","watermark":null,"history":[]}
```

Restrict writes to the publisher and recovery maintainers. Allow the upstream
Actions token to create prereleases and update only the intended index through
repository rules. Keep the environment secret `EDGE_PUBLICATION_APPROVED`
set to `enabled` only in that environment. Set `EDGE_PUBLISH=enabled` only
after reviewing the dry run. Review the exact SHA, run, attempt and assets
again for each deployment. Rerun all jobs together for a fresh attempt.

The publisher requires the current run's manifest digest and checks the draft's
uploaded asset digests before publishing a prerelease with `make_latest=false`.
It verifies immutability, tag and digests again before updating the selector.
A previous high-water commit must be an earlier first-parent ancestor.
The final write requires the original index blob SHA. A concurrent change
fails closed. No retry overwrites a winning update.

## Direct handoff and recovery

Use a disposable OS user or VM with **no running engine or login service**.
An unpacked executable can still see the current user's settings. Keep your
normal installation and login owner unchanged. If an engine is active, including
a paused engine, leave it alone and use an isolated test session. Never run
Klicky as root. On Linux use the existing keyboard access rules.

1. Read `https://raw.githubusercontent.com/Muneer320/klicky/edge-index/current.json`
   once. Empty history means no candidate. Only `history[0]` is current.
   Confirm the requested revision and version explicitly. Follow its
   `manifest` and platform `downloads` links on the upstream GitHub release.
   Ignore release ordering, other prereleases and Actions artifacts.
2. Download into a fresh directory named for the revision. Compare the
   manifest SHA-256 with the index's `sha256`. Check its channel, revision,
   platform, asset name, length and hash before extracting. Use
   `Get-FileHash -Algorithm SHA256`, `sha256sum` or `shasum -a 256`.
   Discard incomplete or mismatched files. Never overwrite a working install.
3. Windows: unpack the ZIP, check `BUILD-INFO.json` against the full SHA,
   then run `.\klicky.exe validate-pack .\sounds\eg-oreo` in the bundle.
   For a paused trial use `.\klicky.exe start --paused`.
4. Linux: in the fresh folder run `dpkg-deb -x ./*.deb preview`, then
   `preview/usr/bin/klicky validate-pack preview/usr/share/klicky/sounds/eg-oreo`.
   Run `KLICKY_SYSTEM_SOUNDS_DIR="$PWD/preview/usr/share/klicky/sounds" preview/usr/bin/klicky start`
   only when ready for playback. Do not install the DEB into the system.
5. macOS: extract the source archive, enter its root and run
   `cargo build --release --locked --bin klicky`, then
   `target/release/klicky validate-pack sounds/eg-oreo`. For foreground use,
   run `KLICKY_SYSTEM_SOUNDS_DIR="$PWD/sounds" target/release/klicky start`.
   Unix startup can admit input immediately. Never assume Pause survives exit.

For each manual update, repeat the checks in a new directory. Compare the
revision with the current one before choosing to change builds. Back up test
settings and custom packs while stopped. Use copies only. If a file or schema
is incompatible, keep the original, use a fresh profile and migrate only
individually validated copies. Do not run a downgrade over Edge-written data.
Check `status` using the current binary. If paused, stay paused and defer
handoff until the user explicitly chooses to stop. Stop only the test engine,
confirm exit, then launch the chosen build explicitly. On cancellation,
failure or uncertain shutdown, leave the old directory intact and do not
launch another engine. To return to stable, stop the preview, discard its
isolated profile and return to the original installation and its untouched
profile. Never use the stable updater to change Edge builds.

## Operations

Monitor the Edge run summary, environment deployment and live index. An
interruption before the final index write leaves the prior selection intact.
After an ambiguous API response, reread the index before acting. A draft or
unindexed prerelease is not current. Do not replace a published tag's bytes.

Disable both variables, cancel queued deployments and drain active writers
before manual recovery. To roll back, reverify the retained release and its
manifest hash, remove the bad leading entry from history on the index branch
and preserve the high-water SHA. To suspend downloads, serve an empty
history and retain the watermark. Do not change the stable tag or latest
release. Resume only with a newer reviewed descendant.

Keep the current build and two previous verified entries. After checking the
live index, maintainers retire older unreferenced Edge prereleases and stale
drafts during each promotion review. Keep the tag reserved. No automated
release deletion or stable cleanup runs. If a previously published SHA needs
a rebuild, use a new reviewed commit.
