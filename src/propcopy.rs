//! Copying from the Properties dialog: a row as "Key: Value", its value, its raw `key=value`,
//! or the whole open tab. Rows come from the dialog's own model, so what is copied is what is
//! shown. "Copy properties" on a Location copies every tab of every Volume behind it.

use std::collections::BTreeMap;

use slint::Model as _;

use crate::api::{SourceDevice, SourceVolume, Sources};
use crate::app::App;
use crate::{Kv, PropTab, SmartAttr, VolumeCard};

/// Which table of the open tab a row is in.
const GENERAL: i32 = 0;
const ROWS: i32 = 1;
const ATTRS: i32 = 2;

/// The SMART table's header, tab-separated.
const ATTR_HEADER: &str = "ID\tAttribute\tValue\tWorst\tThreshold\tRaw";

fn line(r: &Kv) -> String {
    format!("{}: {}", r.key, r.value)
}

fn attr_line(a: &SmartAttr) -> String {
    format!(
        "{} {}: value {}, worst {}, threshold {}, raw {}",
        a.id, a.name, a.value, a.worst, a.threshold, a.raw
    )
}

fn attr_tsv(a: &SmartAttr) -> String {
    [&a.id, &a.name, &a.value, &a.worst, &a.threshold, &a.raw]
        .map(|s| s.replace(['\t', '\n'], " "))
        .join("\t")
}

