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

<details>
<summary><b>Screenshots</b> (sample data)</summary>

<table>
<tr><th>Dark</th><th>Light</th></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/main-dark.png" alt="Results from every device as you type, with Filters, Locations and Bookmarks (dark)" width="420"><br><sub>Results from every device as you type, with Filters, Locations and Bookmarks</sub></td><td align="center" valign="top"><img src="assets/screenshots/main-light.png" alt="Results from every device as you type, with Filters, Locations and Bookmarks (light)" width="420"><br><sub>Results from every device as you type, with Filters, Locations and Bookmarks</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/menu-dark.png" alt="Right-click a result: open, copy path, Copy as … (Path formats), download (dark)" width="420"><br><sub>Right-click a result: open, copy path, Copy as … (Path formats), download</sub></td><td align="center" valign="top"><img src="assets/screenshots/menu-light.png" alt="Right-click a result: open, copy path, Copy as … (Path formats), download (light)" width="420"><br><sub>Right-click a result: open, copy path, Copy as … (Path formats), download</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/grid-dark.png" alt="Thumbnails view with live previews from any device (dark)" width="420"><br><sub>Thumbnails view with live previews from any device</sub></td><td align="center" valign="top"><img src="assets/screenshots/grid-light.png" alt="Thumbnails view with live previews from any device (light)" width="420"><br><sub>Thumbnails view with live previews from any device</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/location-menu-dark.png" alt="Right-click a Location: Properties, Copy properties, Copy raw properties (dark)" width="420"><br><sub>Right-click a Location: Properties, Copy properties, Copy raw properties</sub></td><td align="center" valign="top"><img src="assets/screenshots/location-menu-light.png" alt="Right-click a Location: Properties, Copy properties, Copy raw properties (light)" width="420"><br><sub>Right-click a Location: Properties, Copy properties, Copy raw properties</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/props-all-dark.png" alt="Properties of All locations: devices and their drives (dark)" width="420"><br><sub>Properties of All locations: devices and their drives</sub></td><td align="center" valign="top"><img src="assets/screenshots/props-all-light.png" alt="Properties of All locations: devices and their drives (light)" width="420"><br><sub>Properties of All locations: devices and their drives</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/props-volume-dark.png" alt="A drive's Properties, General tab: type, filesystem, status, space ring, In search (dark)" width="420"><br><sub>A drive's Properties, General tab: type, filesystem, status, space ring, In search</sub></td><td align="center" valign="top"><img src="assets/screenshots/props-volume-light.png" alt="A drive's Properties, General tab: type, filesystem, status, space ring, In search (light)" width="420"><br><sub>A drive's Properties, General tab: type, filesystem, status, space ring, In search</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/props-copy-menu-dark.png" alt="Right-click any property: Copy, Copy value, Copy raw, Copy all (dark)" width="420"><br><sub>Right-click any property: Copy, Copy value, Copy raw, Copy all</sub></td><td align="center" valign="top"><img src="assets/screenshots/props-copy-menu-light.png" alt="Right-click any property: Copy, Copy value, Copy raw, Copy all (light)" width="420"><br><sub>Right-click any property: Copy, Copy value, Copy raw, Copy all</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/props-volume-partition-dark.png" alt="One tab per Volume Property group the Agent reports (Partition, Disk, NVMe health …) (dark)" width="420"><br><sub>One tab per Volume Property group the Agent reports (Partition, Disk, NVMe health …)</sub></td><td align="center" valign="top"><img src="assets/screenshots/props-volume-partition-light.png" alt="One tab per Volume Property group the Agent reports (Partition, Disk, NVMe health …) (light)" width="420"><br><sub>One tab per Volume Property group the Agent reports (Partition, Disk, NVMe health …)</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/props-volume-smart-dark.png" alt="The SMART tab: health figures and the attribute table (dark)" width="420"><br><sub>The SMART tab: health figures and the attribute table</sub></td><td align="center" valign="top"><img src="assets/screenshots/props-volume-smart-light.png" alt="The SMART tab: health figures and the attribute table (light)" width="420"><br><sub>The SMART tab: health figures and the attribute table</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/formats-simple-dark.png" alt="Path formats: map a device's paths onto this computer (e.g. N:\) (dark)" width="420"><br><sub>Path formats: map a device's paths onto this computer (e.g. N:\)</sub></td><td align="center" valign="top"><img src="assets/screenshots/formats-simple-light.png" alt="Path formats: map a device's paths onto this computer (e.g. N:\) (light)" width="420"><br><sub>Path formats: map a device's paths onto this computer (e.g. N:\)</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/help-dark.png" alt="Search syntax help (dark)" width="420"><br><sub>Search syntax help</sub></td><td align="center" valign="top"><img src="assets/screenshots/help-light.png" alt="Search syntax help (light)" width="420"><br><sub>Search syntax help</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/login-dark.png" alt="Log in once with your findex user (dark)" width="420"><br><sub>Log in once with your findex user</sub></td><td align="center" valign="top"><img src="assets/screenshots/login-light.png" alt="Log in once with your findex user (light)" width="420"><br><sub>Log in once with your findex user</sub></td></tr>
<tr><td align="center" valign="top"><img src="assets/screenshots/narrow-dark.png" alt="Narrow windows hide the sidebar (dark)" width="420"><br><sub>Narrow windows hide the sidebar</sub></td><td align="center" valign="top"><img src="assets/screenshots/narrow-light.png" alt="Narrow windows hide the sidebar (light)" width="420"><br><sub>Narrow windows hide the sidebar</sub></td></tr>
</table>

Rendered with `cargo run --release --features shots -- --screenshots <dir>` (fixture data, no Server needed).

</details>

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
