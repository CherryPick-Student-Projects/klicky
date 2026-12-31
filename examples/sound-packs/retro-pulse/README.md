# Retro Pulse (optional example sound pack)

`retro-pulse` is an original, synthesized retro electronic sound pack for Klicky.
It stays outside the bundled default packs and installers; install it manually if
you want to try it.

## Sound palette

Every slice is synthesized deterministically in mono at 44.1 kHz with a warm,
velvet-analog voicing:

- A cozy **low-mid FM bell/marimba body** (`196-330 Hz`) with rapid modulation
  decay and subtle physical pitch settle instead of harsh laser sweeps.
- A soft **resonant biquad-bandpass micro-click** and rich **tuned sub-thock**
  for tactile weight.
- Tiny early room reflections (6 ms and 11 ms) that vanish cleanly, finished
  with **slice-specific Butterworth low-pass filters** (`2.1-3.3 kHz`), gentle soft saturation,
  smooth raised-cosine fades, and **40 ms silence gaps** so Vorbis pre-echo does
  not bleed across keys.

| Key group | Character | Duration |
| --- | --- | --- |
| Letters and digits (`KeyA`-`KeyZ`, `Num0`-`Num9`) | 6 warm low-mid FM-tactile blips mapped across the rows | 56 ms |
| Punctuation and numpad | Warm matte ticks | 46 ms |
| `Space` | Deep, creamy analog bass thock (`A2`) | 96 ms |
| `Return` / `KpReturn` | Soft overlapping electric-bell shimmer (`C4 -> G4 -> B4`) | 140 ms |
| `Backspace` / `Delete` | Cushioned step-down double note (`D4 -> A3`) | 72 ms |
| `Tab` | Sleek upward micro-step (`C4 -> E4`) | 64 ms |
| `Escape` | Calm grounded low double-tap (`A3 -> E3`) | 88 ms |
| Modifiers (`ShiftLeft`/`ShiftRight`, `ControlLeft`/`ControlRight`, `Alt`/`AltGr`, `MetaLeft`/`MetaRight`, `CapsLock`) | Feather-light matte switch tap | 42 ms |
| Arrow keys, navigation and utility keys | Soft directional pips | 48-50 ms |
| Function row (`F1`-`F12`, `Function`) | Soft velvety ping rolled off (`2.2 kHz`) for the numeric function keys' `+0.2` boost | 56 ms |

### Engine-aware headroom notes

- Klicky normalizes every slice toward 85% peak (`-1.4 dBFS`, capped at `6x`
  gain) at load time. `generate.py` writes each slice at `-2.5 dBFS` (`0.75`
  full scale) before Vorbis encoding to avoid lossy encoder overshoot while
  keeping Klicky's runtime lift gentle (~`1.13x`).
- Klicky boosts numeric `F1`-`F12` keys by `+0.2` volume (`src/playback.rs`), so the `fn`
  slice uses gentler overtones and a lower low-pass cutoff to stay smooth.
- Short durations and quick decays keep overlapping fast keystrokes clear; you
  can also lower playback volume (for example `klicky volume 0.5`).

## Regenerate

Requires Python 3.10 or newer (standard library only) and FFmpeg with `libvorbis`:

```text
python examples/sound-packs/retro-pulse/generate.py
```

Pass `--dry-run` to print slice durations and simulated overlap headroom without
writing files, or `--ffmpeg PATH` if FFmpeg is not on your `PATH`.

## Validate, install and remove

See the [sound-pack guide](../../../docs/SOUND_PACKS.md) for platform paths,
installation, update, and removal commands. Copy this folder (or just
`config.json` and `sound.ogg`) as `retro-pulse` into your user `sounds` folder,
validate the directory with the guide's platform-specific command, then run
`klicky switch retro-pulse`. From the repository root, you can check the original
example before copying it:

```text
klicky validate-pack examples/sound-packs/retro-pulse
```

## Credits and license

All audio in `sound.ogg` is originally synthesized by `generate.py` (no
third-party recordings). The sound-pack files are dedicated to the public domain
under [CC0-1.0](LICENSE.md), separate from Klicky's MIT application license.
