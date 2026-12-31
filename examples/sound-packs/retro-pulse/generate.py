#!/usr/bin/env python3
"""Reproducible synthesizer for the optional `retro-pulse` Klicky sound pack.

Crafts a cozy, deep, velvet-analog retro-electronic key palette inspired by
classic low-mid hardware synths and tuned mechanical switches using only the
Python standard library:
  - Warm FM bell/marimba body (196-330 Hz pocket) with rapid modulation decay
  - Resonant biquad-bandpass micro-click + rich tuned sub-thock for weight
  - Subtle early studio reflections (6 ms and 11 ms) with clean short tails
  - Slice-specific Butterworth low-pass mastering filters (2.1-3.3 kHz) for a silky finish

Encodes mono 44.1 kHz PCM into a single Vorbis OGG stream with FFmpeg and writes
`config.json` in Klicky's existing slice-map format.

Usage:
    python generate.py
    python generate.py --ffmpeg /path/to/ffmpeg --out-dir ./retro-pulse
"""

from __future__ import annotations

import argparse
import json
import math
import os
import random
import shutil
import struct
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

SAMPLE_RATE = 44_100
GAP_MS = 40
LEADING_MS = 20
TRAILING_MS = 40
# Leave 2.5 dB headroom before lossy Vorbis encoding to avoid encoder overshoot.
# Klicky's loader normalizes each slice toward 0.85 full scale (-1.4 dBFS), so
# this produces a gentle ~1.13x lift with no noise pumping.
TARGET_PEAK = 0.75
PACK_NAME = "Retro Pulse"
SEED = 101

# Platform-neutral key names documented in docs/SOUND_PACKS.md.
ALPHA_KEYS = [f"Key{chr(code)}" for code in range(ord("A"), ord("Z") + 1)]
DIGIT_KEYS = [f"Num{i}" for i in range(10)]
FUNCTION_KEYS = [f"F{i}" for i in range(1, 13)] + ["Function"]
MODIFIER_KEYS = [
    "ShiftLeft",
    "ShiftRight",
    "ControlLeft",
    "ControlRight",
    "Alt",
    "AltGr",
    "MetaLeft",
    "MetaRight",
    "CapsLock",
]
PUNCTUATION_KEYS = [
    "Comma",
    "Dot",
    "Slash",
    "SemiColon",
    "Quote",
    "LeftBracket",
    "RightBracket",
    "BackSlash",
    "BackQuote",
    "Minus",
    "Equal",
]
NUMPAD_KEYS = [f"Kp{i}" for i in range(10)] + [
    "KpPlus",
    "KpMinus",
    "KpMultiply",
    "KpDivide",
    "KpDelete",
    "NumLock",
]
NAV_EDIT_KEYS = ["Home", "End", "PageUp", "PageDown", "Insert"]
OTHER_KEYS = ["PrintScreen", "ScrollLock", "Pause"]

# Balanced row/column mapping across the warm low-mid pentatonic pocket so fast
# typing produces a cohesive, understated pulse instead of erratic jumps.
ALPHA_SLOT_BY_KEY = {
    "KeyQ": 0, "KeyW": 1, "KeyE": 2, "KeyR": 3, "KeyT": 4, "KeyY": 5, "KeyU": 3, "KeyI": 2, "KeyO": 1, "KeyP": 0,
    "KeyA": 1, "KeyS": 2, "KeyD": 3, "KeyF": 4, "KeyG": 5, "KeyH": 4, "KeyJ": 3, "KeyK": 2, "KeyL": 1,
    "KeyZ": 0, "KeyX": 1, "KeyC": 2, "KeyV": 3, "KeyB": 4, "KeyN": 3, "KeyM": 2,
}


