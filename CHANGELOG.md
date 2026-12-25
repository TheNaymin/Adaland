# Changelog

All notable changes to Adaland are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow [Semantic Versioning](https://semver.org/): minor versions add features, patch versions fix bugs and improve performance.

## [Unreleased]

## [1.7.0] - 2026-12-26

### Added

- An island on every monitor (`monitor = "all"`; Look, Monitor, All). Messages show on all of them, a panel opens only where the pointer is. A full-screen app hides only the island of its own monitor.

## [1.6.1] - 2026-12-26

### Fixed

- Shortcuts take many more keys: letters and signs of every keyboard layout, the number pad, arrows, Insert, Home and others. F1-F24, Pause and Scroll Lock also work alone.
- The settings page shows the keys while you hold them, and tells why a shortcut cannot be used. Before, it only kept waiting.

## [1.6.0] - 2026-12-26

### Added

- Finished downloads can go to the shelf by themselves (`shelf_downloads`, off by default). Adaland watches only the names in your Downloads folder and never opens a file. Browsers that write to a temporary name work: Chrome, Edge, Firefox, Opera.

## [1.5.0] - 2026-12-25

### Added

- Mixer: the button under the volume shows the volume of every program. The wheel changes it, a click on the icon mutes it. Its sound objects exist only while it is open.

## [1.4.0] - 2026-12-25

### Added

- USB drives (`usb_drives`, off by default): the island tells when a drive is ready. A click on the message opens it. The tray menu ejects it, and the island tells when you can remove it. Adaland never opens a drive by itself and never forces an eject.

## [1.3.0] - 2026-12-25

### Added

- Keep the screen on: a button on the tools tab and an entry in the tray menu. It ends with Adaland and is never saved.
- Pomodoro for the timer: 25 minutes of work, 5 minutes of break, a long break after four times. A break starts by itself, work waits for you. Both lengths are in the settings.

## [1.2.0] - 2026-12-25

### Added

- `adaland.exe --notify "text"` shows one line from your scripts on the island. Off by default (`external_messages`). The text is only shown: it is not stored, and nothing in it is opened or run.

## [1.1.0] - 2026-12-25

### Added

- Mute the microphone in every program with a shortcut (`mic_hotkey`, empty by default). The island shows the new state, and the tools tab gets a button. While the shortcut is empty, Adaland does not touch the microphone.

## [1.0.1] - 2026-12-25

### Added

- Windows contrast themes: the island and the settings page use the colours of the theme.
- "New versions" on the About page opens the releases page in the browser. Adaland itself still never goes online.
- `crash.log` in the settings folder: time, version and source line of a crash. It never contains user data.

### Changed

- English is now the default README. The Turkish README moved to `README.tr.md`.
- The README tells what stays on the PC after an uninstall.

### Removed

- The setting `device_batteries`. It never did anything. Files that still have it work without a warning.

### Fixed

- The program file no longer contains folder names of the PC that built it.

## [1.0.0] - 2026-12-21

First public release.

### Added

- Island at any screen edge and on any monitor, in three styles: thin line, floating island or notch.
- Media: title, cover, play/pause, seek bar and player switch.
- Volume and brightness changes on the island.
- Battery, charge and headphone connect messages.
- Timer and stopwatch.
- Quick launch with 3 slots. Programs start through Explorer, so they stay open when Adaland ends.
- Clipboard history for text, links and pictures. Off by default.
- Drop shelf: drop files, text, links or pictures on the island and drag them out later.
- Encrypted store for clipboard and shelf records (AES-256-GCM, key protected with DPAPI).
- Settings page (`adaland.exe --settings`) that writes only the changed line of `config.toml`.
- Portable mode: a `portable` file next to `adaland.exe` keeps settings and records in `data`.
- Installer without administrator rights, and a portable zip.

[Unreleased]: https://github.com/TheNaymin/Adaland/compare/v1.7.0...HEAD
[1.7.0]: https://github.com/TheNaymin/Adaland/compare/v1.6.1...v1.7.0
[1.6.1]: https://github.com/TheNaymin/Adaland/compare/v1.6.0...v1.6.1
[1.6.0]: https://github.com/TheNaymin/Adaland/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/TheNaymin/Adaland/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/TheNaymin/Adaland/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/TheNaymin/Adaland/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/TheNaymin/Adaland/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/TheNaymin/Adaland/compare/v1.0.1...v1.1.0
[1.0.1]: https://github.com/TheNaymin/Adaland/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/TheNaymin/Adaland/releases/tag/v1.0.0
