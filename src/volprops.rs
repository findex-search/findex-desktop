//! Volume Properties for the Properties dialog: friendly labels and units for the known keys,
//! the raw key for any other, grouped by key prefix. Key naming follows `docs/volume-properties.md`
//! in the planning repo (dotted groups, unit suffixes `_bytes`, `_c`, `_hours`, `_pct`, `_at` …).
//! Unknown keys are always shown, never dropped.

use std::collections::BTreeMap;

use crate::api::{PropValue, Properties};
use crate::format;

/// Labels for known keys (the section heading already says "Partition", "Disk" …).
const LABELS: &[(&str, &str)] = &[
    ("partition.label", "Label"),
    ("partition.letter", "Drive letter"),
    ("partition.total_bytes", "Capacity"),
    ("partition.free_bytes", "Free"),
    ("partition.device", "Device"),
    ("partition.number", "Number"),
    ("partition.offset_bytes", "Offset"),
    ("partition.size_bytes", "Partition size"),
    ("partition.style", "Partition table"),
    ("partition.type_guid", "Type GUID"),
    ("partition.guid", "Partition GUID"),
    ("partition.name", "Name"),
    ("partition.mbr_type", "MBR type"),
    ("partition.bootable", "Bootable"),
    ("partition.service", "Service partition"),
    ("partition.gpt_attributes", "GPT attributes"),
    ("partition.extents_count", "Extents"),
    ("disk.vendor", "Vendor"),
    ("disk.model", "Model"),
    ("disk.family", "Family"),
    ("disk.serial", "Serial number"),
    ("disk.wwn", "WWN"),
    ("disk.firmware", "Firmware"),
    ("disk.bus", "Connection"),
    ("disk.port", "Port"),
    ("disk.device", "Device"),
    ("disk.number", "Disk number"),
    ("disk.removable", "Removable"),
    ("disk.rotational", "Rotational (HDD)"),
    ("disk.rotation_rpm", "Rotation rate"),
    ("disk.size_bytes", "Disk size"),
    ("disk.logical_sector_bytes", "Logical sector"),
    ("disk.physical_sector_bytes", "Physical sector"),
    ("disk.trim", "TRIM"),
    ("disk.temperature_c", "Temperature"),
    ("disk.usb_speed_mbps", "USB speed"),
    ("disk.form_factor", "Form factor"),
    ("smart.passed", "SMART passed"),
    ("smart.power_on_hours", "Power-on time"),
    ("smart.power_cycle_count", "Power cycles"),
    ("smart.error_log_count", "Error log entries"),
    ("nvme.critical_warning", "Critical warning"),
    ("nvme.temperature_c", "Temperature"),
    ("nvme.available_spare_pct", "Available spare"),
    ("nvme.available_spare_threshold_pct", "Spare threshold"),
    ("nvme.percentage_used_pct", "Endurance used"),
    ("nvme.data_read_bytes", "Data read"),
    ("nvme.data_written_bytes", "Data written"),
    ("nvme.host_read_commands_count", "Read commands"),
    ("nvme.host_write_commands_count", "Write commands"),
    ("nvme.controller_busy_minutes", "Controller busy"),
    ("nvme.power_cycles_count", "Power cycles"),
    ("nvme.power_on_hours", "Power-on time"),
    ("nvme.unsafe_shutdowns_count", "Unsafe shutdowns"),
    ("nvme.media_errors_count", "Media errors"),
    ("nvme.error_log_entries_count", "Error log entries"),
    ("nvme.warning_temperature_minutes", "Above warning temp."),
    ("nvme.critical_temperature_minutes", "Above critical temp."),
    ("fs.uuid", "UUID"),
    ("fs.version", "Version"),
    ("fs.serial", "Serial number"),
    ("fs.flags", "Flags"),
    ("fs.block_bytes", "Block size"),
    ("fs.cluster_bytes", "Cluster size"),
    ("fs.inodes_count", "Inodes"),
    ("fs.inodes_free_count", "Free inodes"),
    ("fs.max_name_length", "Longest name"),
    ("fs.read_only", "Read-only"),
    ("fs.case_sensitive", "Case-sensitive"),
    ("fs.compression", "Compression"),
    ("fs.encryption", "Encryption"),
    ("fs.mount_options", "Mount options"),
    ("fs.options", "FS options"),
    ("fs.btrfs.subvolume", "Subvolume"),
    ("fs.btrfs.subvolume_id", "Subvolume id"),
    ("fs.btrfs.compression", "Compression"),
    ("fs.btrfs.csum_type", "Checksum"),
    ("fs.btrfs.node_bytes", "Node size"),
    ("fs.btrfs.sector_bytes", "Sector size"),
    ("fs.btrfs.generation", "Generation"),
    ("fs.btrfs.devices_count", "Devices"),
    ("fs.btrfs.data_profile", "Data profile"),
    ("fs.btrfs.metadata_profile", "Metadata profile"),
    ("fs.btrfs.system_profile", "System profile"),
    ("fs.ntfs.version_major", "Major version"),
    ("fs.ntfs.version_minor", "Minor version"),
    ("fs.ntfs.mft_bytes", "MFT size"),
    ("fs.ntfs.file_record_bytes", "File record"),
    ("fs.ntfs.sector_bytes", "Sector size"),
    ("fs.ext4.lifetime_written_bytes", "Written (lifetime)"),
    ("fs.ext4.errors_count", "Errors"),
    ("fs.ext4.first_error_at", "First error"),
    ("fs.ext4.last_error_at", "Last error"),
];