class Biquad:
    """Direct Form II transposed biquad filter (Audio EQ Cookbook)."""

    def __init__(self, b0: float, b1: float, b2: float, a0: float, a1: float, a2: float) -> None:
        self.b0 = b0 / a0
        self.b1 = b1 / a0
        self.b2 = b2 / a0
        self.a1 = a1 / a0
        self.a2 = a2 / a0
        self.z1 = 0.0
        self.z2 = 0.0

    @classmethod
    def lowpass(cls, freq_hz: float, q: float = 0.7071) -> "Biquad":
        w0 = 2.0 * math.pi * freq_hz / SAMPLE_RATE
        cw = math.cos(w0)
        alpha = math.sin(w0) / (2.0 * q)
        b0 = (1.0 - cw) * 0.5
        b1 = 1.0 - cw
        b2 = (1.0 - cw) * 0.5
        a0 = 1.0 + alpha
        a1 = -2.0 * cw
        a2 = 1.0 - alpha
        return cls(b0, b1, b2, a0, a1, a2)

    @classmethod
    def bandpass(cls, freq_hz: float, q: float = 2.0) -> "Biquad":
        w0 = 2.0 * math.pi * freq_hz / SAMPLE_RATE
        cw = math.cos(w0)
        alpha = math.sin(w0) / (2.0 * q)
        return cls(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cw, 1.0 - alpha)

    def process(self, x: float) -> float:
        y = self.b0 * x + self.z1
        self.z1 = self.b1 * x - self.a1 * y + self.z2
        self.z2 = self.b2 * x - self.a2 * y
        return y


def cosine_fade(index: int, total: int, attack_samples: int, release_samples: int) -> float:
    """Raised-cosine fade-in/out for click-free starts and silky endings."""
    gain = 1.0
    if attack_samples > 0 and index < attack_samples:
        gain *= 0.5 - 0.5 * math.cos(math.pi * index / attack_samples)
    remaining = total - 1 - index
    if release_samples > 0 and remaining < release_samples:
        gain *= 0.5 - 0.5 * math.cos(math.pi * max(remaining, 0) / release_samples)
    return gain


def soft_saturate(value: float, drive: float = 1.35) -> float:
    """Subtle analog-style soft clipping for warmth and harmonic cohesion."""
    return math.tanh(value * drive) / math.tanh(drive)


def apply_early_room(samples: list[float], wet: float = 0.11) -> list[float]:
    """Tiny studio-space early reflections (6 ms and 11 ms) that vanish cleanly."""
    if wet <= 0.0 or not samples:
        return samples
    d1 = int(SAMPLE_RATE * 0.0062)
    d2 = int(SAMPLE_RATE * 0.0114)
    out = list(samples)
    for i in range(len(samples)):
        refl = 0.0
        if i >= d1:
            refl += 0.65 * samples[i - d1]
        if i >= d2:
            refl += 0.35 * samples[i - d2]
        out[i] += wet * refl
    return out


def master_slice(
    samples: list[float],
    *,
    lp_hz: float,
    attack_ms: float,
    release_ms: float,
    room_wet: float = 0.10,
    drive: float = 1.30,
) -> list[float]:
    """Polish a raw slice with early reflection, low-pass filtering, soft saturation, and fade."""
    roomed = apply_early_room(samples, wet=room_wet)
    lp = Biquad.lowpass(lp_hz, q=0.7071)
    total = len(roomed)
    attack = int(SAMPLE_RATE * attack_ms / 1000.0)
    release = int(SAMPLE_RATE * release_ms / 1000.0)
    polished = [
        soft_saturate(lp.process(s), drive=drive) * cosine_fade(i, total, attack, release)
        for i, s in enumerate(roomed)
    ]
    return normalize_peak(polished, TARGET_PEAK)


def normalize_peak(samples: list[float], target: float) -> list[float]:
    peak = max((abs(s) for s in samples), default=0.0)
    if peak == 0.0:
        return samples
    scale = target / peak
    return [s * scale for s in samples]


