# Windows qualification tools

This contributor tool exercises Space-key feedback on Windows 11 x64 for controlled input/audio comparisons. For normal installation and desktop controls, use the [Windows guide](../../docs/WINDOWS.md).

## Build

Use Rust 1.87 or newer and the normal Windows MSVC development prerequisites:

```powershell
$env:CARGO_TARGET_DIR = "$PWD/target/windows-qualification"
$env:KLICKY_QUALIFICATION_REVISION = git rev-parse HEAD
$env:KLICKY_QUALIFICATION_TREE_STATE = if (git status --porcelain=v1) { 'dirty' } else { 'clean' }
cargo build --locked --release --manifest-path tools/windows-qualification/Cargo.toml
```

On Linux and macOS, the portable `info` and `reference` commands build without audio development headers. Capture and playback require Windows.

The standalone crate reuses the shared sound loader and Player. `baseline` uses that Player's buffer policy; the native Windows app has its own renderer. `device-default` explicitly requests CPAL's default buffer policy for comparison; neither request is a measured endpoint buffer.

## Controlled Windows recording

Choose the built-in speakers and a quiet interval. The helper records microphone audio only when explicitly run. It requires PowerShell 7, Python 3.11 or newer, and FFmpeg. List capture devices without recording:

```powershell
ffmpeg -list_devices true -f dshow -i dummy
```

Run the helper with the microphone name returned above:

```powershell
pwsh -NoProfile -File tools/windows-qualification/capture.ps1 -Microphone 'YOUR MICROPHONE NAME'
```

After READY, press and release Space about once per second. Background application input is preserved. Hold Space briefly to check repeat suppression; Escape ends playback. Recording stops after the sound tail. The helper stores the WAV, prepared Space reference, internal dispatch data, metadata and empty annotation CSV beneath your local `KlickyResearch/qualification-sessions` directory. It never uploads them. Keep conversations and other private activity out of a controlled recording.

The helper rejects a silent/dither-only recording and preserves it for diagnosis. Check microphone mute and input settings before retrying. Detecting a signal does not establish that both onsets can be measured.

Options include `-Buffer device-default`, `-Seconds`, `-Volume`, `-Pack`, and `-OutputDirectory`. Output must be outside tracked source or beneath ignored `target/`; existing sessions are never overwritten. Do not compare different sound packs, volume settings or routes as though they were matched conditions.

To exercise startup/shutdown without recording a microphone:

```powershell
target/windows-qualification/release/klicky-qualify.exe capture --pack sounds/eg-oreo --seconds 2 --output YOUR_PRIVATE_DIRECTORY/smoke.json
```

This check is not physical-input or audible-latency evidence. The tool observes only the declared Space trigger and Escape control, emits no typed text/key-name event log, and bounds its runtime. Its output always says full qualification has not passed.

## Annotate and analyze

Open `annotate.html` locally in a browser, select the controlled `recording.wav`, and inspect its waveform/audio. The page reads PCM16 samples locally without resampling frame indices. No network calls are permitted by its content policy. Select key-impact/reference and generated-onset markers, add accepted pairs or explicitly excluded events, then save the CSV in the private session directory. Use the prepared `reference.wav` to help distinguish generated sound from the keyboard's physical impact. Review ambiguous pairs rather than guessing onsets.

Complete the metadata's comparison identity and independently counted event total. Preserve original acquisition conditions and hashes. Analyze:

```powershell
python -B tools/windows-qualification/analyze.py recording.wav annotations.csv metadata.json --output analysis.json
```

An uncalibrated acoustic impact does not establish electrical actuation time. It can produce descriptive acoustic differences, but the physical latency gate remains not evaluable. Loopback, synthetic timestamps, internal dispatch, small samples, unknown source state and incomplete sequences also cannot pass it. Calibration must identify hashed evidence, reference-after-actuation offset and uncertainty; a reviewer must assess that evidence, not merely trust a metadata number. The analyzer does not grant full qualification even when one latency gate passes.

The per-route latency limits are p95 30 ms and p99 40 ms with at least 1,000 accepted events and reviewed acquisition uncertainty. Repeat runs, listening, input correctness, resources, recovery and existing-platform comparisons remain separate requirements. Exclusions require explicit review.

## Existing-platform baseline

Use the existing Linux/macOS product, not the Windows harness, for baseline playback. Preserve the exact source revision and settings, same hardware/output route, microphone/acquisition method, pack, volume, and onset definition. Capture in normal mode; `start --benchmark` prints key names and adds timing overhead, so it is not the preferred audible-baseline mode.

For Linux systems with FFmpeg PulseAudio input and a selected microphone:

```sh
ffmpeg -f pulse -i default -t 35 -ac 1 -ar 48000 -c:a pcm_s16le -n /YOUR/PRIVATE/recording.wav
```

Start Klicky normally before the controlled sequence; record physical Space presses and use the same annotation procedure. Confirm `default` is the microphone you intend to record. Store results outside the checkout. Prepare equivalent metadata with `platform` set to `linux` or `macos`; do not claim a platform baseline that was not physically tested.

