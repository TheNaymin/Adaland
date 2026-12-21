# Changelog

All notable changes to Adaland are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow [Semantic Versioning](https://semver.org/): minor versions add features, patch versions fix bugs and improve performance.

## [Unreleased]

### Changed

- English is now the default README. The Turkish README moved to `README.tr.md`.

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

[Unreleased]: https://github.com/TheNaymin/Adaland/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/TheNaymin/Adaland/releases/tag/v1.0.0
