<p align="center"><img src="https://raw.githubusercontent.com/findex-search/.github/main/profile/logo.png" alt="findex" width="96"></p>

<p align="center"><a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a> <img src="https://img.shields.io/badge/Rust-Slint-b7410e?logo=rust&logoColor=white" alt="Rust + Slint"> <img src="https://img.shields.io/badge/Windows%20%7C%20Linux%20%7C%20macOS-native-2563eb" alt="Native"> <img src="https://img.shields.io/badge/status-alpha-orange" alt="Status: alpha"> <img src="https://img.shields.io/badge/AI--assisted-yes-8b5cf6" alt="AI-assisted"></p>

# findex search (desktop)

A fast native search window for **[findex](https://github.com/findex-search)**, the self-hosted,
multi-device file search (works with the Everything app by voidtools). Rust with
[Slint](https://slint.dev) in its Fluent style (the Windows 11 look, dark or light as the system
is): GPU-drawn, starts instantly, and only creates the rows on screen, so hundreds of thousands of
results scroll smoothly.

- Results as you type, from all your devices, in findex Query Syntax (`*.mp3 size:>5mb`,
  `dm:today`, `ext:pdf;docx`, …); quick Filters (Audio, Document, Image, …).
- Sortable Name, Size and Date columns; right-click a header to pick columns (Path, Device,
  Extension, Type, …), drag its edge to resize. More results load while you scroll, or "Load all".
- Sidebar: Filters (your own too), Locations (devices and their indexed folders) and Bookmarks,
  shared with the Web UI.
- Thumbnails view with live previews of images from any device; right-click a Location for its
  Properties (like a drive's Properties in Windows): devices and volumes, used/free space with a
  ring, disk and SMART details, and "In search" (OK / Cancel / Apply).
- Status bar like the Everything app's: matches, folders/files, total size.
- **Open** a result: the local file when it's on this computer, else a copy fetched from its
  device through your Server. Copy path, name or volume GUID path, open the containing folder,
  download to Downloads. **Path formats** add "Copy as …" entries: map a device's paths onto
  this computer (e.g. the NAS's `/` mounted at `N:\`), with a simple mode or your own regex;
  Open then uses the mapped local file when it exists.
- Keyboard: type, ↓ into the results, ↑/↓/PgUp/PgDn, Enter opens, Ctrl+C copies the path,
  Ctrl+O opens the folder, `/` or Ctrl+L back to the search box, F5, Esc clears.
- Logs in once with your findex user; keeps an API Token (never the password) in your config
  folder.

## Use

`findex-search [--server https://findex.example/]`. On Windows the
[tray app](https://github.com/findex-search/findex-windows) starts it from its menu.

## Build

`cargo build --release` (Linux, macOS), or cross-build Windows with
`--target x86_64-pc-windows-gnu`. The UI lives in `ui/*.slint`, compiled by `build.rs`.
`SLINT_BACKEND=winit-software` switches to the software renderer where OpenGL is missing.

`cargo run --features shots -- --screenshots <dir>` renders every window with sample data into
PNGs (dark and light), with no display or Server needed.

> [!NOTE]
> **AI disclosure.** findex is written largely by AI coding agents (Claude, Codex) under the
> direction and review of a human maintainer. Every change goes through strict lints, tests and
> independent AI audits before release, but read the code and keep backups before you trust it
> with your data.

## License

MIT. See [LICENSE](LICENSE). The UI toolkit, Slint, is used under its
[Royalty-free license](https://slint.dev/terms-and-conditions#royalty-free) (the help window
carries its "About Slint" notice).