def synth_tactile_fm(
    rng: random.Random,
    *,
    duration_ms: int,
    freq: float,
    body_decay_ms: float,
    mod_ratio: float = 2.0,
    mod_index: float = 0.55,
    mod_decay_ms: float = 7.5,
    thock_freq: float = 138.0,
    thock_level: float = 0.34,
    thock_decay_ms: float = 11.0,
    click_freq: float = 2350.0,
    click_q: float = 2.2,
    click_level: float = 0.52,
    click_decay_ms: float = 3.2,
    settle_pct: float = 0.018,
    settle_ms: float = 7.0,
    lp_hz: float = 4200.0,
    attack_ms: float = 1.2,
    release_ms: float = 7.5,
    room_wet: float = 0.10,
) -> list[float]:
    """Hybrid analog-FM keystroke with tuned sub-thock and ceramic micro-click."""
    total = int(SAMPLE_RATE * duration_ms / 1000)
    click_bp = Biquad.bandpass(click_freq, q=click_q)
    carrier_phase = 0.0
    mod_phase = 0.0
    thock_phase = 0.0
    raw: list[float] = []

    for i in range(total):
        t_ms = (i / SAMPLE_RATE) * 1000.0
        # Subtle physical settle gives tactile weight without a laser chirp.
        pitch = freq * (1.0 + settle_pct * math.exp(-t_ms / settle_ms))
        carrier_phase += 2.0 * math.pi * pitch / SAMPLE_RATE
        mod_phase += 2.0 * math.pi * (pitch * mod_ratio) / SAMPLE_RATE
        thock_pitch = thock_freq * (1.0 + 0.18 * math.exp(-t_ms / 6.0))
        thock_phase += 2.0 * math.pi * thock_pitch / SAMPLE_RATE

        idx = mod_index * math.exp(-t_ms / mod_decay_ms)
        fm_body = math.sin(carrier_phase + idx * math.sin(mod_phase)) * math.exp(-t_ms / body_decay_ms)
        thock = thock_level * math.sin(thock_phase) * math.exp(-t_ms / thock_decay_ms)
        snap = click_level * click_bp.process(rng.uniform(-1.0, 1.0)) * math.exp(-t_ms / click_decay_ms)

        raw.append(fm_body * 0.78 + thock + snap)

    return master_slice(raw, lp_hz=lp_hz, attack_ms=attack_ms, release_ms=release_ms, room_wet=room_wet)


def synth_chord_step(
    rng: random.Random,
    *,
    duration_ms: int,
    notes: list[tuple[float, float, float, float]],
    thock_freq: float = 132.0,
    thock_level: float = 0.28,
    click_freq: float = 2600.0,
    click_level: float = 0.42,
    lp_hz: float = 4600.0,
    room_wet: float = 0.14,
) -> list[float]:
    """Soft overlapping electric-bell interval for action keys.

    Each note tuple is (start_ms, freq_hz, amp, decay_ms).
    """
    total = int(SAMPLE_RATE * duration_ms / 1000)
    click_bp = Biquad.bandpass(click_freq, q=2.0)
    phases = [[0.0, 0.0] for _ in notes]
    thock_phase = 0.0
    raw: list[float] = []

    for i in range(total):
        t_ms = (i / SAMPLE_RATE) * 1000.0
        sample = 0.0
        for idx, (start_ms, freq, amp, decay_ms) in enumerate(notes):
            if t_ms < start_ms:
                continue
            local_ms = t_ms - start_ms
            c_phase, m_phase = phases[idx]
            c_phase += 2.0 * math.pi * freq / SAMPLE_RATE
            m_phase += 2.0 * math.pi * (freq * 2.0) / SAMPLE_RATE
            phases[idx] = [c_phase, m_phase]
            mod = 0.48 * math.exp(-local_ms / 11.0)
            note_attack = 0.5 - 0.5 * math.cos(math.pi * min(local_ms / 2.2, 1.0))
            sample += amp * note_attack * math.sin(c_phase + mod * math.sin(m_phase)) * math.exp(-local_ms / decay_ms)

        thock_pitch = thock_freq * (1.0 + 0.15 * math.exp(-t_ms / 6.5))
        thock_phase += 2.0 * math.pi * thock_pitch / SAMPLE_RATE
        thock = thock_level * math.sin(thock_phase) * math.exp(-t_ms / 14.0)
        snap = click_level * click_bp.process(rng.uniform(-1.0, 1.0)) * math.exp(-t_ms / 3.4)
        raw.append(sample * 0.80 + thock + snap)

    return master_slice(raw, lp_hz=lp_hz, attack_ms=1.4, release_ms=11.0, room_wet=room_wet, drive=1.28)


