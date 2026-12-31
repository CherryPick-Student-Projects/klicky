# Benchmarks

Klicky reports input-to-dispatch latency when started with `--benchmark`:

```bash
klicky start --benchmark
```

On Linux/macOS, each mapped keypress prints the elapsed time between the platform input callback and the call that adds the cached audio source to the persistent mixer. Windows prints aggregate diagnostics at exit without key names. Neither mode measures physical key actuation, device scheduling, DAC or speaker onset.

On Unix, the per-event count, mean, minimum, and maximum are updated without rescanning the retained samples. Console output is unchanged. The engine still stores one `f64` sample per event and sorts a temporary copy at stop, so the exact percentile indices below are unchanged. Memory still grows with the number of benchmark samples.

To measure physical-to-audible latency, record the key impact and generated sound on the same timeline, with matched hardware and output routes. The [bounded qualification harness](../tools/windows-qualification/USAGE.md) supports this work; its internal dispatch counters are a separate measurement.

## Linux idle sampling

Use [linux_idle.py](../scripts/linux_idle.py) from a second terminal with the
PID of an already running foreground `klicky start` process in a controlled
test session. Check the PID and state before each run. The tool trusts your
PID choice. It reads procfs without opening input devices, recording audio,
sending engine commands or changing power settings.

```bash
python3 scripts/linux_idle.py "$pid" --seconds 10 --count 5 > idle.json
```

Use the same release binary, pack, volume, power profile, route and session.
Warm up first. Sample idle, manual Pause, controlled key bursts, settings
activity and unavailable audio separately. Record the workload and confirm
output state with `klicky audio status` outside the timed interval. Discard
runs interrupted by suspend, a state change or process exit.

Each JSON interval uses elapsed monotonic time. Process CPU includes all
threads and can exceed 100% of one core. It uses user and system ticks from
`/proc/PID/stat`. The main thread uses scheduler runtime and timeslices from
`task/PID/schedstat` and context switches from `task/PID/status`. These
counters need readable procfs and scheduler accounting. Short windows have
tick rounding and the reads are sequential. A scheduling slice can follow
preemption or any kind of wait. Neither slices nor voluntary switches count
hardware wakeups. The 500 µs loop sleep requests at most about 2,000 sleeps
per second before accounting for work and scheduling delays.

### Virtual Linux baseline for #424

One Debian 13.8 WSL2 session, kernel 6.6.87.2, revision `cd58d3f`, Rust 1.87
release, EG Oreo at 0.8, virtual evdev keyboard and a PulseAudio null sink
configured for 48 kHz stereo float32. Each row shows medians over three
consecutive five-second windows, with ranges for main-thread CPU.

| Condition | Process CPU | Main CPU (min to max) | Main slices/s |
| --- | ---: | ---: | ---: |
| Idle | 7.2% | 3.16% (3.13 to 3.23) | 1,667 |
| Manual Pause | 7.2% | 3.33% (3.27 to 3.50) | 1,657 |
| Synthetic Space presses at about 10 Hz | 7.8% | 3.26% (3.25 to 3.39) | 1,661 |
| Volume alternating 0.7 and 0.8 about twice/s | 7.4% | 3.28% (3.19 to 3.30) | 1,655 |
| Server stopped, output confirmed unavailable | 3.2% | 3.15% (3.12 to 3.25) | 1,667 |

Losing the output reduced process CPU while main-thread CPU stayed close to
idle. Attributing the whole process cost to the loop would overstate it.
The host power profile was uncontrolled. This guest run cannot establish
native wakeups, battery cost or audible latency. Keep the wait strategy
unchanged pending matched Linux and macOS hardware measurements. Compare
dispatch tails, control fairness, Pause, expiry and shutdown before adopting
any change.

## Recorded Linux run

Test environment:

| Property | Value |
|---|---|
| Operating system | Arch Linux |
| Kernel | 7.2.3-arch1-3 |
| Desktop | Hyprland on Wayland |
| Audio server | PipeWire 1.6.8 |
| Output route | PipeWire ALSA compatibility path |
| Keyboard devices | AT Translated Set 2 keyboard, ITE Device(8176) Keyboard |
| Sound pack | `eg-oreo` |
| Klicky volume | 0.8 |
| Sample count | 55 physical keypresses |

Results:

| Metric | Time |
|---|---:|
| Average | 0.241 ms |
| Minimum | 0.01 ms |
| p50 | 0.21 ms |
| p95 | 0.56 ms |
| p99 | 0.57 ms |
| Maximum | 0.57 ms |

With no samples, the Unix benchmark prints no summary. Otherwise, the summary sorts the samples and selects zero-based indices `n / 2`, `floor(0.95 * n)`, and `floor(0.99 * n)`. For sorted samples `[1, 2, 4, 4]`, p50, p95 and p99 are all `4`. This is an index-based selection, not an interpolated percentile or the standard nearest-rank definition.

## Audio buffering

The original Linux prototype negotiated:

```text
1102 frames / 44100 Hz = about 25 ms
```

Users could feel that delay even though dispatch stayed below 1 ms.

After moving to Rodio 0.22 and requesting a fixed low-latency buffer, the tested PipeWire node negotiated:

```text
256 frames / 44100 Hz = about 5.8 ms
```

The same hardware test confirmed that the audible lag was gone or clearly reduced. The 256-frame stream remained clean during normal typing. Klicky falls back to 512, 1024, and finally a device-selected configuration when a backend rejects 256 frames.

## Loudness investigation

The original `eg-oreo` key slices were much quieter than several Cherry MX packs:

| Slice | Mean level | Peak level |
|---|---:|---:|
| `KeyA` | -40.9 dB | -16.2 dB |
| `Space` | -35.4 dB | -14.5 dB |
| `Return` | -37.0 dB | -18.1 dB |

For comparison, `cherrymx-blue-pbt` KeyA measured -30.7 dB mean and -6.7 dB peak. Klicky now normalizes each quiet key slice once at startup, targeting an 85 percent peak with a maximum 6x gain. A real-hardware listening test confirmed improved volume without audible clipping.

## Reproducing the dispatch test

1. Install and start Klicky normally once.
2. Stop the service if it is active:

   ```bash
   systemctl --user stop klicky.service
   ```

3. Run the benchmark in a terminal:

   ```bash
   klicky start --benchmark
   ```

4. Type a representative sequence with letters, modifiers, Space, Enter, Backspace, and media keys.
5. Stop it from another terminal:

   ```bash
   klicky stop
   ```

6. Restart the user service if desired:

   ```bash
   systemctl --user start klicky.service
   ```

Benchmark mode prints mapped key names. Do not use it while entering passwords or other sensitive text.
