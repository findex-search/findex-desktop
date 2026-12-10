//! A Location's Properties: the Devices and Volumes behind it with state, capacity, disk and
//! SMART, formatted for the cards in `ui/properties.slint`.

use std::collections::HashSet;

use slint::{ModelRc, VecModel};

use crate::api::{Disk, SourceDevice, SourceVolume, Sources};
use crate::format;
use crate::locations::plain_root;
use crate::sidebar::Scope;
use crate::{DeviceCard, VolumeCard};

/// The Sources behind `scope`: every Device, one Device, or the Volumes holding an Index Root.
#[must_use]
pub fn filter(s: &Sources, scope: &Scope) -> Sources {
    let devices = match scope {
        Scope::All => s.devices.clone(),
        Scope::Device(name) => s
            .devices
            .iter()
            .filter(|d| &d.name == name)
            .cloned()
            .collect(),
        Scope::Root(name, root) => s
            .devices
            .iter()
            .filter(|d| &d.name == name)
            .map(|d| SourceDevice {
                volumes: d
                    .volumes
                    .iter()
                    .filter(|v| holds(v, root))
                    .cloned()
                    .collect(),
                ..d.clone()
            })
            .collect(),
    };
    Sources {
        admin: s.admin,
        devices,
    }
}

/// Whether a Volume holds the Index Root `root` (plain form).
fn holds(v: &SourceVolume, root: &str) -> bool {
    if v.index_roots.is_empty() {
        plain_root(&v.mount_point) == root
    } else {
        v.index_roots.iter().any(|r| plain_root(r) == root)
    }
}

/// The dialog's heading for `scope`.
#[must_use]
pub fn heading(scope: &Scope) -> String {
    match scope {
        Scope::All => "All locations".into(),
        Scope::Device(d) => d.clone(),
        Scope::Root(d, r) => format!("{r} on {d}"),
    }
}

/// The dialog's cards, one per Device.
#[must_use]
pub fn cards(s: &Sources) -> Vec<DeviceCard> {
    s.devices.iter().map(device_card).collect()
}

fn device_card(d: &SourceDevice) -> DeviceCard {
    let (state, kind) = state_text(d);
    let (has_bar, used, capacity) = match device_totals(d) {
        Some((total, free)) => (
            true,
            used_fraction(total, free),
            capacity_text(total, free, " across all disks"),
        ),
        None => (false, 0.0, String::new()),
    };
    let volumes: Vec<VolumeCard> = d.volumes.iter().map(volume_card).collect();
    DeviceCard {
        name: d.name.as_str().into(),
        owner: d.owner.as_str().into(),
        state: state.into(),
        state_kind: kind,
        seen: format!(
            "Last seen {}  ·  Last synced {}",
            when(d.last_seen_ns),
            when(d.last_synced_ns)
        )
        .into(),
        has_bar,
        used,
        capacity: capacity.into(),
        volumes: ModelRc::new(VecModel::from(volumes)),
    }
}

