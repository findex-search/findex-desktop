//! A Location's Properties: the Devices and Volumes behind it with state, capacity and their
//! Volume Properties, formatted for the cards in `ui/properties.slint`.

use std::collections::{BTreeMap, HashSet};

use slint::{ModelRc, VecModel};

use crate::api::{SourceDevice, SourceVolume, Sources};
use crate::format;
use crate::locations::plain_root;
use crate::sidebar::Scope;
use crate::volprops;
use crate::{DeviceCard, Kv, PropTab, SmartAttr, TabItem, TabRow, VolumeCard};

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
                    .filter(|v| holds(v, &root.path))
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
        Scope::Root(d, r) => format!("{} on {d}", r.label()),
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
        raw: "".into(),
    }
}

/// A row with the raw `key=value` of the property it shows.
fn kv_raw(key: &str, value: impl Into<String>, p: &crate::api::Properties, prop: &str) -> Kv {
    Kv {
        raw: p
            .get(prop)
            .map(|v| volprops::raw_line(prop, v))
            .unwrap_or_default()
            .into(),
        ..kv(key, value)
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
    } else if volprops::flag(&v.properties, "disk.removable") == Some(true) {
        "Removable"
    } else if !v.properties.is_empty() {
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
    let p = &v.properties;
    let label = volprops::text(p, "partition.label").filter(|l| !l.is_empty());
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
    let shown = volprops::text(p, "volume.display_name").filter(|n| !n.trim().is_empty());
    let title = match (shown, label) {
        (Some(n), _) => n.trim().to_owned(),
        (None, Some(l)) => format!("{l} ({place})"),
        (None, None) => place,
    };
    let mut general = vec![kv("Type", kind(v))];
    if let Some(m) = media(p) {
        general.push(kv("Media", m));
    }
    let fs = v.filesystem.clone().unwrap_or_else(|| "–".into());
    general.push(kv_raw(
        "File system",
        match volprops::text(p, "fs.version") {
            Some(ver) => format!("{fs} ({ver})"),
            None => fs,
        },
        p,
        "fs.version",
    ));
    let failing = volprops::flag(p, "smart.passed") == Some(false);
    if let Some(passed) = volprops::flag(p, "smart.passed") {
        general.push(kv_raw(
            "Status",
            if passed {
                "Healthy (SMART passed)"
            } else {
                "Failing (SMART)"
            },
            p,
            "smart.passed",
        ));
    }
    if let Some(t) = volprops::num(p, "disk.temperature_c") {
        general.push(kv_raw(
            "Temperature",
            volprops::format_value("disk.temperature_c", &crate::api::PropValue::Float(t)),
            p,
            "disk.temperature_c",
        ));
    }
    general.extend([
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
    ]);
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
    if let (Some(total), Some(free)) = (
        volprops::uint(p, "partition.total_bytes"),
        volprops::uint(p, "partition.free_bytes"),
    ) && total > 0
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
    let tabs = tabs(p);
    let items: Vec<TabItem> = std::iter::once("General".into())
        .chain(tabs.iter().map(|t| t.title.clone()))
        .enumerate()
        .map(|(i, title)| TabItem {
            title,
            index: i32::try_from(i).unwrap_or(i32::MAX),
        })
        .collect();
    card.tab_items = ModelRc::new(VecModel::from(items));
    card.tabs = ModelRc::new(VecModel::from(tabs));
    card.failing = failing;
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
        let p = &v.properties;
        let (Some(t), Some(f)) = (
            volprops::uint(p, "partition.total_bytes"),
            volprops::uint(p, "partition.free_bytes"),
        ) else {
            continue;
        };
        let key = volprops::text(p, "partition.device")
            .map_or_else(|| v.mount_point.clone(), str::to_owned);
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

/// "Solid state (SSD), `NVMe`" from `disk.rotational`, `disk.bus` and USB speed or port.
fn media(p: &crate::api::Properties) -> Option<String> {
    let kind = volprops::flag(p, "disk.rotational").map(|r| {
        if r {
            "Hard disk (HDD)"
        } else {
            "Solid state (SSD)"
        }
    });
    let bus = volprops::text(p, "disk.bus").map(|b| {
        match (
            volprops::num(p, "disk.usb_speed_mbps"),
            volprops::text(p, "disk.port"),
        ) {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "display only"
            )]
            (Some(mbps), _) if b == "usb" => format!("USB {}", bitrate((mbps * 1e6) as u64)),
            (_, Some(port)) => format!("{} ({port})", b.to_uppercase()),
            _ => b.to_uppercase(),
        }
    });
    let parts: Vec<String> = [kind.map(str::to_owned), bus]
        .into_iter()
        .flatten()
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// Everything but what General shows (space figures, the display name in the name box), one
/// tab per section.
fn tabs(p: &crate::api::Properties) -> Vec<PropTab> {
    let skip = [
        "partition.total_bytes",
        "partition.free_bytes",
        "volume.display_name",
    ];
    volprops::sections(p, &skip)
        .into_iter()
        .map(|s| PropTab {
            title: s.title.into(),
            rows: ModelRc::new(VecModel::from(
                s.rows
                    .into_iter()
                    .map(|r| Kv {
                        key: r.label.into(),
                        value: r.value.into(),
                        raw: r.raw.into(),
                    })
                    .collect::<Vec<_>>(),
            )),
            attrs: ModelRc::new(VecModel::from(
                s.attrs
                    .into_iter()
                    .map(|a| SmartAttr {
                        id: a.id.to_string().into(),
                        name: a.name.into(),
                        value: a.value.into(),
                        worst: a.worst.into(),
                        threshold: a.threshold.into(),
                        raw: a.raw.into(),
                        failed: a.failed,
                        raw_lines: a.raw_lines.into(),
                    })
                    .collect::<Vec<_>>(),
            )),
        })
        .collect()
}

/// Width of a tab at the dialog's 12px font (pixels), on the generous side: the label (the
/// selected one is bold) plus the button's padding and the gap to the next tab.
fn tab_width(title: &str) -> f32 {
    let chars = u16::try_from(title.chars().count()).unwrap_or(u16::MAX);
    f32::from(chars) * 7.5 + 28.0
}

/// The tabs packed into rows that fit `width` (pixels), like Windows' multi-row tabs. A tab
/// wider than a whole row gets a row of its own.
pub fn tab_rows(items: &[TabItem], width: f32) -> Vec<TabRow> {
    let mut rows: Vec<Vec<TabItem>> = vec![Vec::new()];
    let mut used = 0.0;
    for t in items {
        let w = tab_width(&t.title);
        if used + w > width && rows.last().is_some_and(|r| !r.is_empty()) {
            rows.push(Vec::new());
            used = 0.0;
        }
        used += w;
        if let Some(r) = rows.last_mut() {
            r.push(t.clone());
        }
    }
    rows.into_iter()
        .map(|r| TabRow {
            tabs: ModelRc::new(VecModel::from(r)),
        })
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
    use crate::locations::Root;
    use slint::Model as _;

    #[test]
    fn totals_count_each_disk_once() {
        use crate::api::PropValue;
        let props: crate::api::Properties = [
            ("partition.total_bytes", PropValue::Int(1000)),
            ("partition.free_bytes", PropValue::Int(250)),
            ("partition.device", PropValue::Text("sda".into())),
            ("smart.passed", PropValue::Flag(true)),
            ("disk.rotational", PropValue::Flag(false)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        let vol = |m: &str| SourceVolume {
            mount_point: m.into(),
            properties: props.clone(),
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
        let v = volume_card(&d, "Online", &d.volumes[0], Some(false));
        let general: Vec<String> = v
            .general
            .iter()
            .take(4)
            .map(|k| format!("{}={}", k.key, k.value))
            .collect();
        assert_eq!(
            general,
            [
                "Type=Fixed disk",
                "Media=Solid state (SSD)",
                "File system=–",
                "Status=Healthy (SMART passed)"
            ]
        );
        let titles: Vec<String> = v.tabs.iter().map(|s| s.title.to_string()).collect();
        assert_eq!(titles, ["Partition", "Disk", "SMART"]);
        let items: Vec<(String, i32)> = v
            .tab_items
            .iter()
            .map(|t| (t.title.to_string(), t.index))
            .collect();
        assert_eq!(
            items,
            [
                ("General".to_owned(), 0),
                ("Partition".to_owned(), 1),
                ("Disk".to_owned(), 2),
                ("SMART".to_owned(), 3)
            ]
        );
        assert_eq!(v.used_bytes, "750 bytes");
        assert_eq!(v.title, "/a");
        assert!(!v.in_search && v.changed);
        assert_eq!(kind(&d.volumes[0]), "Fixed disk");
        assert_eq!(bitrate(3_000_000), "3 Mbit/s");
        let all = Sources {
            admin: false,
            devices: vec![d.clone()],
        };
        let b = Root {
            path: "/b".into(),
            name: None,
        };
        let one = filter(&all, &Scope::Root("nas".into(), b.clone()));
        assert_eq!(one.devices[0].volumes.len(), 1);
        assert_eq!(filter(&all, &Scope::Device("pc".into())).devices.len(), 0);
        assert_eq!(filter(&all, &Scope::All).devices[0].volumes.len(), 2);
        assert_eq!(heading(&Scope::Root("nas".into(), b)), "/b on nas");
        let g = Root {
            path: r"G:\".into(),
            name: Some("Data (G:)".into()),
        };
        assert_eq!(heading(&Scope::Root("pc".into(), g)), "Data (G:) on pc");
    }

    #[test]
    fn many_tabs_wrap_into_rows() {
        let tab = |(i, t): (usize, &str)| TabItem {
            title: t.into(),
            index: i32::try_from(i).unwrap_or_default(),
        };
        let tabs: Vec<TabItem> = [
            "General",
            "Partition",
            "Disk",
            "SMART",
            "NVMe health",
            "Filesystem",
            "NTFS",
            "Custom",
        ]
        .into_iter()
        .enumerate()
        .map(tab)
        .collect();
        let count = |rows: &[TabRow]| rows.iter().map(|r| r.tabs.row_count()).sum::<usize>();
        let wide = tab_rows(&tabs, 440.0);
        assert_eq!(wide.len(), 2);
        assert_eq!(count(&wide), 8);
        // Narrower: more rows, none wider than the room, nothing lost.
        let narrow = tab_rows(&tabs, 300.0);
        assert!(narrow.len() > 2);
        assert_eq!(count(&narrow), 8);
        for r in &narrow {
            let w: f32 = r.tabs.iter().map(|t| tab_width(&t.title)).sum();
            assert!(w <= 300.0 || r.tabs.row_count() == 1);
        }
    }
}
