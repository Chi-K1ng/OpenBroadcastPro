# Setup program

Build the studio first, then the setup, which packs the finished studio inside it:

    cd app
    cargo build --release
    cd installer
    cargo build --release

The setup is `installer/target/release/OpenBroadcastPro-Setup.exe` (a copy is kept in `app/dist/`).
It installs for the current Windows user in `%LOCALAPPDATA%\Programs\Open Broadcast Pro`,
adds Start menu and desktop shortcuts and an entry in Settings > Apps, and puts `Uninstall.exe` beside the program.
`/S` installs (or, from Uninstall.exe, removes) without any windows. `--test-install <folder>` only unpacks the files.
