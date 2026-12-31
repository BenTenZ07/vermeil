# Vermeil

A local-first music player for Windows, built around lossless playback. It sends your files to the output device unchanged whenever the device allows it, and tells you why when it can't.

## Install and launch

Download `Vermeil_1.0.0_x64-setup.exe` from the repository's Releases page and run it. It installs for your user only, so it needs no administrator rights. Windows SmartScreen may warn you because the installer isn't code-signed.

Start Vermeil from the Start menu and choose the folder where you keep your music. Uninstall it from Windows Settings, Apps.

Vermeil needs Windows 10 or 11 (64-bit) and the WebView2 runtime, which Windows 11 includes. The installer downloads it if it's missing.

## Your files and data

- Vermeil reads your music and never changes, moves, renames or deletes it. It writes to a library folder only when you download or import something into it.
- The library index, artwork cache, playlists and settings live in `%APPDATA%\app.vermeil.player`.
- There are no accounts and no telemetry. The network is used only when you open Discover or start a download.

## Formats

| Format | Playback |
| --- | --- |
| FLAC, WAV, AIFF, ALAC | Lossless |
| MP3, AAC, Ogg Vorbis, Opus | Lossy, and labelled that way |

## Output configurations

| Setup | What reaches the driver |
| --- | --- |
| Exclusive mode, volume at 100%, rate and bit depth accepted by the device | The file's exact samples, shown as **Bit-perfect** |
| Exclusive mode, volume below 100% | Samples scaled in software, shown as **Altered** |
| Exclusive mode, rate not accepted by the device | Falls back to the Windows mixer, shown as **Altered** with the reason |
| Shared mode | Mixed, and resampled if the rates differ, by Windows. Shown as **Altered** |
| Lossy file, otherwise unchanged | The decoded signal, shown as **Direct** |

Settings lists the exact sample rates and bit depths your device accepts in exclusive mode. Vermeil never upsamples, normalises or equalises.

## Limitations

- "Bit-perfect" covers the path up to the audio driver. Vermeil can't see processing in a DAC, a USB dongle's own DSP, or a volume knob after that.
- Bluetooth compresses audio before sending it, so it's never shown as bit-perfect.
- Exclusive mode silences other apps on that device while music plays. Vermeil lets go of the device 10 seconds after you pause.
- Playback is gapless between songs of the same format. When the sample rate changes, the device has to reopen, which causes a short pause.
- AAC files can have a small gap, because their encoder padding isn't trimmed.
- Opus works in mono and stereo only. DSD, WMA, APE and WavPack aren't supported.
- Only the Windows output is written so far. The rest of the engine is portable: Linux or macOS needs an implementation of `Backend` in `crates/audio/src/output`.
- Bandcamp opens in your browser. Buy or download there, then use Import downloads on the Discover page.

## Keyboard

Space plays or pauses. Ctrl with Left or Right changes song, and Ctrl with Up or Down changes volume. Ctrl+K searches, Alt with Left or Right goes back and forward, and Esc closes the full-screen view.

## Building

You need Rust, Node 20 or later, and Visual Studio Build Tools with the C++ workload and CMake. If Build Tools are installed somewhere else, change the CMake path in `.cargo\config.toml`.

```powershell
npm --prefix ui install
```

```powershell
.\ui\node_modules\.bin\tauri dev
```

```powershell
.\ui\node_modules\.bin\tauri build
```

```powershell
cargo test --workspace
```

The installer is written to `target\release\bundle\nsis`.

| Folder | Contents |
| --- | --- |
| `crates/audio` | Decoding, queue, playback engine, WASAPI output |
| `crates/library` | Scanning, tags, artwork, database, search |
| `crates/discovery` | Internet Archive search, downloads, imports |
| `src-tauri` | Desktop shell connecting the engine and the interface |
| `ui` | Interface (Svelte, TypeScript) |

Set `VERMEIL_DATA` to a folder to run with separate data, which is useful for testing.

## Licence

Vermeil is released under the [MIT License](LICENSE). The libraries and font it uses keep their own licences.