/// Section headings by prefix.
const GROUPS: &[(&str, &str)] = &[
    ("partition", "Partition"),
    ("disk", "Disk"),
    ("disk.mmc", "SD / eMMC card"),
    ("smart", "SMART"),
    ("nvme", "NVMe health"),
    ("fs", "Filesystem"),
    ("fs.btrfs", "btrfs"),
    ("fs.ntfs", "NTFS"),
    ("fs.ext4", "ext4"),
    ("device", "Device"),
    ("volume", "Volume"),
    ("x", "Custom"),
    ("other", "Other"),
];

/// Second-level prefixes that get a section of their own.
const SUBGROUPS: &[&str] = &["fs.btrfs", "fs.ntfs", "fs.ext4", "disk.mmc"];

/// The section of a key: `fs.btrfs.csum_type` → `fs.btrfs`, `smart.passed` → `smart`.
#[must_use]
pub fn group_of(key: &str) -> String {
    let mut parts = key.splitn(3, '.');
    let first = parts.next().unwrap_or(key);
    if let (Some(second), Some(_)) = (parts.next(), parts.next()) {
        let two = format!("{first}.{second}");
        if SUBGROUPS.contains(&two.as_str()) {
            return two;
        }
    }
    first.to_owned()
}

/// A group's heading; unknown prefixes title-cased (`zfs.pool` → "Zfs pool").
#[must_use]
pub fn group_title(group: &str) -> String {
    if let Some((_, t)) = GROUPS.iter().find(|(g, _)| *g == group) {
        return (*t).to_owned();
    }
    let words = group.replace(['.', '_'], " ");
    let mut chars = words.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn known_group(group: &str) -> bool {
    GROUPS.iter().any(|(g, _)| *g == group)
}

/// A SMART attribute key (`smart.005_reallocated_sector_ct.raw`) as (id, name, field).
#[must_use]
pub fn smart_attribute(key: &str) -> Option<(u32, String, String)> {
    let rest = key.strip_prefix("smart.")?;
    let (attr, field) = rest.rsplit_once('.')?;
    let digits = attr.get(..3)?;
    let id = digits
        .chars()
        .all(|c| c.is_ascii_digit())
        .then(|| digits.parse().ok())??;
    let name = attr[3..].trim_start_matches('_').replace('_', " ");
    Some((id, name, field.to_owned()))
}

/// Friendly label of a known key; the key itself for any other.
#[must_use]
pub fn label(key: &str) -> String {
    if let Some((_, l)) = LABELS.iter().find(|(k, _)| *k == key) {
        return (*l).to_owned();
    }
    if let Some(rest) = key.strip_prefix("fs.btrfs.device.")
        && let Some((id, counter)) = rest.split_once('.')
    {
        let counter = counter.trim_end_matches("_count").replace('_', " ");
        return format!("Device {id}: {counter}");
    }
    key.to_owned()
}

/// The value with its unit, from the key's suffix and the value's type.
#[must_use]
pub fn format_value(key: &str, v: &PropValue) -> String {
    match v {
        PropValue::Flag(b) => if *b { "yes" } else { "no" }.into(),
        PropValue::Text(t) => t.clone(),
        PropValue::Time(ns) => format::date(Some(*ns)),
        PropValue::Unknown => "(unknown type)".into(),
        PropValue::Float(f) => with_unit(key, &trim_float(*f)),
        PropValue::Int(i) => {
            if key == "fs.serial" {
                let hex = format!("{i:08X}");
                return format!("{}-{}", &hex[..hex.len() - 4], &hex[hex.len() - 4..]);
            }
            match u64::try_from(*i) {
                Ok(u) if key.ends_with("_bytes") => {
                    format!("{} ({} bytes)", format::size_u64(u), format::thousands(u))
                }
                Ok(u) => with_unit(key, &format::thousands(u)),
                Err(_) => with_unit(key, &i.to_string()),
            }
        }
    }
}

/// The property as the Agent reported it, `key=value` (no units, no formatting).
#[must_use]
pub fn raw_line(key: &str, v: &PropValue) -> String {
    let value = match v {
        PropValue::Flag(b) => b.to_string(),
        PropValue::Text(t) => t.clone(),
        PropValue::Int(i) | PropValue::Time(i) => i.to_string(),
        PropValue::Float(f) => f.to_string(),
        PropValue::Unknown => String::new(),
    };
    format!("{key}={value}")
}

/// `40.9`, `41` (no trailing `.0`).
fn trim_float(f: f64) -> String {
    let s = format!("{f:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn with_unit(key: &str, n: &str) -> String {
    let unit = [
        ("_c", " °C"),
        ("_hours", " h"),
        ("_minutes", " min"),
        ("_pct", " %"),
        ("_mbps", " Mbit/s"),
        ("_rpm", " rpm"),
    ]
    .iter()
    .find(|(s, _)| key.ends_with(s))
    .map_or("", |(_, u)| u);
    format!("{n}{unit}")
}

/// One SMART attribute as a table row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attr {
    pub id: u32,
    pub name: String,
    pub value: String,
    pub worst: String,
    pub threshold: String,
    pub raw: String,
    /// `failed` is set and not "no"/"never".
    pub failed: bool,
    /// Its properties as reported, one `key=value` per line.
    pub raw_lines: String,
}

/// One row of a section: the label, the shown value and the raw `key=value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub raw: String,
}

