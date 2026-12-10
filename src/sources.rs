//! The Sources window: every Device with its state and Volumes (capacity bar, disk, SMART).

use std::sync::mpsc;

use eframe::egui::{self, Color32, RichText};

use crate::api::{Api, Disk, SourceDevice, Sources};
use crate::format;

pub struct SourcesWindow {
    pub open: bool,
    data: Option<Result<Sources, String>>,
    rx: Option<mpsc::Receiver<Result<Sources, String>>>,
}

impl SourcesWindow {
    pub fn new() -> Self {
        Self {
            open: false,
            data: None,
            rx: None,
        }
    }

    /// Opens the window and loads fresh data.
    pub fn show_fresh(&mut self, api: &Api, ctx: &egui::Context) {
        self.open = true;
        let (tx, rx) = mpsc::channel();
        let (api, ctx) = (api.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(api.sources().map_err(|e| format!("{e:#}")));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
    }

    pub fn draw(&mut self, ctx: &egui::Context, api: &Api) {
        if let Some(rx) = &self.rx
            && let Ok(d) = rx.try_recv()
        {
            self.data = Some(d);
            self.rx = None;
        }
        let mut open = self.open;
        let mut refresh = false;
        let mut flip: Option<(i64, i64, bool)> = None;
        // A real OS window of its own (falls back to an embedded one where
        // the backend can't open more windows).
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("findex-sources"),
            egui::ViewportBuilder::default()
                .with_title("findex – Sources")
                .with_inner_size([760.0, 560.0])
                .with_min_inner_size([420.0, 240.0]),
            |ui, _class| {
                if ui.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape))
                {
                    open = false;
                }
                // Lay out within this window's own area: without it the content took the main
                // window's height, so the list ran past the bottom edge instead of scrolling.
                let area = ui.ctx().content_rect();
                let mut root = ui.new_child(egui::UiBuilder::new().max_rect(area));
                let ui = &mut root;
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("Refresh").clicked() {
                            refresh = true;
                        }
                        if self.rx.is_some() {
                            ui.spinner();
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| match &self.data {
                            None => {
                                ui.label("Loading…");
                            }
                            Some(Err(e)) => {
                                ui.colored_label(Color32::from_rgb(0xdc, 0x26, 0x26), e);
                            }
                            Some(Ok(s)) => {
                                for d in &s.devices {
                                    if let Some(f) = device(ui, d, s.admin) {
                                        flip = Some(f);
                                    }
                                }
                            }
                        });
                });
            },
        );
        self.open = open;
        if let Some((device, volume, hidden)) = flip {
            // Change it, then reload so the switch shows what the Server now says.
            self.open = true;
            let (tx, rx) = mpsc::channel();
            let (api, ctx) = (api.clone(), ctx.clone());
            std::thread::spawn(move || {
                let result = api
                    .set_volume_hidden(device, volume, hidden)
                    .and_then(|()| api.sources())
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send(result);
                ctx.request_repaint();
            });
            self.rx = Some(rx);
        } else if refresh {
            self.show_fresh(api, ctx);
        }
    }
}

fn state_text(d: &SourceDevice) -> (String, Color32) {
    match d.state.as_str() {
        "sending" => (
            d.rate_bps.map_or("Sending files".into(), |b| {
                format!("Sending files ({})", bitrate(b))
            }),
            Color32::from_rgb(0x25, 0x63, 0xeb),
        ),
        "syncing" => ("Syncing".into(), Color32::from_rgb(0xd9, 0x77, 0x06)),
        "online" => ("Online".into(), Color32::from_rgb(0x16, 0xa3, 0x4a)),
        "standby" => ("Standby".into(), Color32::from_rgb(0x4a, 0xa3, 0x6a)),
        _ => ("Offline".into(), Color32::GRAY),
    }
}

#[must_use]
pub fn bitrate(bps: u64) -> String {
    #[allow(clippy::cast_precision_loss, reason = "display only")]
    let b = bps as f64;
    if b >= 1e9 {
        format!("{:.1} Gbit/s", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} Mbit/s", b / 1e6)
    } else {
        format!("{:.0} kbit/s", (b / 1e3).max(1.0))
    }
}

/// Draws one Device; returns `(device, volume, hidden)` when its "In search" switch was flipped.
fn device(ui: &mut egui::Ui, d: &SourceDevice, admin: bool) -> Option<(i64, i64, bool)> {
    let mut flipped = None;
    let (state, color) = state_text(d);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(color, "●");
            ui.strong(&d.name);
            if admin {
                ui.label(RichText::new(&d.owner).weak());
            }
            ui.label(
                RichText::new(format!(
                    "{state} · Last seen: {} · Last synced: {}",
                    when(d.last_seen_ns),
                    when(d.last_synced_ns)
                ))
                .weak(),
            );
        });
        if let Some((total, free)) = device_totals(d) {
            capacity_bar(ui, total, free, 320.0, " across all disks");
        }
        for v in &d.volumes {
            ui.add_space(4.0);
            let label = if v.index_roots.is_empty() {
                v.mount_point.clone()
            } else {
                v.index_roots.join(", ")
            };
            ui.horizontal_wrapped(|ui| {
                ui.monospace(label.trim_start_matches(r"\\?\"));
                if let Some(fs) = &v.filesystem {
                    ui.label(RichText::new(fs).weak());
                }
                ui.label(
                    RichText::new(format!(
                        "{} items · {}{}",
                        format::thousands(v.items),
                        format::size_u64(v.size),
                        if v.hidden {
                            " · hidden from search"
                        } else {
                            ""
                        }
                    ))
                    .weak(),
                );
                let mut in_search = !v.hidden;
                if ui
                    .checkbox(&mut in_search, "In search")
                    .on_hover_text("Hides this Volume from everyone's search; its Entries stay. What gets indexed is chosen on the Device itself.")
                    .changed()
                {
                    flipped = Some((d.id, v.volume_id, !in_search));
                }
            });
            if let Some(disk) = &v.disk {
                disk_view(ui, disk);
            }
        }
    });
    ui.add_space(6.0);
    flipped
}

