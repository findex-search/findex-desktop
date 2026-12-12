//! Human labels for Volume Property keys and values. The tables live in `property-labels.json`,
//! shared with the Web UI (keep both copies identical). Keys without an explicit label get a
//! generic one: group prefix dropped, unit suffix stripped, `_`/`.` as spaces, sentence case.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use serde::Deserialize;

use crate::volprops::group_of;

#[derive(Debug, Default, Deserialize)]
struct Table {
    labels: BTreeMap<String, String>,
    btrfs_device: BTreeMap<String, String>,
    smart_names: BTreeMap<String, String>,
    acronyms: BTreeMap<String, String>,
    enum_keys: BTreeSet<String>,
    free_text: BTreeSet<String>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    // The file is embedded and checked by the tests; an empty table only means generic labels.
    serde_json::from_str(include_str!("property-labels.json")).unwrap_or_default()
});

/// Unit suffixes, stripped from generic labels (the value carries the unit).
const UNIT_SUFFIXES: &[&str] = &[
    "_bytes", "_c", "_pct", "_hours", "_minutes", "_count", "_at", "_mbps", "_rpm", "_w",
];

/// Words as shown: acronyms in their usual case, others lowercase.
fn word(w: &str) -> String {
    TABLE
        .acronyms
        .get(&w.to_ascii_lowercase())
        .cloned()
        .unwrap_or_else(|| w.to_owned())
}

/// `fully_decrypted` → "Fully decrypted", `xts_aes_128` → "XTS AES 128".
#[must_use]
pub fn sentence(s: &str) -> String {
    let words: Vec<String> = s
        .split(['_', '.', ' '])
        .filter(|w| !w.is_empty())
        .map(word)
        .collect();
    let joined = words.join(" ");
    let mut chars = joined.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// `min_w_e_cycle` → "Min W E Cycle" (for SMART names missing from the table).
fn title(s: &str) -> String {
    s.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let w = word(w);
            let mut c = w.chars();
            c.next()
                .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A SMART attribute's name as smartctl reports it (`reallocated_sector_ct`), properly cased.
#[must_use]
pub fn smart_name(name: &str) -> String {
    TABLE
        .smart_names
        .get(name)
        .cloned()
        .unwrap_or_else(|| title(name))
}

/// The generic label: group prefix dropped, unit suffix stripped, sentence case.
fn generic(key: &str) -> Option<String> {
    let group = group_of(key);
    let mut rest = key
        .strip_prefix(group.as_str())
        .and_then(|r| r.strip_prefix('.'))
        .unwrap_or(key);
    if let Some(s) = UNIT_SUFFIXES
        .iter()
        .find_map(|s| rest.strip_suffix(s).filter(|r| !r.is_empty()))
    {
        rest = s;
    }
    let out = sentence(rest);
    (!out.is_empty()).then_some(out)
}

/// The label of a key: explicit, by pattern, or generic; the key itself only if all fail.
#[must_use]
pub fn label(key: &str) -> String {
    if let Some(l) = TABLE.labels.get(key) {
        return l.clone();
    }
    if let Some(rest) = key.strip_prefix("fs.btrfs.device.")
        && let Some((id, field)) = rest.split_once('.')
    {
        let what = TABLE
            .btrfs_device
            .get(field)
            .cloned()
            .unwrap_or_else(|| sentence(field.trim_end_matches("_count")).to_lowercase());
        return format!("Device {id}: {what}");
    }
    if let Some(n) = key
        .strip_prefix("nvme.temperature_sensor_")
        .and_then(|r| r.strip_suffix("_c"))
    {
        return format!("Temperature sensor {n}");
    }
    generic(key).unwrap_or_else(|| key.to_owned())
}

/// A text value as shown: enum-like `snake_case` values sentence-cased, anything else as is.
#[must_use]
pub fn text_value(key: &str, t: &str) -> String {
    let last = key.rsplit('.').next().unwrap_or(key);
    let snake = t.contains('_')
        && t.starts_with(|c: char| c.is_ascii_lowercase())
        && t.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    let enum_like = TABLE.enum_keys.contains(key)
        && t.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if enum_like || (snake && !TABLE.free_text.contains(last)) {
        sentence(t)
    } else {
        t.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_parses() {
        let t: Table = serde_json::from_str(include_str!("property-labels.json")).expect("json");
        assert!(t.labels.len() > 100);
    }

    #[test]
    fn labels_patterns_and_generic() {
        assert_eq!(label("partition.bitlocker.conversion"), "Conversion status");
        assert_eq!(label("nvme.temperature_sensor_2_c"), "Temperature sensor 2");
        assert_eq!(label("x.example.health_note"), "Example health note");
        assert_eq!(label("zfs.pool.read_errors_count"), "Pool read errors");
        assert_eq!(label("disk.new_thing_id"), "New thing ID");
        assert_eq!(label("fs.btrfs.device.3.size_bytes"), "Device 3: size");
        assert_eq!(
            label("fs.btrfs.device.3.odd_errors_count"),
            "Device 3: odd errors"
        );
        assert_eq!(
            smart_name("reallocated_sector_ct"),
            "Reallocated Sectors Count"
        );
        assert_eq!(smart_name("some_new_attr"), "Some New Attr");
    }

    #[test]
    fn values() {
        let k = "partition.bitlocker.conversion";
        assert_eq!(text_value(k, "fully_decrypted"), "Fully decrypted");
        assert_eq!(
            text_value("partition.bitlocker.method", "xts_aes_128"),
            "XTS AES 128"
        );
        assert_eq!(text_value("partition.bitlocker.volume_type", "os"), "OS");
        assert_eq!(text_value("disk.bus", "nvme"), "NVMe");
        assert_eq!(text_value("partition.name", "basic_data"), "basic_data");
        assert_eq!(text_value("fs.btrfs.data_profile", "raid1"), "raid1");
    }

    #[test]
    fn every_known_key_has_a_label() {
        let keys = include_str!("../tests/fixtures/property-keys.txt");
        let mut missing = Vec::new();
        for key in keys.lines().filter(|k| !k.is_empty()) {
            let l = label(key);
            assert_ne!(l, key, "raw label for {key}");
            assert!(!l.contains('_'), "{key} → {l}");
            if let Some((_, name, _)) = crate::volprops::smart_attribute(key) {
                assert!(!name.contains('_'), "{key} → {name}");
                continue;
            }
            let patterned =
                key.starts_with("fs.btrfs.device.") || key.starts_with("nvme.temperature_sensor_");
            if !patterned && !TABLE.labels.contains_key(key) {
                missing.push(key);
            }
        }
        assert!(missing.is_empty(), "no explicit label: {missing:?}");
    }
}