def build_palette() -> tuple[dict[str, list[float]], dict[str, str]]:
    """Create the velvet-analog palette and map every supported key to a slot."""
    rng = random.Random(SEED)
    slots: dict[str, list[float]] = {}

    # Warm, cozy low-mid pocket (G3-E4, 196-330 Hz) with rich sub-thock and soft
    # ceramic micro-clicks so long coding sessions stay effortless on the ears.
    alpha_pitches = [220.00, 246.94, 261.63, 293.66, 329.63, 196.00]
    for idx, freq in enumerate(alpha_pitches):
        slots[f"alpha_{idx}"] = synth_tactile_fm(
            rng,
            duration_ms=56,
            freq=freq,
            body_decay_ms=21.0,
            mod_ratio=2.0,
            mod_index=0.34,
            mod_decay_ms=9.0,
            thock_freq=108.0 + idx * 4.0,
            thock_level=0.52,
            thock_decay_ms=15.0,
            click_freq=1650.0 + idx * 80.0,
            click_q=1.8,
            click_level=0.36,
            click_decay_ms=3.6,
            settle_pct=0.022,
            lp_hz=3100.0,
            attack_ms=1.8,
            release_ms=10.5,
            room_wet=0.14,
        )

    # Punctuation, numpad and utility keys stay warm and matte in the same pocket.
    slots["punct"] = synth_tactile_fm(
        rng,
        duration_ms=46,
        freq=329.63,
        body_decay_ms=15.0,
        mod_index=0.28,
        thock_freq=122.0,
        thock_level=0.40,
        click_freq=2100.0,
        click_level=0.38,
        lp_hz=3300.0,
        room_wet=0.12,
    )

    # Space: deep, creamy custom-spacebar analog thock (A2).
    slots["space"] = synth_tactile_fm(
        rng,
        duration_ms=96,
        freq=110.0,
        body_decay_ms=34.0,
        mod_index=0.30,
        thock_freq=78.0,
        thock_level=0.62,
        thock_decay_ms=26.0,
        click_freq=1200.0,
        click_q=1.5,
        click_level=0.34,
        click_decay_ms=5.0,
        settle_pct=0.05,
        lp_hz=2100.0,
        attack_ms=2.2,
        release_ms=13.0,
        room_wet=0.16,
    )

    # Return: nostalgic warm electric-bell C4 -> G4 -> B4 shimmer.
    slots["return"] = synth_chord_step(
        rng,
        duration_ms=140,
        notes=[
            (0.0, 261.63, 0.78, 40.0),
            (30.0, 392.00, 0.86, 48.0),
            (54.0, 493.88, 0.30, 44.0),
        ],
        thock_freq=96.0,
        thock_level=0.40,
        click_freq=1650.0,
        click_level=0.30,
        lp_hz=3200.0,
        room_wet=0.18,
    )

    # Backspace / Delete: cushioned warm step-down (D4 -> A3).
    slots["backspace"] = synth_chord_step(
        rng,
        duration_ms=72,
        notes=[
            (0.0, 293.66, 0.72, 22.0),
            (20.0, 220.00, 0.82, 25.0),
        ],
        thock_freq=100.0,
        thock_level=0.38,
        click_freq=1500.0,
        click_level=0.34,
        lp_hz=2600.0,
        room_wet=0.12,
    )

    # Tab: sleek minimal upward micro-step (C4 -> E4).
    slots["tab"] = synth_chord_step(
        rng,
        duration_ms=64,
        notes=[
            (0.0, 261.63, 0.65, 19.0),
            (18.0, 329.63, 0.78, 22.0),
        ],
        thock_freq=116.0,
        thock_level=0.28,
        click_freq=1800.0,
        click_level=0.30,
        lp_hz=3000.0,
        room_wet=0.12,
    )

    # Escape: calm grounded low double-tap (A3 -> E3).
    slots["escape"] = synth_chord_step(
        rng,
        duration_ms=88,
        notes=[
            (0.0, 220.00, 0.76, 24.0),
            (26.0, 164.81, 0.85, 29.0),
        ],
        thock_freq=88.0,
        thock_level=0.42,
        click_freq=1300.0,
        click_level=0.28,
        lp_hz=2300.0,
        room_wet=0.14,
    )

    # Modifiers: feather-light matte switch tap that stays discreet under chords.
    slots["modifier"] = synth_tactile_fm(
        rng,
        duration_ms=42,
        freq=146.83,
        body_decay_ms=13.0,
        mod_index=0.16,
        thock_freq=96.0,
        thock_level=0.54,
        click_freq=1400.0,
        click_level=0.32,
        lp_hz=2300.0,
        room_wet=0.08,
    )

    # Directional navigation pips.
    slots["nav_up"] = synth_tactile_fm(
        rng, duration_ms=50, freq=392.00, body_decay_ms=17.0, mod_index=0.22, click_freq=1950.0, click_level=0.28, lp_hz=3100.0
    )
    slots["nav_down"] = synth_tactile_fm(
        rng, duration_ms=50, freq=261.63, body_decay_ms=17.0, mod_index=0.22, click_freq=1650.0, click_level=0.28, lp_hz=2800.0
    )
    slots["nav_lr"] = synth_tactile_fm(
        rng, duration_ms=48, freq=329.63, body_decay_ms=16.0, mod_index=0.20, click_freq=1800.0, click_level=0.28, lp_hz=2950.0
    )

    # Klicky boosts numeric function keys (F1-F12) by +0.2 volume in src/playback.rs.
    # Keep overtones minimal and low-pass rolled so boosted F-keys stay velvety.
    slots["fn"] = synth_tactile_fm(
        rng,
        duration_ms=56,
        freq=329.63,
        body_decay_ms=18.0,
        mod_index=0.12,
        thock_level=0.22,
        click_freq=1500.0,
        click_level=0.16,
        lp_hz=2200.0,
        attack_ms=2.6,
        release_ms=10.5,
        room_wet=0.10,
    )

    key_map: dict[str, str] = {}
    for key in ALPHA_KEYS:
        key_map[key] = f"alpha_{ALPHA_SLOT_BY_KEY[key]}"
    for idx, key in enumerate(DIGIT_KEYS):
        key_map[key] = f"alpha_{(idx + 2) % len(alpha_pitches)}"
    for key in PUNCTUATION_KEYS + NUMPAD_KEYS:
        key_map[key] = "punct"
    for key in FUNCTION_KEYS:
        key_map[key] = "fn"
    for key in MODIFIER_KEYS:
        key_map[key] = "modifier"
    for key in NAV_EDIT_KEYS + OTHER_KEYS:
        key_map[key] = "nav_lr"

    key_map.update(
        {
            "Space": "space",
            "Return": "return",
            "KpReturn": "return",
            "Backspace": "backspace",
            "Delete": "backspace",
            "Tab": "tab",
            "Escape": "escape",
            "UpArrow": "nav_up",
            "DownArrow": "nav_down",
            "LeftArrow": "nav_lr",
            "RightArrow": "nav_lr",
        }
    )
    return slots, key_map


