//! A Location's Properties: the Devices and Volumes behind it with state, capacity, disk and
//! SMART, formatted for the cards in `ui/properties.slint`.

use std::collections::{BTreeMap, HashSet};

use slint::{ModelRc, VecModel};

use crate::api::{Disk, SourceDevice, SourceVolume, Sources};
use crate::format;
use crate::locations::plain_root;
use crate::sidebar::Scope;
use crate::{DeviceCard, Kv, VolumeCard};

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

/// The dialog's cards, one per Device. `pending` holds "In search" changes not applied yet
/// (device index, volume index, on).
#[must_use]
pub fn cards(s: &Sources, pending: &BTreeMap<(usize, usize), bool>) -> Vec<DeviceCard> {
    s.devices
        .iter()
        .enumerate()
        .map(|(di, d)| device_card(d, di, pending))
        .collect()
}

fn kv(key: &str, value: impl Into<String>) -> Kv {
    Kv {
        key: key.into(),
        value: value.into().into(),
    }
}

fn device_card(
    d: &SourceDevice,
    di: usize,
    pending: &BTreeMap<(usize, usize), bool>,
) -> DeviceCard {
    let (state, kind) = state_text(d);
    let (has_space, used, capacity) = match device_totals(d) {
        Some((total, free)) => (
            true,
            used_fraction(total, free),
            format!(
                "{} free of {}",
                format::size_u64(free),
                format::size_u64(total)
            ),
        ),
        None => (false, 0.0, String::new()),
    };
    let volumes: Vec<VolumeCard> = d
        .volumes
        .iter()
        .enumerate()
        .map(|(vi, v)| volume_card(d, &state, v, pending.get(&(di, vi)).copied()))
        .collect();
    DeviceCard {
        name: d.name.as_str().into(),
        owner: d.owner.as_str().into(),
        state: state.into(),
        state_kind: kind,
        seen: format!("Last seen {}", when(d.last_seen_ns)).into(),
        has_space,
        used,
        capacity: capacity.into(),
        volumes: ModelRc::new(VecModel::from(volumes)),
    }
}

/// What kind of storage a Volume is, like Windows' "Type".
fn kind(v: &SourceVolume) -> &'static str {
    let fs = v.filesystem.as_deref().unwrap_or_default().to_lowercase();
    let mount = v.mount_point.as_str();
    if ["nfs", "cifs", "smb", "smbfs", "9p", "fuse.sshfs"].contains(&fs.as_str())
        || mount.starts_with(r"\\")
    {
        "Network"
    } else if mount.starts_with("/storage/") || mount.starts_with("/sdcard") {
        "Phone storage"
    } else if v.disk.as_ref().is_some_and(|d| d.removable) {
        "Removable"
    } else if v.disk.is_some() {
        "Fixed disk"
    } else {
        "Folder"
    }
}

fn bytes(n: u64) -> String {
    format!("{} bytes", format::thousands(n))
}

