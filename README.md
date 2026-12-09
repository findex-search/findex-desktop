<p align="center"><img src="https://raw.githubusercontent.com/findex-search/.github/main/profile/logo.png" alt="findex" width="96"></p>

<p align="center"><a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a> <img src="https://img.shields.io/badge/Rust-egui-b7410e?logo=rust&logoColor=white" alt="Rust + egui"> <img src="https://img.shields.io/badge/Windows%20%7C%20Linux%20%7C%20macOS-native-2563eb" alt="Native"> <img src="https://img.shields.io/badge/status-alpha-orange" alt="Status: alpha"> <img src="https://img.shields.io/badge/AI--assisted-yes-8b5cf6" alt="AI-assisted"></p>

# findex search (desktop)

A fast native search window for **[findex](https://github.com/findex-search)**, the self-hosted,
multi-device file search (works with the Everything app by voidtools). Pure Rust with
[egui](https://github.com/emilk/egui): GPU-drawn, starts instantly, and only lays out the rows on
screen, so hundreds of thousands of results scroll smoothly.

- Results as you type, from all your devices, in findex Query Syntax (`*.mp3 size:>5mb`,
  `dm:today`, `ext:pdf;docx`, …); quick Filters (Audio, Document, Image, …).
- Sortable Name, Size and Date columns; more results load while you scroll.
- Status bar like the Everything app's: matches, folders/files, total size.
- **Open** a result: the local file when it's on this computer, else a copy fetched from its
  device through your Server. Copy path or name, open the containing folder.
- Keyboard: type, ↑/↓, Enter opens, Ctrl+C copies the path, Esc clears.
- Logs in once with your findex user; keeps an API Token (never the password) in your config
  folder.

## Use

`findex-search [--server https://findex.example/]`. On Windows the
[tray app](https://github.com/findex-search/findex-windows) starts it from its menu.

## Build

`cargo build --release` (Linux, macOS), or cross-build Windows with
`--target x86_64-pc-windows-gnu`.

> [!NOTE]
> **AI disclosure.** findex is written largely by AI coding agents (Claude, Codex) under the
> direction and review of a human maintainer. Every change goes through strict lints, tests and
> independent AI audits before release, but read the code and keep backups before you trust it
> with your data.

## License

MIT. See [LICENSE](LICENSE).
