//! Display helpers.

const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

/// "1.5 MB" (1024 steps); empty for unknown.
#[must_use]
pub fn size(bytes: Option<i64>) -> String {
    let Some(b) = bytes.and_then(|b| u64::try_from(b).ok()) else {
        return String::new();
    };
    size_u64(b)
}

#[must_use]
pub fn size_u64(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss, reason = "display only")]
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 || v >= 100.0 {
        format!("{v:.0} {}", UNITS[unit])
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

/// Local date and time from Unix ns; empty for unknown.
#[must_use]
pub fn date(ns: Option<i64>) -> String {
    ns.and_then(|ns| chrono::DateTime::from_timestamp(ns.div_euclid(1_000_000_000), 0))
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// "12 items (1 folder, 11 files) of 3,000".
#[must_use]
pub fn counts(m: crate::api::Counts, total_indexed: u64, query: &str) -> String {
    let files = m.items.saturating_sub(m.folders);
    let mut s = format!(
        "{} item{} ({} folder{}, {} file{})",
        thousands(m.items),
        if m.items == 1 { "" } else { "s" },
        thousands(m.folders),
        if m.folders == 1 { "" } else { "s" },
        thousands(files),
        if files == 1 { "" } else { "s" },
    );
    if !query.is_empty() {
        s.push_str(" of ");
        s.push_str(&thousands(total_indexed));
    }
    s
}

#[must_use]
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(size(Some(512)), "512 B");
        assert_eq!(size(Some(1536)), "1.5 KB");
        assert_eq!(size(None), "");
        assert_eq!(thousands(3_097_849), "3,097,849");
        assert_eq!(
            counts(
                crate::api::Counts {
                    items: 12,
                    folders: 1,
                    size: 0
                },
                3000,
                "x"
            ),
            "12 items (1 folder, 11 files) of 3,000"
        );
        assert_eq!(
            counts(
                crate::api::Counts {
                    items: 1,
                    folders: 0,
                    size: 0
                },
                9,
                ""
            ),
            "1 item (0 folders, 1 file)"
        );
    }
}
