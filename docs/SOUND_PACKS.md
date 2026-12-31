# Sound packs

Klicky uses the same single-file slicing model as KeyEcho sound packs. One OGG file stores every recorded key sound, and one JSON file maps platform-neutral key names to time ranges.

Hear three included packs in the [45-second demo](https://klicky.muneer320.tech/#demo), or [listen to each pack](https://klicky.muneer320.tech/#sounds) before choosing one.

## Directory layout

```text
my-pack/
├── config.json
└── sound.ogg
```

Install a pack by copying its directory into your user sound directory, then select it. The steps below use a pack folder named `my-pack` in the current directory.

### Linux

Klicky uses `$XDG_CONFIG_HOME/klicky/sounds`, normally `~/.config/klicky/sounds`:

```bash
sounds="${XDG_CONFIG_HOME:-$HOME/.config}/klicky/sounds"
if [ -e "$sounds/my-pack" ] || [ -L "$sounds/my-pack" ]; then
    printf '%s\n' 'my-pack already exists; follow "Update a custom pack" below.'
else
    mkdir -p "$sounds" && cp -R my-pack "$sounds/" && klicky switch my-pack
fi
```

### macOS

```bash
sounds="$HOME/Library/Application Support/klicky/sounds"
if [ -e "$sounds/my-pack" ] || [ -L "$sounds/my-pack" ]; then
    printf '%s\n' 'my-pack already exists; follow "Update a custom pack" below.'
else
    mkdir -p "$sounds" && cp -R my-pack "$sounds/" && klicky switch my-pack
fi
```

### Windows (PowerShell)

Choose the setup block for your installation before running the shared copy commands.

**Standalone installer, portable or Scoop:** these use `%LOCALAPPDATA%\Klicky\sounds`. Set `$klicky` to the CLI for your install method:

```powershell
$klicky = Join-Path $env:LOCALAPPDATA 'Programs\Klicky\klicky.exe'  # standalone installer (works without PATH)
# $klicky = 'klicky'                                              # Scoop
# $klicky = '.\klicky.exe'                                        # portable copy, run from its folder
$sounds = Join-Path $env:LOCALAPPDATA 'Klicky\sounds'
```

**Microsoft Store:** for a new Store installation, use this setup block instead:

```powershell
$klicky = 'klicky'
$sounds = Join-Path $env:LOCALAPPDATA 'Packages\MuneerAlam.Klicky_zj8ab2whxa2g0\LocalCache\Local\Klicky\sounds'
```

Store Reset and uninstall delete this [package-private folder](WINDOWS.md#files-and-custom-sounds), so back up your custom packs first. Existing standalone data can remain in the shared folder when switching installation methods; see that guide before choosing the path.

On Windows v0.9.0 or later, you can check the folder before copying it:

```powershell
& $klicky validate-pack .\my-pack
```

The check loads the pack without starting playback or changing settings. Fix any reported error before installing it. See the [CLI reference](CLI.md#windows-only-controls) for details.

With `$klicky` and `$sounds` set by the matching block above, copy the pack and select it. This block keeps your chosen sounds path:

```powershell
$destination = Join-Path $sounds 'my-pack'
if (Test-Path -LiteralPath $destination -ErrorAction Stop) {
    Write-Warning 'my-pack already exists; follow "Update a custom pack" below.'
} else {
    New-Item -ItemType Directory -Force -Path $sounds -ErrorAction Stop | Out-Null
    Copy-Item -Recurse -LiteralPath '.\my-pack' -Destination $sounds -ErrorAction Stop
    & $klicky switch my-pack
}
```

### Remove a custom pack

Switch to another pack first, and delete your pack's folder only if the switch succeeds. `klicky list` shows the available names. Never delete bundled or package-managed packs.

Linux:

```bash
klicky switch eg-oreo && rm -r -- "${XDG_CONFIG_HOME:-$HOME/.config}/klicky/sounds/my-pack"
```

macOS:

```bash
klicky switch eg-oreo && rm -r -- "$HOME/Library/Application Support/klicky/sounds/my-pack"
```

Windows, with `$klicky` and `$sounds` set as above:

```powershell
& $klicky switch eg-oreo
if ($? -and $LASTEXITCODE -eq 0) {
    Remove-Item -Recurse -LiteralPath (Join-Path $sounds 'my-pack')
} else {
    Write-Warning 'Switch failed; my-pack was not removed.'
}
```

### Update a custom pack

Back up the old custom pack, remove it using the steps above, then copy the new version and switch back to it. The installation examples refuse an existing `my-pack` destination so that copying cannot merge into it, overwrite its files or leave stale files behind.

Linux distribution packages can install shared packs under `/usr/share/klicky/sounds`. User packs take precedence over system packs with the same directory name. This allows local customization without modifying package-managed files.

Use the platform-specific locations in [Directory layout](#directory-layout). Windows user packs override bundled names using Windows ordinal comparison; see [Windows storage](WINDOWS.md#files-and-custom-sounds) and [Validate a pack](#validate-a-pack). Use the tray or CLI for live changes instead of editing active configuration.

### Generate a pack from a slice table

The optional [authoring tool](../tools/build_sound_pack.py) copies an existing
Vorbis OGG and converts explicit slice rows into `config.json`. It needs Python
3, FFmpeg's `ffprobe`, and a Klicky executable that provides `validate-pack`
(for example, Windows v0.9.0). Write a UTF-8 CSV like this in `slices.csv`:

```csv
key,start_ms,duration_ms
KeyA,0,120
Space,120,160
Return,280,150
```

Use [supported key names](#supported-key-names) and whole milliseconds. Each
key may appear once, and the full range must fit within the recording. From the
repository root, run:

```text
python tools/build_sound_pack.py recording.ogg slices.csv my-pack
```

If the executables are outside PATH, pass `--klicky PATH` and
`--ffprobe PATH`. The tool leaves the source OGG intact, checks the generated
pack with Klicky, and refuses an existing destination. Install the resulting
folder with the steps under [Directory layout](#directory-layout). To remove an
installed copy, use [Remove a custom pack](#remove-a-custom-pack).

## Configuration format

```json
{
  "defines": {
    "KeyA": [0, 120],
    "KeyB": [120, 115],
    "Space": [235, 180],
    "Return": [415, 150]
  },
  "name": "My Pack",
  "key_define_type": "single"
}
```

Klicky currently reads `defines`. Additional fields remain compatible metadata.

Each value contains:

```text
[start time in milliseconds, duration in milliseconds]
```

### Range validation and platform limits

Both loaders clip a duration that extends beyond the available audio, but they do not accept every invalid definition in the same way. These rules apply to v0.8.0 and current source:

| Definition | Linux/macOS | Windows |
| --- | --- | --- |
| Start is inside the audio; duration extends past its end | Clip to the available audio | Clip to the available audio |
| Start is at or beyond the end of the audio | Skip that key definition | Reject the pack |
| Duration produces an empty slice while the start is inside the audio | Can retain an empty, silent slice | Reject the pack |

For a recording exactly 1,000 ms long, `"KeyA": [100, 120]` selects a valid slice, and `[900, 200]` is clipped at the recording's end. `[1100, 120]` is rejected on Windows and skipped on Linux/macOS. Do not rely on skipped or empty definitions: give every intended key a nonempty range inside the recording.

Windows also requires mono or stereo audio with a sample rate from 8 to 192 kHz, inclusive, plus:

- Between 1 and 512 entries in `defines`, with each key name between 1 and 64 bytes.
- At most 1 MiB of JSON and 32 MiB of compressed audio.
- At most 256 MiB of decoded 16-bit PCM, and a separate 256 MiB limit on the combined prepared key slices. Overlapping ranges count toward the prepared total each time they are copied.
- One complete Vorbis OGG stream with valid page structure, checksums and an end-of-stream marker; malformed, truncated or chained streams are rejected.

The default Linux/macOS playback loader does not enforce these Windows preparation limits or the same container-integrity checks. The optional offline [Unix validator](CLI.md#offline-pack-validation) applies its own resource budget. Keep custom recordings small and verify the pack on each platform you intend to support.

#### Experimental Unix playback policy (#415)

With a current repository build on Linux or macOS, check a private local
copy of your pack. Keep both files and their parent directories unchanged
during the check.

```bash
klicky validate-pack --bounded ./my-pack
```

This works without the Cargo feature. The check decodes the recording and
plans every mapping without copying samples into per-key buffers. The decoded
byte count measures the recording. The prepared byte count includes every
clipped range, even when two keys play the same audio. Both are 16-bit PCM
counts in bytes. Neither measures peak memory. A successful check does not
test the audio device or select the pack.

Build with `cargo build --locked --release --features pack-prototype` to try the
Windows pack limits above at Linux and macOS startup and during live switches.
Building leaves the installed service running its original binary. If the
managed service is running, stop it with `klicky service stop` first. From
the repository root, start the prototype in the foreground:

```bash
KLICKY_SYSTEM_SOUNDS_DIR="$PWD/sounds" ./target/release/klicky start
```

In a second terminal at the repository root, run `./target/release/klicky status`
and confirm playback is running before testing a live switch:

```bash
KLICKY_SYSTEM_SOUNDS_DIR="$PWD/sounds" ./target/release/klicky switch eg-oreo
```

Switch back to your original pack after testing. Stop the foreground engine
with `./target/release/klicky stop`, then run `klicky service start` if you
stopped the managed service.

This build requires regular files for both inputs. Use a private, stable local
directory and replace symlinks with copies. On Linux, the check uses `/proc/self/fd`.
Plain [offline validation](CLI.md#offline-pack-validation) keeps its own rules.
The `--bounded` flag checks the experimental playback column below.

| Input | Default Unix playback | Plain Unix offline check | Experimental playback and Windows validator |
| --- | --- | --- | --- |
| Complete bundled Vorbis pack | Accept | Accept | Accept |
| Missing or partial final page in the test recording | Accept | Accept | Reject |
| WAV fixture named `sound.ogg` | Accept | Accept | Reject |
| Valid JSON padded to 1 MiB plus one byte | Accept | Reject | Reject |
| Empty map, empty slice, 513 keys, empty or 65-byte key | Accept | Accept | Reject |
| Slice starts past the recording | Skip | Skip | Reject |
| Nonempty slice extends beyond the recording | Clip | Clip | Clip |

These results describe the tested fixtures. For example, the prototype
rejects a second complete Ogg stream after the first end marker, even when
both streams load independently. Use a single Vorbis export.

**How the proposed Unix limits work**

- File limits include the last byte. A read that exceeds the remaining
  allowance fails before the chunk is appended. Count key names in UTF-8
  bytes, so 32 copies of `é` fit the 64-byte limit and one more byte fails.
- Vorbis setup allows up to 1,048,576 codebook entries and 8,388,608 expanded
  lookup values in total. The loader checks multiplication and subtracts
  each codebook's cost from the remaining allowance before decoder setup.
- Decoded and prepared audio each have a separate allowance of 134,217,728
  interleaved 16-bit samples (256 MiB). These limits do not cap total process
  memory. The decoder checks packet frame capacity times channel count
  against the remaining space, even if the packet produces fewer samples.
- Start and duration round down separately to whole frames. A start at or
  beyond the final frame boundary fails. The end clips to the recording.
  Before copying any slices, the loader subtracts every nonempty range from
  the prepared allowance with checked subtraction. Two keys sharing a
  1,000-frame stereo clip cost 4,000 samples even if stored once.

**Diagnosing a rejection**

`decoded sound pack exceeds 256 MiB` means the next packet’s full capacity
exceeds the remaining decoded sample budget. This can happen even if the
actual samples would fit. Shorten the recording or reduce the sample rate. For `prepared PCM budget exceeded`,
shorten mapped ranges or remove redundant mappings. A checksum failure or a
missing end page calls for a fresh export from the intact source. The tests
check the failure reason for each fixture. The bounded Unix check and the
prototype check key ranges in ascending UTF-8 byte order, so a pack with
several invalid ranges reports the same first key. Paths depend on the input
directory.

If validation rejects a live switch during preparation, the
active pack and saved settings stay unchanged. A timeout during saving leaves
the outcome unknown. The save can still finish and activate the new pack.
Check `./target/release/klicky status` before retrying.

Startup has no previous pack to retain. If the saved pack fails, select a known
good pack such as `klicky switch eg-oreo` while stopped, then restart.
Switching while stopped saves a name without checking its audio.

For a pack that works across platforms, start with a copy and keep the original recording. If a WAV was renamed to `sound.ogg`, [convert it to Vorbis](#make-a-pack-from-your-own-recording). For a truncated stream, export again from the complete recording. Check that `defines` contains at least one key, remove silent or out-of-range slices, and split large maps into separate packs within the limits above. Recheck the timings after conversion.

Selecting a pack while the engine is stopped can save the folder choice without loading its audio. A successful offline `klicky switch` is therefore not a validation result; use the [foreground validation steps](#validate-a-pack) below.

## Make a pack from your own recording

This example turns one short click in a recording you made into a working pack that uses the same sound for `KeyA`, `Space` and `Return`. Use your own recording, or one whose license lets you share the result; see [Redistribution](#redistribution). Klicky needs no extra software, but the commands below use [FFmpeg](https://ffmpeg.org/) to convert and measure the audio. An audio editor such as Audacity gives the same numbers.

1. **Keep the original.** Work on a copy and leave `recording.wav` untouched. Create the pack folder:

   ```bash
   mkdir my-pack
   ```

2. **Convert to Vorbis OGG.** Klicky reads one Vorbis stream, mono or stereo, so use `-ac 1` for a single microphone. FFmpeg keeps the recording's sample rate unless you change it (Windows accepts 8 to 192 kHz; see the [platform limits](#range-validation-and-platform-limits)):

   ```bash
   ffmpeg -i recording.wav -vn -c:a libvorbis -q:a 5 -ac 1 my-pack/sound.ogg
   ```

3. **Find where the click starts and how long it lasts.** This command lists the quiet and loud stretches of the file:

   ```bash
   ffmpeg -i recording.wav -af silencedetect=noise=-40dB:d=0.05 -f null -
   ```

   For a 1 second recording with one click it prints lines like these:

   ```text
   silence_end: 0.349977 | silence_duration: 0.349977
   silence_start: 0.452245
   ```

   The first `silence_end` is where the sound starts, 0.350 s, so the start is `350` ms. The next `silence_start` is where it ends, 0.452 s, so the duration is 452 - 350 = 102 ms. Round up a few milliseconds so the tail is not cut off: `110`. If the recording starts with the click, there is no earlier `silence_end`, so the start is `0`. If the click runs to the end of the file, there is no later `silence_start`, so use the file's length as the end. In an editor, select the click and read the selection start and length in milliseconds instead.

   The second number is a **duration, not an end time**. `[350, 452]` would play 452 ms starting at 350 ms, ending at 802 ms, so it keeps about 350 ms of silence after the click.

4. **Write `my-pack/config.json`.** Replace `350` and `110` with the start and duration you measured in step 3. Every key points at the same slice. Each range is nonempty and inside the recording:

   ```json
   {
     "defines": {
       "KeyA": [350, 110],
       "Space": [350, 110],
       "Return": [350, 110]
     },
     "name": "My Pack"
   }
   ```

   Names must match the [supported key names](#supported-key-names) exactly. Add more keys the same way, using a separate recorded sound for each one you want to differ. Check the [range rules and platform limits](#range-validation-and-platform-limits) before using start times near the end of a recording.

5. **Install and check it.** Follow the install steps for your platform under [Directory layout](#directory-layout), then use [Validate a pack](#validate-a-pack).

Listening is a separate step from validation. A pack that loads can still sound clipped or too quiet, so type with it and adjust the start and duration in `config.json`. Editing the file in your working folder does not change the installed copy: after an adjustment, follow [Update a custom pack](#update-a-custom-pack) and switch to the pack again.

### Trim silence and stray clicks

Trim a working copy when a recording includes a false start, a long tail or a
second click after the sound you want. Try it with this
[original example WAV](media/trim-click-example.wav), available under the
[repository license](../LICENSE).

![Before trimming, a 550 ms waveform has stray clicks outside a shaded 115–245 ms selection. After trimming, the retained waveform spans 0–130 ms.](media/trim-click-waveforms.png)

Run the commands below from the repository root.

1. **Find the attack and tail.** Play the source, then use the quiet stretches
   as a starting point for choosing the bounds:

   ```bash
   ffmpeg -hide_banner -i docs/media/trim-click-example.wav -af "silencedetect=noise=-40dB:d=0.02" -f null -
   ```

   FFmpeg reports seconds. In the example, the attack begins near **120 ms**.
   Start the selection at **115 ms** to leave a little room before it. Listen
   past the main transient for the decay and end the selection at **245 ms**,
   before the next stray click. For a noisier recording, adjust the threshold
   and listen to the result. If a stray click overlaps the sound, choose another
   take.

2. **Export and listen.** Use those start and end timestamps in seconds. The
   command creates a separate WAV and refuses to overwrite an existing output.

   ```bash
   ffmpeg -n -i docs/media/trim-click-example.wav -af "atrim=start=0.115:end=0.245,asetpts=PTS-STARTPTS" click-trimmed.wav
   ffprobe -v error -show_entries format=duration -of csv=p=0 click-trimmed.wav
   ```

   The duration is `0.130000` seconds. Listen for the full attack and decay. If
   you hear a cut at either edge, move that boundary into the nearby quiet
   stretch and export again to a new file.

Use the trimmed file as the input to the [Vorbis conversion above](#make-a-pack-from-your-own-recording).
If this is the only sound in the resulting OGG, use `[0, 130]` for the example
slice. [Loudness normalization](#loudness-normalization) adjusts the gain of a
slice when the pack loads. Trimming chooses which samples go into that slice.

## Per-key resolution contract

The [internal resolver](https://github.com/Muneer320/klicky/issues/508) operates on a prepared pack.
It has no settings or playback integration. Each target below may appear once.
A target can be silent, keep its original clip, or share another clip from the
original pack. Silencing Space and assigning its clip to Return still lets
Return use the original Space buffer.

Only supported physical keys can be targets. A source can name any nonempty
clip in the same prepared pack, using its exact spelling. For example, Space
can use a clip named `soft-tap`, but `soft-tap` cannot be a target.
The resolver reports a missing clip separately from a clip with no samples.

Selected mode silences omitted keys and requires at least one entry, which
may itself be silent. Fallback leaves omitted keys unchanged and accepts an
empty list. Clear takes no list and restores the base mapping. The result
distinguishes explicit silence from an absent key and retains the original
request. Resolve that request against a replacement pack before switching.
If resolution fails, keep the previous pack, request and buffers together.

## Supported key names

### Letters and digits

```text
KeyA through KeyZ
Num0 through Num9
```

### Function row

```text
F1 through F12
Escape
Function
```

### Editing and navigation

```text
Backspace Return Tab Space Delete Insert
Home End PageUp PageDown
UpArrow DownArrow LeftArrow RightArrow
```

### Modifiers

```text
ShiftLeft ShiftRight
ControlLeft ControlRight
Alt AltGr
MetaLeft MetaRight
CapsLock
```

### Punctuation

```text
Comma Dot Slash SemiColon Quote
LeftBracket RightBracket BackSlash BackQuote
Minus Equal
```

### Numpad

```text
Kp0 through Kp9
KpPlus KpMinus KpMultiply KpDivide
KpReturn KpDelete
NumLock
```

### Other mapped keys

```text
PrintScreen ScrollLock Pause
```

Linux media keys map to physical function-row names where a common laptop layout exists. For example, volume up maps to `F3` in the current Linux backend.

## Loudness normalization

Recordings from different packs vary widely in level. Klicky processes each key slice once when a pack loads:

1. Find the absolute sample peak.
2. Leave already-loud slices unchanged.
3. Raise quiet slices toward 85 percent full scale.
4. Cap gain at 6x.
5. Apply the user's `volume` setting during playback.

The cap protects nearly silent recordings from turning background noise into a loud transient. It also preserves a clean hot path because normalization never runs during keypress playback.

## Authoring guidance

- Use one or two channels consistently across the complete OGG file.
- Keep all slices at the same sample rate.
- Leave a small boundary between recordings so adjacent ranges do not overlap.
- Keep durations short. Mechanical switch samples usually need 80 to 250 ms.
- Avoid clipping during recording.
- Include all common keys or document fallback gaps.
- Test fast typing, modifiers, Space, Enter, and Backspace separately.

## Validate a pack

Stop any managed instance first, then start Klicky in the foreground:

```bash
klicky start
```

In a second terminal, request the switch:

```bash
klicky switch my-pack
```

If the daemon is already managed by systemd:

```bash
klicky switch my-pack
journalctl --user -u klicky.service -f
```

A malformed JSON file or undecodable OGG stream produces a load error and leaves the current pack active. A successful CLI response confirms the pack was loaded, saved and activated. If a response fails or times out, inspect status and logs before retrying. On macOS, custom packs live under `~/Library/Application Support/klicky/sounds/`.

## Redistribution

Only redistribute recordings you created or have permission to share. A JSON timing map does not change the copyright status of the underlying audio.