fn volume_card(v: &SourceVolume) -> VolumeCard {
    let label = if v.index_roots.is_empty() {
        v.mount_point.clone()
    } else {
        v.index_roots.join(", ")
    };
    let stats = format!(
        "{} items  ·  {}{}",
        format::thousands(v.items),
        format::size_u64(v.size),
        if v.hidden {
            "  ·  hidden from search"
        } else {
            ""
        }
    );
    let mut card = VolumeCard {
        label: label.replace(r"\\?\", "").into(),
        filesystem: v.filesystem.clone().unwrap_or_default().into(),
        stats: stats.into(),
        in_search: !v.hidden,
        ..VolumeCard::default()
    };
    if let Some(disk) = &v.disk {
        if let (Some(total), Some(free)) = (disk.total_bytes, disk.free_bytes)
            && total > 0
        {
            card.has_bar = true;
            card.used = used_fraction(total, free);
            card.capacity = capacity_text(total, free, "").into();
        }
        card.facts = facts(disk).into();
        card.smart = smart(disk).into();
        card.failing = disk.health.as_deref() == Some("failing");
        card.details = details(disk).into();
    }
    card
}

/// A Device's state and its colour kind (0 offline, 1 online, 2 standby, 3 syncing, 4 sending).
fn state_text(d: &SourceDevice) -> (String, i32) {
    match d.state.as_str() {
        "sending" => (
            d.rate_bps.map_or("Sending files".into(), |b| {
                format!("Sending files ({})", bitrate(b))
            }),
            4,
        ),
        "syncing" => ("Syncing".into(), 3),
        "online" => ("Online".into(), 1),
        "standby" => ("Standby".into(), 2),
        _ => ("Offline".into(), 0),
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

/// Sum of capacity and free space over a Device's disks, each disk counted
/// once even when several Volumes sit on it.
fn device_totals(d: &SourceDevice) -> Option<(u64, u64)> {
    let mut seen = HashSet::new();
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

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "display only"
)]
fn used_fraction(total: u64, free: u64) -> f32 {
    (total.saturating_sub(free) as f64 / total.max(1) as f64) as f32
}

fn capacity_text(total: u64, free: u64, suffix: &str) -> String {
    format!(
        "{} used  ·  {} free of {}{suffix}",
        format::size_u64(total.saturating_sub(free)),
        format::size_u64(free),
        format::size_u64(total)
    )
}

fn facts(d: &Disk) -> String {
    [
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
    .collect::<Vec<_>>()
    .join("  ·  ")
}

fn smart(d: &Disk) -> String {
    [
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
    .collect::<Vec<_>>()
    .join("  ·  ")
}

/// Every disk field, one "Key: value" per line.
fn details(d: &Disk) -> String {
    [
        ("Label", d.label.clone()),
        ("Model", d.model.clone()),
        ("Serial number", d.serial.clone()),
        ("Firmware", d.firmware.clone()),
        ("Connection", d.bus.as_ref().map(|b| b.to_uppercase())),
        ("Port", d.port.clone()),
        ("Health", d.health.clone()),
        ("Power-on hours", d.power_on_hours.map(format::thousands)),
        ("Power cycles", d.power_cycles.map(format::thousands)),
        ("Device", d.device.clone()),
    ]
    .into_iter()
    .filter_map(|(k, v)| v.map(|v| format!("{k:<15} {v}")))
    .collect::<Vec<_>>()
    .join("\n")
}

fn when(ns: Option<i64>) -> String {
    if ns.is_some() {
        format::date(ns)
    } else {
        "never".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_count_each_disk_once() {
        let disk = Disk {
            total_bytes: Some(1000),
            free_bytes: Some(250),
            device: Some("sda".into()),
            health: Some("ok".into()),
            rotational: Some(false),
            ..Disk::default()
        };
        let vol = |m: &str| SourceVolume {
            mount_point: m.into(),
            disk: Some(disk.clone()),
            ..SourceVolume::default()
        };
        let d = SourceDevice {
            name: "nas".into(),
            state: "online".into(),
            volumes: vec![vol("/a"), vol("/b")],
            ..SourceDevice::default()
        };
        assert_eq!(device_totals(&d), Some((1000, 250)));
        let card = device_card(&d);
        assert_eq!(card.state, "Online");
        assert!((card.used - 0.75).abs() < 1e-6);
        assert_eq!(smart(&disk), "Health: OK");
        assert_eq!(facts(&disk), "SSD");
        assert_eq!(bitrate(3_000_000), "3 Mbit/s");
        let all = Sources {
            admin: false,
            devices: vec![d.clone()],
        };
        let one = filter(&all, &Scope::Root("nas".into(), "/b".into()));
        assert_eq!(one.devices[0].volumes.len(), 1);
        assert_eq!(filter(&all, &Scope::Device("pc".into())).devices.len(), 0);
        assert_eq!(filter(&all, &Scope::All).devices[0].volumes.len(), 2);
        assert_eq!(
            heading(&Scope::Root("nas".into(), "/b".into())),
            "/b on nas"
        );
    }
}
