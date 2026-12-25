[Türkçe](README.tr.md)

<p align="center"><img src="assets/brand/github/adaland-banner.png" alt="Adaland"></p>

# Adaland

Adaland is a "dynamic island" app for Windows 11. A small island sits at the edge of the screen. It puts media, volume, the clipboard and quick launch in one place.

The main goal is low resource use. Measured values in the release build:

- Private memory when idle: about 5 MB.
- CPU when idle: 0 ms in 30 seconds.
- Nothing polls. System data arrives through events.

## Screenshots

<p align="center"><img src="assets/brand/github/adaland-features.png" alt="Features"></p>

<p align="center"><img src="assets/brand/github/adaland-demo.gif" alt="Demo" width="720"></p>

## Features

| Feature | Description |
| --- | --- |
| Island style | Thin line, floating or notch |
| Position | Any screen edge, any monitor or all of them |
| Media | Title, cover, play/pause, seek bar, switch player |
| Volume and brightness | The island shows changes |
| Battery and headphones | Charge, low battery and headphone connect messages |
| Timer | Timer, stopwatch and pomodoro |
| Keep awake | A button and a tray entry keep the screen on |
| Microphone | A shortcut mutes it in every program. Off until you set the shortcut |
| USB drives | A message when a drive is ready, eject in the tray menu. Off by default |
| Mixer | Volume and mute for every program, under the volume button |
| Downloads | Finished downloads go to the drop shelf. Off by default |
| Quick launch | 3 slots |
| Clipboard history | Text, links and pictures. Off by default |
| Drop shelf | Drop files, text, links or pictures on the island. Drag them out later |

## Use

- Hover over the island to open it.
- Use the mouse wheel to change tabs.
- Right-click the tray icon for the menu.
- Alt+H hides or shows the island. You can change this key in the settings.

## Settings

You can open the settings page in two ways:

- "Settings" in the tray menu.
- `adaland.exe --settings`

Settings live in a plain file: `%USERPROFILE%\.config\adaland\config.toml`. You can edit it by hand. A wrong value resets only its own key to the default.

## Messages from scripts

Turn on "Messages from your scripts" in the settings first. Then:

```
adaland.exe --notify "Build done"
```

- The island shows one line of up to 80 characters for 5 seconds. A hidden island shows it later.
- Adaland does not store the text. It never opens or runs anything in it.
- Every program in your Windows session can send a message. Other programs can also see a command line, so do not send secrets.
- Exit codes: 0 taken, 1 no text, 2 Adaland does not run, 3 turned off, 4 no answer.
- PowerShell does not wait for the exit code by itself: `(Start-Process adaland.exe '--notify "Build done"' -Wait -PassThru).ExitCode`

## Privacy

- Clipboard and shelf records are encrypted on disk with AES-256-GCM.
- The Windows account protects the key with DPAPI.
- Adaland respects the marks that password managers set.
- You can exclude chosen programs.
- With "When Adaland ends: Forget", nobody can read the records after the app ends.
- Adaland has no network access.
- After a crash, `crash.log` in the settings folder records only the time, the version and the source line. It holds no user data. Adaland sends it nowhere.

## Install

The Releases page has two options:

- **Installer:** `Adaland-Setup-<version>.exe`. It needs no administrator rights and installs for your account only.
- **Portable:** `Adaland-<version>-portable.zip`. Unpack the folder and start `adaland.exe`. Settings and records stay in `data` in the same folder.

To build from source:

```
cargo build --release
```

Output: `target\release\adaland.exe`.

Other commands:

```
cargo test
cargo run -p adaland -- --settings
```

### Uninstall

The uninstaller keeps your settings and encrypted records on purpose. They are in `%USERPROFILE%\.config\adaland` (settings, `store`, `crash.log`).

To delete everything:

1. Use "Delete all" in the settings.
2. Delete the folder.

Portable: turn off "Start with Windows", then delete the program folder.

## Technical notes

- Language: Rust 2024.
- Win32 access uses the `windows` crate.
- Drawing: Direct2D and DirectWrite on a WARP device. Window composition: DirectComposition.
- Adaland opens no hardware GPU device. The NVIDIA driver alone adds about 50 MB of private memory.
- `crates/adaland-core`: platform-free logic and tests.
- `crates/adaland`: the Windows app.
- Toolchain: `stable-x86_64-pc-windows-gnu`.

## Changes

See [CHANGELOG.md](CHANGELOG.md).

## Status

- Version: 1.7.0.
- Windows 11 only.

## License

Adaland is licensed under the [GNU GPL 3.0](LICENSE). You may use, change and share the code. Every version you share must keep its source code open under the same license.

The name "Adaland" and its logo are not part of the license. Share a changed version under a different name and a different logo.