/// Sum of capacity and free space over a Device's disks, each disk counted
/// once even when several Volumes sit on it.
fn device_totals(d: &SourceDevice) -> Option<(u64, u64)> {
    let mut seen = std::collections::HashSet::new();
    let (mut total, mut free) = (0u64, 0u64);
    for v in &d.volumes {
        let Some(disk) = &v.disk else { continue };
        let (Some(t), Some(f)) = (disk.total_bytes, disk.free_bytes) else {
            continue;
        };
        let key = disk.device.clone().unwrap_or_else(|| v.mount_point.clone());
        if t > 0 && seen.insert(key) {
            total += t;
            free += f.min(t);
        }
    }
    (total > 0).then_some((total, free))
}

fn capacity_bar(ui: &mut egui::Ui, total: u64, free: u64, width: f32, suffix: &str) {
    #[allow(clippy::cast_precision_loss, reason = "display only")]
    let used = total.saturating_sub(free) as f32 / total as f32;
    ui.horizontal(|ui| {
        let bar = egui::ProgressBar::new(used)
            .desired_width(width)
            .fill(if used >= 0.9 {
                Color32::from_rgb(0xdc, 0x26, 0x26)
            } else {
                Color32::from_rgb(0x25, 0x63, 0xeb)
            });
        ui.add(bar);
        ui.label(format!(
            "{} used · {} free of {}{suffix}",
            format::size_u64(total.saturating_sub(free)),
            format::size_u64(free),
            format::size_u64(total)
        ));
    });
}

fn disk_view(ui: &mut egui::Ui, d: &Disk) {
    if let (Some(total), Some(free)) = (d.total_bytes, d.free_bytes)
        && total > 0
    {
        capacity_bar(ui, total, free, 220.0, "");
    }
    let facts: Vec<String> = [
        d.label.as_ref().map(|l| format!("“{l}”")),
        d.model.clone(),
        d.bus.as_ref().map(|b| match (&d.port, d.usb_speed_mbps) {
            (_, Some(s)) if b == "usb" => format!("USB {}", bitrate(u64::from(s) * 1_000_000)),
            (Some(p), _) => format!("{} ({p})", b.to_uppercase()),
            _ => b.to_uppercase(),
        }),
        d.rotational
            .map(|r| if r { "HDD".into() } else { "SSD".into() }),
        d.removable.then(|| "removable".into()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let smart: Vec<String> = [
        d.health
            .as_ref()
            .map(|h| format!("Health: {}", if h == "ok" { "OK" } else { h })),
        d.power_on_hours
            .map(|h| format!("Hours: {}", format::thousands(h))),
        d.power_cycles
            .map(|c| format!("Cycles: {}", format::thousands(c))),
        d.wear_percent.map(|w| format!("Wear: {w} %")),
        d.bad_sectors
            .map(|b| format!("Bad sectors: {}", format::thousands(b))),
        d.temperature_c.map(|t| format!("Temp: {t} °C")),
    ]
    .into_iter()
    .flatten()
    .collect();
    // Facts on the line; every field, serial included, on hover.
    let resp = ui.label(RichText::new(facts.join(" · ")).weak());
    if !smart.is_empty() {
        let failing = d.health.as_deref() == Some("failing");
        let text = RichText::new(smart.join(" · "));
        ui.label(if failing {
            text.color(Color32::from_rgb(0xdc, 0x26, 0x26))
        } else {
            text.weak()
        });
    }
    resp.on_hover_ui(|ui| {
        egui::Grid::new(ui.next_auto_id())
            .num_columns(2)
            .show(ui, |ui| {
                let mut row = |k: &str, v: Option<String>| {
                    if let Some(v) = v {
                        ui.label(RichText::new(k).weak());
                        ui.label(v);
                        ui.end_row();
                    }
                };
                row("Label", d.label.clone());
                row("Model", d.model.clone());
                row("Serial number", d.serial.clone());
                row("Firmware", d.firmware.clone());
                row("Connection", d.bus.as_ref().map(|b| b.to_uppercase()));
                row("Port", d.port.clone());
                row("Health", d.health.clone());
                row("Power-on hours", d.power_on_hours.map(format::thousands));
                row("Power cycles", d.power_cycles.map(format::thousands));
                row("Device", d.device.clone());
            });
    });
}

fn when(ns: Option<i64>) -> String {
    if ns.is_some() {
        format::date(ns)
    } else {
        "never".into()
    }
}
