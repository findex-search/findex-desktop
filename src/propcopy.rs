//! Copying from the Properties dialog: a row as "Key: Value", its value, its raw `key=value`,
//! or the whole open tab. Rows come from the dialog's own model, so what is copied is what is
//! shown.

use slint::Model as _;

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
}