fn lines(rows: &[Kv]) -> String {
    rows.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// The whole tab: "Key: Value" lines, then the SMART table as tab-separated columns.
fn tab_text(general: &[Kv], tab: Option<&PropTab>) -> String {
    let Some(t) = tab else {
        return lines(general);
    };
    let rows: Vec<Kv> = t.rows.iter().collect();
    let attrs: Vec<SmartAttr> = t.attrs.iter().collect();
    let mut parts = Vec::new();
    if !rows.is_empty() {
        parts.push(lines(&rows));
    }
    if !attrs.is_empty() {
        let table: Vec<String> = std::iter::once(ATTR_HEADER.to_owned())
            .chain(attrs.iter().map(attr_tsv))
            .collect();
        parts.push(table.join("\n"));
    }
    parts.join("\n\n")
}

/// A group's header line.
fn header(title: &str) -> String {
    format!("[{title}]")
}

/// Every tab of a Volume page, General first, each under its header line.
fn card_text(card: &VolumeCard) -> String {
    let general: Vec<Kv> = card.general.iter().collect();
    std::iter::once(format!("{}\n{}", header("General"), lines(&general)))
        .chain(
            card.tabs
                .iter()
                .map(|t| format!("{}\n{}", header(&t.title), tab_text(&[], Some(&t)))),
        )
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// A Volume as reported: its typed fields as `findex.*` lines, then its Volume Properties as
/// sorted `key=value` lines.
fn raw_text(d: &SourceDevice, v: &SourceVolume) -> String {
    let opt = |n: Option<i64>| n.map(|n| n.to_string()).unwrap_or_default();
    let mut out = vec![
        format!("findex.device={}", d.name),
        format!("findex.owner={}", d.owner),
        format!("findex.device_state={}", d.state),
        format!("findex.last_seen_ns={}", opt(d.last_seen_ns)),
        format!("findex.volume_id={}", v.volume_id),
        format!("findex.mount_point={}", v.mount_point),
        format!("findex.index_roots={}", v.index_roots.join(";")),
        format!(
            "findex.filesystem={}",
            v.filesystem.as_deref().unwrap_or("")
        ),
        format!("findex.items={}", v.items),
        format!("findex.folders={}", v.folders),
        format!("findex.size={}", v.size),
        format!("findex.hidden={}", v.hidden),
        format!(
            "findex.last_synced_ns={}",
            opt(v.last_synced_ns.or(d.last_synced_ns))
        ),
    ];
    // `Properties` is a `BTreeMap`: already sorted by key.
    out.extend(
        v.properties
            .iter()
            .map(|(k, val)| crate::volprops::raw_line(k, val)),
    );
    out.join("\n")
}

/// "Copy properties" (`raw` false) or "Copy raw properties" on a Location: every Volume in
/// `shown` (the Sources behind it). With `headed`, each Volume gets a separator heading
/// ("== Data (D:) on laptop ==").
#[must_use]
pub fn location_text(shown: &Sources, raw: bool, headed: bool) -> String {
    let cards = crate::sources::cards(shown, &BTreeMap::new());
    let mut parts = Vec::new();
    for (d, dc) in shown.devices.iter().zip(&cards) {
        for (v, card) in d.volumes.iter().zip(dc.volumes.iter()) {
            let body = if raw {
                raw_text(d, v)
            } else {
                card_text(&card)
            };
            parts.push(if headed {
                format!("== {} on {} ==\n{body}", card.title, d.name)
            } else {
                body
            });
        }
    }
    parts.join("\n\n")
}

/// The text for `kind` ("line", "value", "raw", "all") on `row` of `table` in tab `tab` of
/// `card`, with what it is for the status line; `None` when there is nothing to copy.
pub fn text(
    card: &VolumeCard,
    tab: i32,
    kind: &str,
    table: i32,
    row: i32,
) -> Option<(String, &'static str)> {
    let open = usize::try_from(tab - 1)
        .ok()
        .and_then(|i| card.tabs.row_data(i));
    if kind == "all" {
        let general: Vec<Kv> = card.general.iter().collect();
        return Some((tab_text(&general, open.as_ref()), "Properties"));
    }
    let row = usize::try_from(row).ok()?;
    if table == ATTRS {
        let a = open?.attrs.row_data(row)?;
        return match kind {
            "value" => Some((a.raw.to_string(), "Value")),
            "raw" => Some((a.raw_lines.to_string(), "Raw property")),
            _ => Some((attr_line(&a), "Property")),
        };
    }
    let r = match table {
        GENERAL => card.general.row_data(row)?,
        ROWS => open?.rows.row_data(row)?,
        _ => return None,
    };
    match kind {
        "value" => Some((r.value.to_string(), "Value")),
        "raw" => (!r.raw.is_empty()).then(|| (r.raw.to_string(), "Raw property")),
        _ => Some((line(&r), "Property")),
    }
}

impl App {
    /// "Copy properties" (`raw` false) or "Copy raw properties" on a Location item: loads the
    /// Sources behind it, then copies.
    pub fn copy_location(&mut self, index: i32, raw: bool) {
        let Some(s) = &self.session else { return };
        let Some(scope) = s.side.scope(index) else {
            return;
        };
        let api = s.api.clone();
        std::thread::spawn(move || {
            let r = api.sources().map_err(|e| format!("{e:#}"));
            crate::app::post(crate::app::Msg::CopyLocation(scope, raw, r));
        });
    }

    /// The Sources for a "Copy properties" arrived.
    pub fn location_copied(
        &mut self,
        scope: &crate::sidebar::Scope,
        raw: bool,
        r: Result<Sources, String>,
    ) {
        match r {
            Ok(data) => {
                let shown = crate::sources::filter(&data, scope);
                let headed = !matches!(scope, crate::sidebar::Scope::Root(..));
                let what = if raw { "Raw properties" } else { "Properties" };
                self.copy(location_text(&shown, raw, headed), what);
            }
            Err(e) => self.message(format!("Can't load the properties: {e}")),
        }
    }

    /// "Copy …" on a row of the open Volume page.
    pub fn copy_property(&mut self, kind: &str, table: i32, row: i32) {
        let w = &self.props_ui;
        let card = usize::try_from(w.get_device_index())
            .ok()
            .and_then(|d| w.get_devices().row_data(d))
            .zip(usize::try_from(w.get_volume_index()).ok())
            .and_then(|(d, v)| d.volumes.row_data(v));
        let Some(card) = card else { return };
        if let Some((text, what)) = text(&card, w.get_tab(), kind, table, row) {
            self.copy(text, what);
        }
    }
}

#[cfg(test)]
mod tests {
    use slint::{ModelRc, VecModel};

    use super::*;
    use crate::api::PropValue;

    fn kv(key: &str, value: &str, raw: &str) -> Kv {
        Kv {
            key: key.into(),
            value: value.into(),
            raw: raw.into(),
        }
    }

    fn card() -> VolumeCard {
        let attr = SmartAttr {
            id: "5".into(),
            name: "reallocated sector ct".into(),
            value: "100".into(),
            worst: "100".into(),
            threshold: "10".into(),
            raw: "0".into(),
            failed: false,
            raw_lines: "smart.005_reallocated_sector_ct.raw=0".into(),
        };
        let smart = PropTab {
            title: "SMART".into(),
            rows: ModelRc::new(VecModel::from(vec![kv(
                "SMART passed",
                "Yes",
                "smart.passed=true",
            )])),
            attrs: ModelRc::new(VecModel::from(vec![attr])),
        };
        VolumeCard {
            general: ModelRc::new(VecModel::from(vec![
                kv("Type", "Fixed disk", ""),
                kv("Temperature", "42 °C", "disk.temperature_c=42"),
            ])),
            tabs: ModelRc::new(VecModel::from(vec![smart])),
            ..VolumeCard::default()
        }
    }

    fn t(tab: i32, kind: &str, table: i32, row: i32) -> Option<String> {
        text(&card(), tab, kind, table, row).map(|(s, _)| s)
    }

    #[test]
    fn rows_copy_as_shown_or_raw() {
        assert_eq!(
            t(0, "line", GENERAL, 1).as_deref(),
            Some("Temperature: 42 °C")
        );
        assert_eq!(t(0, "value", GENERAL, 1).as_deref(), Some("42 °C"));
        assert_eq!(
            t(0, "raw", GENERAL, 1).as_deref(),
            Some("disk.temperature_c=42")
        );
        assert_eq!(t(0, "raw", GENERAL, 0), None);
        assert_eq!(t(1, "raw", ROWS, 0).as_deref(), Some("smart.passed=true"));
        assert_eq!(
            t(1, "raw", ATTRS, 0).as_deref(),
            Some("smart.005_reallocated_sector_ct.raw=0")
        );
        assert_eq!(t(1, "line", ATTRS, 7), None);
    }

    #[test]
    fn all_copies_the_open_tab() {
        assert_eq!(
            t(0, "all", GENERAL, 0).as_deref(),
            Some("Type: Fixed disk\nTemperature: 42 °C")
        );
        assert_eq!(
            t(1, "all", ATTRS, 0).as_deref(),
            Some(
                "SMART passed: Yes\n\nID\tAttribute\tValue\tWorst\tThreshold\tRaw\n\
                 5\treallocated sector ct\t100\t100\t10\t0"
            )
        );
    }

    fn sources() -> Sources {
        let props: crate::api::Properties = [
            ("partition.label", PropValue::Text("Data".into())),
            ("disk.temperature_c", PropValue::Float(42.0)),
            ("smart.passed", PropValue::Flag(true)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        let vol = |id, mount: &str| SourceVolume {
            volume_id: id,
            mount_point: mount.into(),
            filesystem: Some("NTFS".into()),
            items: 10,
            properties: props.clone(),
            ..SourceVolume::default()
        };
        Sources {
            admin: false,
            devices: vec![SourceDevice {
                name: "laptop".into(),
                owner: "alex".into(),
                state: "online".into(),
                volumes: vec![vol(1, r"C:\"), vol(2, r"D:\")],
                ..SourceDevice::default()
            }],
        }
    }

    #[test]
    fn location_copies_every_tab_of_every_volume() {
        let text = location_text(&sources(), false, true);
        assert!(text.starts_with("== Data (C:\\) on laptop ==\n[General]\nType: "));
        assert!(text.contains("\n\n== Data (D:\\) on laptop ==\n[General]\n"));
        assert!(text.contains("Temperature: 42"));
        assert!(text.contains("\n\n[SMART]\n"));
        assert_eq!(text.matches("[General]").count(), 2);
        let one = location_text(&sources(), false, false);
        assert!(one.starts_with("[General]\n"));
        assert!(!one.contains("=="));
    }

    #[test]
    fn location_raw_is_typed_fields_then_sorted_properties() {
        let text = location_text(&sources(), true, true);
        let first: Vec<&str> = text
            .split("\n\n")
            .next()
            .unwrap_or_default()
            .lines()
            .collect();
        assert_eq!(first[0], "== Data (C:\\) on laptop ==");
        assert_eq!(first[1], "findex.device=laptop");
        assert!(first.contains(&"findex.mount_point=C:\\"));
        assert!(first.contains(&"findex.filesystem=NTFS"));
        let props: Vec<&str> = first
            .iter()
            .copied()
            .filter(|l| !l.starts_with("findex.") && !l.starts_with("=="))
            .collect();
        assert_eq!(
            props,
            [
                "disk.temperature_c=42",
                "partition.label=Data",
                "smart.passed=true"
            ]
        );
    }
}