impl Row {
    fn new(key: &str, v: &PropValue) -> Self {
        Self {
            label: label(key),
            value: format_value(key, v),
            raw: raw_line(key, v),
        }
    }
}

/// One section of rows, plus the SMART attribute table in the SMART section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
    pub attrs: Vec<Attr>,
}

/// Every property except `skip`, in sections by prefix. SMART attributes become the SMART
/// section's attribute table. A single key under an unknown prefix goes to "Other".
#[must_use]
pub fn sections(props: &Properties, skip: &[&str]) -> Vec<Section> {
    let mut groups: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    let mut attrs: BTreeMap<u32, Attr> = BTreeMap::new();
    for (key, v) in props {
        if skip.contains(&key.as_str()) {
            continue;
        }
        if let Some((id, name, field)) = smart_attribute(key) {
            let a = attrs.entry(id).or_insert_with(|| Attr {
                id,
                name,
                ..Attr::default()
            });
            let text = format_value(key, v);
            if !a.raw_lines.is_empty() {
                a.raw_lines.push('\n');
            }
            a.raw_lines.push_str(&raw_line(key, v));
            match field.as_str() {
                "normalized" | "value" => a.value = text,
                "worst" => a.worst = text,
                "threshold" => a.threshold = text,
                "raw" => a.raw = text,
                "failed" => a.failed = !matches!(text.as_str(), "" | "no" | "never" | "-"),
                _ => {
                    groups
                        .entry("smart".into())
                        .or_default()
                        .push(Row::new(key, v));
                }
            }
            continue;
        }
        groups
            .entry(group_of(key))
            .or_default()
            .push(Row::new(key, v));
    }
    // Lone keys under unknown prefixes share one "Other" section.
    let lone: Vec<String> = groups
        .iter()
        .filter(|(g, r)| r.len() == 1 && !known_group(g))
        .map(|(g, _)| g.clone())
        .collect();
    for g in lone {
        if let Some(rows) = groups.remove(&g) {
            groups.entry("other".into()).or_default().extend(rows);
        }
    }
    let mut attrs: Vec<Attr> = attrs.into_values().collect();
    if !attrs.is_empty() {
        groups.entry("smart".into()).or_default();
    }
    // Sections in a fixed, natural order; unknown prefixes before "Other", alphabetically.
    let rank = |g: &str| match GROUPS.iter().position(|(k, _)| *k == g) {
        Some(i) if g == "other" => i + 1,
        Some(i) => i,
        None => GROUPS.len() - 1,
    };
    let mut out: Vec<(String, Vec<Row>)> = groups
        .into_iter()
        .filter(|(g, r)| !r.is_empty() || (g == "smart" && !attrs.is_empty()))
        .collect();
    out.sort_by(|a, b| rank(&a.0).cmp(&rank(&b.0)).then_with(|| a.0.cmp(&b.0)));
    out.into_iter()
        .map(|(g, rows)| Section {
            attrs: if g == "smart" {
                std::mem::take(&mut attrs)
            } else {
                Vec::new()
            },
            title: group_title(&g),
            rows,
        })
        .collect()
}

