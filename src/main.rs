//! `findex-search`: a fast native search window over the findex Server, for Windows, Linux and
//! macOS. Results stream in as you type; only visible rows are drawn, so very long result lists
//! stay smooth. Opening a Result uses the local File when it's on this computer, else fetches it
//! from its Device through the Server.
//!
//! Usage: `findex-search [--server https://findex.example/]` (the server is remembered after the
//! first login; the Windows tray app passes it along).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod api;
mod app;
mod columns;
mod config;
mod format;
mod help;
mod locations;
mod prefs;
mod sidebar;
mod sources;
mod thumbs;
mod worker;

fn main() -> anyhow::Result<()> {
    let path = config::Config::path();
    let mut config = config::Config::load(&path);
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--server")
        && let Some(s) = args.get(i + 1)
        && config.server.is_empty()
    {
        config.server.clone_from(s);
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("findex")
            .with_inner_size([1100.0, 700.0])
            .with_min_inner_size([520.0, 300.0]),
        ..Default::default()
    };
    eframe::run_native(
        "findex",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, path, config)))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