`--baseline baseline-analysis.json` compares matching route/recording/timing-map/volume/reference identities and includes both acquisitions' uncertainty when evaluating the 5 ms p95 regression limit. Matching labels alone do not establish matched hardware; inspect provenance. Microphone processing and acoustic actuation offsets remain limitations even on a dual-boot machine.

Hosted CI checks compilation and tool behavior. It has no physical keyboard/audio qualification role. Recordings, calibration files, local review artifacts and machine-specific results must not be committed or automatically published.

## Windows sign-in readiness comparison

The read-only [login collector](login-readiness.ps1) polls the standalone Klicky CLI for verified engine readiness. It neither launches the desktop nor changes Windows startup entries. Arrange real sign-out/sign-in sessions with the maintainer before collecting trials. Use the same passive collector launch mechanism and settings for both startup routes.

From PowerShell 7 in the current user's interactive Windows session, create a trial directory under your local app data before running the collector:

```powershell
$trialDirectory = Join-Path $env:LOCALAPPDATA 'KlickyResearch/login-trials'
New-Item -ItemType Directory -Path $trialDirectory -Force | Out-Null
pwsh -NoProfile -File tools/windows-qualification/login-readiness.ps1 `
  -Executable 'C:\Path\To\Klicky\klicky.exe' -Route shortcut -Condition idle `
  -Output (Join-Path $trialDirectory 'shortcut-idle-01.json')
```

- Alternate routes on the same machine, with at least five sign-ins per route and load condition. Use one startup route per trial and the same release binaries, output device, configuration and non-admin account. Record the load recipe and whether the machine was plugged in. A task trial requires a separately approved temporary, current-user, interactive, least-privilege task. Confirm its exact cleanup and preserve the original startup and approval state.
- If you have an independently recorded sign-in timestamp, supply it with `-SignInTime` and record its source and precision with the trial notes. Otherwise, report Explorer-relative timings explicitly. The collector samples Explorer throughout the observation window, even if Explorer starts later than the collector, and takes a final sample after the polling loop. Multiple Explorer processes, disappearance after observation, or a changed process identity mark the trial unstable. No Explorer-relative origin is recorded for an unstable or unobserved shell. This is sampled process evidence, not proof of taskbar readiness; a change between polls can still be missed. The collector startup time is also recorded so late observation can be identified.
- Compare the first witnessed desktop start, first responsive diagnostics, and first `ready` reply. A prior verified non-ready request start and the first ready response bound when the collector could establish readiness. Without that earlier observation, the result has an upper endpoint only. Report missing or timed-out trials and use timing ranges or medians with their sample counts. A zero duplicate observation does not prove no brief overlap happened between polls.
- Verify the tray icon and audible output separately. The collector also timestamps its first observation of the Windows Audio service running. That, a diagnostics reply, and the engine ready state cannot prove audible playback. Keep the raw trial files and machine details local. Share aggregate results and limitations before proposing any behavior change or default.

### Summarize local trials

Keep one matched set per directory with only collector JSON files. Separate battery and AC runs, machines, settings and load recipes manually. From the repository root with Python 3.11 or newer, run:

```powershell
python -B tools/windows-qualification/compare_login.py $trialDirectory --baseline sign_in_utc
```

Use `--baseline explorer_started_utc` for an explicitly Explorer-relative report. A desktop or collector that started before Explorer needs an independent sign-in baseline. The [reporter](compare_login.py) rejects missing or repeated baseline timestamps and mixed collector schemas, Windows versions, binary hashes, polling intervals or observation durations. Version 1 trial sets remain readable for descriptive summaries only: the initial Explorer snapshot cannot support a route difference. Do not mix them with version 2 trials. The report identifies the collector schema. If the collector starts before Explorer, use an independently recorded sign-in baseline rather than discarding the early collector time. Review trial notes for matching conditions and missing sessions. Files alone cannot establish these.

The four groups show counts, median and range in seconds for each observed event. Compare `ready` (first observed ready reply) alongside `collector` (collector start), `not_ready_by_end` and `upper_only`. The `bound_width` measures the interval from a prior verified non-ready request to the ready observation where available. Missing events never count as zero seconds. Investigate groups with fewer than five ready observations, process overlap or multiple verified instances before drawing conclusions. Multiple instances could be sequential. Version 2 reports also count `explorer_not_observed` and `explorer_unstable`. These trials can be retained in descriptive sign-in-relative summaries but block the route comparison; record the cause and repeat the affected trial without hiding the failed run. Explorer-relative summaries reject these trials because their baseline is unavailable. The report makes no recommendation about the default.

For equal groups of at least five trials per route with every trial ready, no observed overlap or multiple verified instances, schema version 2, and one consistent observed Explorer identity per trial, `shortcut_minus_task_seconds` compares the two sample medians. A positive observed difference means the task's ready reply was observed earlier. The lower bound subtracts the task's median observation time from the shortcut's median prior non-ready request time. The upper bound uses the reverse endpoints with the same subtraction order. A missing required prior observation leaves that bound null. These bounds describe polling uncertainty only. They do not account for clock errors, differences between sessions or changes in engine state. If the interval includes zero, polling alone could explain the observed difference.