def assemble_track(
    slots: dict[str, list[float]],
    key_map: dict[str, str],
) -> tuple[list[float], dict[str, list[int]], dict[str, list[int]]]:
    """Concatenate unique slots with clean silence margins."""
    track: list[float] = [0.0] * int(SAMPLE_RATE * LEADING_MS / 1000)
    gap = [0.0] * int(SAMPLE_RATE * GAP_MS / 1000)
    slot_ranges: dict[str, list[int]] = {}

    for slot_name, samples in slots.items():
        start_ms = round((len(track) / SAMPLE_RATE) * 1000)
        duration_ms = round((len(samples) / SAMPLE_RATE) * 1000)
        slot_ranges[slot_name] = [start_ms, duration_ms]
        track.extend(samples)
        track.extend(gap)

    track.extend([0.0] * int(SAMPLE_RATE * TRAILING_MS / 1000))
    defines = {key: slot_ranges[slot] for key, slot in sorted(key_map.items())}
    return track, defines, slot_ranges


def write_wav(path: Path, samples: list[float]) -> None:
    pcm = struct.pack(
        f"<{len(samples)}h",
        *(max(-32767, min(32767, int(round(s * 32767.0)))) for s in samples),
    )
    with wave.open(str(path), "wb") as wav_file:
        wav_file.setnchannels(1)
        wav_file.setsampwidth(2)
        wav_file.setframerate(SAMPLE_RATE)
        wav_file.writeframes(pcm)


def simulate_overlap(slots: dict[str, list[float]], interval_ms: int, volume: float = 0.8) -> tuple[float, int]:
    """Simulate rapid typing normalized the same way Klicky normalizes slices (0.85 peak)."""
    norm_slots = {name: normalize_peak(data, 0.85) for name, data in slots.items()}
    sequence = ["alpha_0", "alpha_1", "alpha_2", "alpha_3", "alpha_4", "alpha_5", "space", "return"]
    step = int(SAMPLE_RATE * interval_ms / 1000)
    max_len = max(len(data) for data in norm_slots.values())
    mix = [0.0] * (step * len(sequence) + max_len)
    for idx, slot in enumerate(sequence):
        start = idx * step
        for offset, sample in enumerate(norm_slots[slot]):
            mix[start + offset] += sample * volume
    peak = max((abs(s) for s in mix), default=0.0)
    clips = sum(1 for s in mix if abs(s) > 1.0)
    return peak, clips