fn volume_card(
    d: &SourceDevice,
    state: &str,
    v: &SourceVolume,
    pending: Option<bool>,
) -> VolumeCard {
    let roots = if v.index_roots.is_empty() {
        v.mount_point.clone()
    } else {
        v.index_roots.join(", ")
    };
    let roots = roots.replace(r"\\?\", "");
    let label = v
        .disk
        .as_ref()
        .and_then(|k| k.label.clone())
        .filter(|l| !l.is_empty());
    // The indexed folder names the Volume; the Mount Point is often a shared parent (`/mnt`,
    // `/storage`) that tells Volumes apart badly.
    let place = if v.index_roots.is_empty() {
        plain_root(&v.mount_point)
    } else {
        v.index_roots
            .iter()
            .map(|r| plain_root(r))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let title = match label {
        Some(l) => format!("{l} ({place})"),
        None => place,
    };
    let mut general = vec![
        kv("Type", kind(v)),
        kv(
            "File system",
            v.filesystem.clone().unwrap_or_else(|| "–".into()),
        ),
        kv("Device", format!("{}  ·  {state}", d.name)),
        kv("Index roots", roots.as_str()),
        kv(
            "Indexed",
            format!(
                "{} items  ·  {} folders  ·  {}",
                format::thousands(v.items),
                format::thousands(v.folders),
                format::size_u64(v.size)
            ),
        ),
        kv("Last seen", when(d.last_seen_ns)),
        kv("Last synced", when(v.last_synced_ns.or(d.last_synced_ns))),
    ];
    if v.hidden && pending.is_none() {
        general.push(kv("Search", "Hidden from search"));
    }
    let mut card = VolumeCard {
        title: title.into(),
        roots: roots.into(),
        general: ModelRc::new(VecModel::from(general)),
        in_search: pending.unwrap_or(!v.hidden),
        changed: pending.is_some(),
        ..VolumeCard::default()
    };
    if let Some(disk) = &v.disk {
        if let (Some(total), Some(free)) = (disk.total_bytes, disk.free_bytes)
            && total > 0
        {
            let free = free.min(total);
            card.has_space = true;
            card.used = used_fraction(total, free);
            card.used_bytes = bytes(total - free).into();
            card.used_size = format::size_u64(total - free).into();
            card.free_bytes = bytes(free).into();
            card.free_size = format::size_u64(free).into();
            card.capacity_bytes = bytes(total).into();
            card.capacity_size = format::size_u64(total).into();
            card.summary = format!(
                "{} free of {}",
                format::size_u64(free),
                format::size_u64(total)
            )
            .into();
        }
        card.hardware = ModelRc::new(VecModel::from(hardware(disk)));
        card.failing = disk.health.as_deref() == Some("failing");
    }
    if card.summary.is_empty() {
        card.summary = format!("{} items", format::thousands(v.items)).into();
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

/// The disk and SMART fields that have values.
fn hardware(d: &Disk) -> Vec<Kv> {
    let connection = d.bus.as_ref().map(|b| match (&d.port, d.usb_speed_mbps) {
        (_, Some(s)) if b == "usb" => format!("USB {}", bitrate(u64::from(s) * 1_000_000)),
        (Some(p), _) => format!("{} ({p})", b.to_uppercase()),
        _ => b.to_uppercase(),
    });
    [
        ("Model", d.model.clone()),
        ("Connection", connection),
        (
            "Media",
            d.rotational
                .map(|r| if r { "HDD" } else { "SSD" }.to_owned()),
        ),
        ("Serial number", d.serial.clone()),
        ("Firmware", d.firmware.clone()),
        (
            "Health",
            d.health.as_ref().map(|h| {
                if h == "ok" {
                    "OK".to_owned()
                } else {
                    h.clone()
                }
            }),
        ),
        ("Temperature", d.temperature_c.map(|t| format!("{t} °C"))),
        ("Power-on hours", d.power_on_hours.map(format::thousands)),
        ("Power cycles", d.power_cycles.map(format::thousands)),
        ("Wear", d.wear_percent.map(|w| format!("{w} %"))),
        ("Bad sectors", d.bad_sectors.map(format::thousands)),
        ("Disk", d.device.clone()),
    ]
    .into_iter()
    .filter_map(|(k, v)| v.map(|v| kv(k, v)))
    .collect()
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
        let card = device_card(&d, 0, &BTreeMap::new());
        assert_eq!(card.state, "Online");
        assert!((card.used - 0.75).abs() < 1e-6);
        let hw: Vec<String> = hardware(&disk)
            .iter()
            .map(|k| format!("{}={}", k.key, k.value))
            .collect();
        assert_eq!(hw, ["Media=SSD", "Health=OK", "Disk=sda"]);
        let v = volume_card(&d, "Online", &d.volumes[0], Some(false));
        assert_eq!(v.used_bytes, "750 bytes");
        assert_eq!(v.title, "/a");
        assert!(!v.in_search && v.changed);
        assert_eq!(kind(&d.volumes[0]), "Fixed disk");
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
