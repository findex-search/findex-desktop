//! `findex-search`: a fast native search window over the findex Server, for Windows, Linux and
//! macOS. Results stream in as you type; only visible rows exist, so very long result lists
//! stay smooth. Opening a Result uses the local File when it's on this computer, else fetches it
//! from its Device through the Server.
//!
//! Usage: `findex-search [--server https://findex.example/]` (the server is remembered after the
//! first login; the Windows tray app passes it along).
#![cfg_attr(windows, windows_subsystem = "windows")]

/// The windows and types compiled from `ui/*.slint` by `build.rs`.
#[allow(
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    reason = "generated code"
)]
mod ui {
    slint::include_modules!();
}
pub use ui::*;

mod actions;
mod api;
mod app;
mod columns;
mod config;
mod format;
mod help;
mod hits;
mod locations;
mod menus;
mod pathfmt;
mod pathfmt_ui;
mod prefs;
mod propcopy;
mod proplabels;
mod props;
mod session;
#[cfg(feature = "shots")]
mod shots;
mod sidebar;
mod sources;
mod thumbs;
mod volprops;
mod wiring;
mod worker;

fn main() -> anyhow::Result<()> {
    menus::themed();
    let path = config::Config::path();
    let mut config = config::Config::load(&path);
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--server")
        && let Some(s) = args.get(i + 1)
        && config.server.is_empty()
    {
        config.server.clone_from(s);
    }
    #[cfg(feature = "shots")]
    if let Some(i) = args.iter().position(|a| a == "--screenshots") {
        let dir = args.get(i + 1).map_or(".", String::as_str);
        return shots::run(std::path::Path::new(dir));
    }
    app::App::install(path, config)?;
    app::with_app(|a| a.start(true));
    app::run()?;
    Ok(())
}
