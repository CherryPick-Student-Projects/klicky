# Optional Qt Home window

The standalone window displays confirmed Klicky playback and output state and offers Pause, Resume, Mute and volume. The output picker lists devices and changes routing through the existing CLI when the engine advertises those capabilities. When the engine reports an unavailable output and supports retry, Home offers Retry output while keeping manual Pause independent. It uses the existing CLI for each request. Open the window after starting Klicky through its usual desktop or service controls.

Build with a C++17 compiler, CMake 3.21 or later and Qt 6.4 or later with Qt Quick, Qt Quick Controls 2 and Qt Multimedia:

```sh
cmake -S packaging/qt-home -B build/qt-home -DCMAKE_BUILD_TYPE=Release
cmake --build build/qt-home --config Release
```

Run the resulting `klicky-home` executable with `klicky` on PATH, or pass `--cli` with the absolute path to the installed CLI. Windows developer builds can use the Qt environment to load the matching Qt libraries and QML modules.

Pack previews use short clips from the published prototype, converted to PCM WAV for Qt SoundEffect. On Windows, previews use the engine-confirmed WASAPI endpoint and confirmed volume. Preview requires a confirmed endpoint and is unavailable on platforms where an exact device match is unverified. The preview does not start the engine or request keyboard access.

Windows uses Qt Quick software rendering by default to limit idle memory. An explicit Qt Quick renderer setting overrides this default.

The window refreshes state while visible. Playback controls become available after the engine confirms its state. A failed or timed-out write triggers a fresh read before another change can be sent. Closing the window ends its queries while leaving the existing engine running.

For the engine commands and status formats, see the [CLI reference](../../docs/CLI.md). For setup, see the [Windows guide](../../docs/WINDOWS.md) or [Linux installation guide](../../docs/INSTALLATION.md#linux-from-source).