def db_fs(value: float) -> float:
    return -math.inf if value <= 0.0 else 20.0 * math.log10(value)


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate the retro-pulse Klicky sound pack.")
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=Path(__file__).resolve().parent,
        help="Destination folder for sound.ogg and config.json (default: script directory).",
    )
    parser.add_argument(
        "--ffmpeg",
        default="ffmpeg",
        help="Path to the ffmpeg executable (default: lookup on PATH).",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Synthesize and print diagnostics without writing output files.",
    )
    args = parser.parse_args()

    slots, key_map = build_palette()
    track, defines, slot_ranges = assemble_track(slots, key_map)
    total_ms = round((len(track) / SAMPLE_RATE) * 1000)
    durations = [rng[1] for rng in slot_ranges.values()]

    peak_100wpm, clips_100wpm = simulate_overlap(slots, interval_ms=120, volume=0.8)
    peak_160wpm, clips_160wpm = simulate_overlap(slots, interval_ms=75, volume=0.8)
    peak_burst, clips_burst = simulate_overlap(slots, interval_ms=40, volume=0.8)

    print(f"Pack: {PACK_NAME}")
    print(f"Sample rate: {SAMPLE_RATE} Hz, mono")
    print(f"Unique slices: {len(slots)}, mapped keys: {len(defines)}")
    print(f"Slice durations: {min(durations)}-{max(durations)} ms (gap: {GAP_MS} ms)")
    print(f"Total track length: {total_ms} ms")
    print(f"Pre-encode slice peak: {db_fs(TARGET_PEAK):.2f} dBFS ({TARGET_PEAK:.2f} full scale)")
    print(
        f"Overlap sim @ volume 0.8 (post-0.85 norm): "
        f"100 WPM peak={db_fs(peak_100wpm):.2f} dBFS (clips={clips_100wpm}), "
        f"160 WPM peak={db_fs(peak_160wpm):.2f} dBFS (clips={clips_160wpm}), "
        f"40ms burst peak={db_fs(peak_burst):.2f} dBFS (clips={clips_burst})"
    )

    if args.dry_run:
        return 0

    ffmpeg_path = shutil.which(args.ffmpeg) if not Path(args.ffmpeg).exists() else str(Path(args.ffmpeg).resolve())
    if not ffmpeg_path:
        print(f"Error: ffmpeg not found ({args.ffmpeg}). Install FFmpeg or pass --ffmpeg.", file=sys.stderr)
        return 1

    args.out_dir.mkdir(parents=True, exist_ok=True)
    ogg_path = args.out_dir / "sound.ogg"
    config_path = args.out_dir / "config.json"

    with tempfile.TemporaryDirectory(prefix=".klicky-retro-pulse-", dir=args.out_dir) as tmp:
        wav_path = Path(tmp) / "sound.wav"
        staged_ogg = Path(tmp) / "sound.ogg"
        staged_config = Path(tmp) / "config.json"
        write_wav(wav_path, track)
        subprocess.run(
            [
                ffmpeg_path,
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-i",
                str(wav_path),
                "-vn",
                "-c:a",
                "libvorbis",
                "-q:a",
                "5",
                "-ac",
                "1",
                "-ar",
                str(SAMPLE_RATE),
                str(staged_ogg),
            ],
            check=True,
        )

        config_payload = {
            "defines": defines,
            "key_define_type": "single",
            "name": PACK_NAME,
        }
        staged_config.write_text(json.dumps(config_payload, indent=2) + "\n", encoding="utf-8", newline="\n")
        # Prepare both files first, and restore the old audio if the second
        # replacement fails. A crash between replacements is not atomic.
        backup = Path(tmp) / "previous.ogg"
        had_audio = ogg_path.exists()
        if had_audio:
            shutil.copyfile(ogg_path, backup)
        os.replace(staged_ogg, ogg_path)
        try:
            os.replace(staged_config, config_path)
        except BaseException:
            if had_audio:
                os.replace(backup, ogg_path)
            else:
                ogg_path.unlink()
            raise
    print(f"Wrote {ogg_path} ({ogg_path.stat().st_size} bytes)")
    print(f"Wrote {config_path} ({config_path.stat().st_size} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