/// Typed accessors.
#[must_use]
pub fn num(p: &Properties, key: &str) -> Option<f64> {
    #[allow(clippy::cast_precision_loss, reason = "display only")]
    match p.get(key)? {
        PropValue::Int(i) => Some(*i as f64),
        PropValue::Float(f) => Some(*f),
        _ => None,
    }
}

#[must_use]
pub fn uint(p: &Properties, key: &str) -> Option<u64> {
    match p.get(key)? {
        PropValue::Int(i) => u64::try_from(*i).ok(),
        _ => None,
    }
}

#[must_use]
pub fn text<'a>(p: &'a Properties, key: &str) -> Option<&'a str> {
    match p.get(key)? {
        PropValue::Text(t) => Some(t),
        _ => None,
    }
}

#[must_use]
pub fn flag(p: &Properties, key: &str) -> Option<bool> {
    match p.get(key)? {
        PropValue::Flag(b) => Some(*b),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(pairs: &[(&str, PropValue)]) -> Properties {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect()
    }

    #[test]
    fn labels_units_and_unknown_keys() {
        assert_eq!(label("disk.temperature_c"), "Temperature");
        assert_eq!(label("x.example.thing"), "x.example.thing");
        assert_eq!(
            label("fs.btrfs.device.1.write_errors_count"),
            "Device 1: write errors"
        );
        assert_eq!(
            format_value("smart.temperature_c", &PropValue::Float(40.9)),
            "40.9 °C"
        );
        assert_eq!(
            format_value("partition.free_bytes", &PropValue::Int(2048)),
            "2.0 KB (2,048 bytes)"
        );
        assert_eq!(
            format_value("fs.serial", &PropValue::Int(0x1234_ABCD)),
            "1234-ABCD"
        );
        assert_eq!(
            format_value("x.example.code", &PropValue::Text("0042".into())),
            "0042"
        );
        assert_eq!(group_of("fs.btrfs.csum_type"), "fs.btrfs");
        assert_eq!(group_of("fs.uuid"), "fs");
    }

    #[test]
    fn sections_group_and_fold_smart_attributes() {
        let p = props(&[
            ("partition.total_bytes", PropValue::Int(10)),
            ("disk.model", PropValue::Text("M".into())),
            ("smart.passed", PropValue::Flag(true)),
            ("smart.005_reallocated_sector_ct.raw", PropValue::Int(0)),
            (
                "smart.005_reallocated_sector_ct.normalized",
                PropValue::Int(100),
            ),
            ("x.example.thing", PropValue::Int(1)),
        ]);
        let s = sections(&p, &["partition.total_bytes"]);
        let titles: Vec<&str> = s.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Disk", "SMART", "Custom"]);
        assert_eq!(
            s[1].rows,
            [Row {
                label: "SMART passed".into(),
                value: "yes".into(),
                raw: "smart.passed=true".into(),
            }]
        );
        assert_eq!(
            s[1].attrs,
            [Attr {
                id: 5,
                name: "reallocated sector ct".into(),
                value: "100".into(),
                raw: "0".into(),
                raw_lines: "smart.005_reallocated_sector_ct.normalized=100\n\
                            smart.005_reallocated_sector_ct.raw=0"
                    .into(),
                ..Attr::default()
            }]
        );
        assert_eq!(s[2].rows[0].label, "x.example.thing");
    }

    #[test]
    fn lone_unknown_keys_go_to_other() {
        let p = props(&[
            ("zfs_pool.name", PropValue::Text("tank".into())),
            ("zfs_pool.health", PropValue::Text("ONLINE".into())),
            ("foo.bar", PropValue::Int(1)),
            ("volume.display_name", PropValue::Text("Data".into())),
        ]);
        let s = sections(&p, &[]);
        let titles: Vec<&str> = s.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Volume", "Zfs pool", "Other"]);
        assert_eq!(s[2].rows[0].raw, "foo.bar=1");
        assert_eq!(group_title("fs.ntfs"), "NTFS");
    }
}
