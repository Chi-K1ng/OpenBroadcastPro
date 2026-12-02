# Open Broadcast Pro

Radio automation, live mixing and internet streaming for Windows 10 and 11.

- Five players (two decks plus three aux), automatic crossfading with level detection, silence trimming (gap killer), tempo and pitch control, 10-band EQ and a broadcast processor per player.
- Music library with categories, rotation modes (weighted, priority, random, least/most recently played, by artist) and repeat rules, a clockwheel and a scheduler.
- Listener requests over HTTP with daily and interval limits.
- Streaming to SHOUTcast v1/v2 and Icecast in MP3, AAC (Windows encoder) and Ogg Vorbis, plus MP3, AAC, Ogg and WAV archives.
- A small scripting language (procedures, functions, time masks, SQL-style queries over the library) for automation.
- Sound effects pads, voice FX with talk-over ducking, voice tracking, listener graph, web page output and FTP upload.
- Five themes: Neon Cyan (default), Steampunk, Synthwave, Matrix Terminal and Chrome Daylight (Config → Themes, or Layout → Theme).
- Windows 11 touches: per-monitor DPI, dark title bar, tray icon, and a per-user installer with Start menu and Apps entries.

## Install

Download `Open Broadcast Pro Setup.exe` from the Releases page and run it. It installs for your account only, so no administrator rights are needed. The setup isn't code-signed yet, so Windows SmartScreen may ask you to confirm (More info → Run anyway).

## Build from source

Requires Rust (stable, 1.85 or newer) on Windows.

```
cargo build --release          # the studio: target/release/OpenBroadcastPro.exe
cargo test                     # the test suite
cd installer
cargo build --release          # the setup, with the studio packed inside
```

Build the studio before the installer: the installer packs `target/release/OpenBroadcastPro.exe`.

Useful options: `--data <folder>` keeps settings and library elsewhere; `--theme <0-4>` starts in a theme; `--screenshot <file.png>` draws one frame to a picture and exits.

## Notes

`MECHANICS.md` and `mechanics.json` list the timing, level and rule values the studio uses (fades, crossfade, repeat rules, request limits...). The tests named `measured_*` and `mech_check` check the program against them.

## Licence

Open Broadcast Pro is released under the MIT licence (see `LICENSE`).
MP3 encoding uses LAME, under the GNU LGPL 2; this source release lets you rebuild the program with a different LAME. Ogg Vorbis encoding uses libvorbis (BSD-style licence). Other dependencies are listed in `Cargo.toml` with their own licences.
