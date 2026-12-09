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
        egui::Window::new("Sources")
            .open(&mut open)
            .default_size([760.0, 520.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Refresh").clicked() {
                        refresh = true;
                    }
                    if self.rx.is_some() {
                        ui.spinner();
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| match &self.data {
                    None => {
                        ui.label("Loading…");
                    }
                    Some(Err(e)) => {
                        ui.colored_label(Color32::from_rgb(0xdc, 0x26, 0x26), e);
                    }
                    Some(Ok(s)) => {
                        for d in &s.devices {
                            device(ui, d, s.admin);
                        }
                    }
                });
            });
        self.open = open;
        if refresh {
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

fn device(ui: &mut egui::Ui, d: &SourceDevice, admin: bool) {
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
            });
            if let Some(disk) = &v.disk {
                disk_view(ui, disk);
            }
        }
    });
    ui.add_space(6.0);
}

fn disk_view(ui: &mut egui::Ui, d: &Disk) {
    if let (Some(total), Some(free)) = (d.total_bytes, d.free_bytes)
        && total > 0
    {
        #[allow(clippy::cast_precision_loss, reason = "display only")]
        let used = (total - free) as f32 / total as f32;
        ui.horizontal(|ui| {
            let bar = egui::ProgressBar::new(used)
                .desired_width(220.0)
                .fill(if used >= 0.9 {
                    Color32::from_rgb(0xdc, 0x26, 0x26)
                } else {
                    Color32::from_rgb(0x25, 0x63, 0xeb)
                });
            ui.add(bar);
            ui.label(format!(
                "{} free of {}",
                format::size_u64(free),
                format::size_u64(total)
            ));
        });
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
