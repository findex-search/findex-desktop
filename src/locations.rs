//! The Locations pane: Devices and their Index Roots in the sidebar, like the Everything app's
//! folder list. Picking one narrows the search with `device:` and `location:`.

use crate::api::SourceDevice;
use crate::volprops;

/// A Query fragment, quoted when it holds spaces or quotes (`""` escapes a quote).
fn quoted(s: &str) -> String {
    if s.chars().any(|c| c.is_whitespace() || c == '"') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// An Index Root without the Windows `\\?\` prefix and trailing separators (`C:\` and `/` stay).
pub fn plain_root(root: &str) -> String {
    let p = root.strip_prefix(r"\\?\").unwrap_or(root);
    let b = p.as_bytes();
    let drive_root = b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    if drive_root || p == "/" {
        p.to_owned()
    } else {
        p.trim_end_matches(['\\', '/']).to_owned()
    }
}

/// The Query that limits results to `device`, and to `root` on it when given.
pub fn location_query(device: &str, root: Option<&str>) -> String {
    let d = format!("device:{}", quoted(device));
    match root {
        None => d,
        Some(r) => format!("{d} location:{}", quoted(&plain_root(r))),
    }
}

/// An Index Root in the Locations pane: its plain path (what `location:` uses) and the
/// Agent's `volume.display_name` for it, when the root is a whole Volume that has one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Root {
    pub path: String,
    pub name: Option<String>,
}

impl Root {
    /// What the sidebar shows: the display name, else the path.
    #[must_use]
    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.path)
    }
}

/// Device names with their Index Roots.
pub type Tree = Vec<(String, Vec<Root>)>;

/// Devices with their Index Roots (hidden Volumes left out), sorted by name.
pub fn location_tree(devices: &[SourceDevice]) -> Tree {
    let mut tree: Tree = devices
        .iter()
        .map(|d| {
            let mut roots: Vec<Root> = d
                .volumes
                .iter()
                .filter(|v| !v.hidden)
                .flat_map(|v| {
                    let paths = if v.index_roots.is_empty() {
                        vec![v.mount_point.clone()]
                    } else {
                        v.index_roots.clone()
                    };
                    // A display name labels the whole Volume, so only a lone root takes it.
                    let name = (paths.len() == 1)
                        .then(|| volprops::text(&v.properties, "volume.display_name"))
                        .flatten()
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_owned);
                    paths
                        .into_iter()
                        .filter(|r| !r.is_empty())
                        .map(move |r| Root {
                            path: plain_root(&r),
                            name: name.clone(),
                        })
                })
                .collect();
            roots.sort_by(|a, b| a.path.cmp(&b.path));
            roots.dedup_by(|a, b| a.path == b.path);
            (d.name.clone(), roots)
        })
        .collect();
    tree.sort_by(|a, b| a.0.cmp(&b.0));
    tree
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_and_queries() {
        assert_eq!(plain_root(r"\\?\C:\"), r"C:\");
        assert_eq!(plain_root(r"\\?\D:\Games\"), r"D:\Games");
        assert_eq!(plain_root("/mnt/disk1/"), "/mnt/disk1");
        assert_eq!(plain_root("/"), "/");
        assert_eq!(location_query("pc", None), "device:pc");
        assert_eq!(
            location_query("my nas", Some("/mnt/disk 1")),
            "device:\"my nas\" location:\"/mnt/disk 1\""
        );
    }

    #[test]
    fn display_names_label_whole_volume_roots() {
        use crate::api::{PropValue, SourceVolume};
        let vol = |roots: &[&str], name: Option<&str>| SourceVolume {
            mount_point: r"G:\".into(),
            index_roots: roots.iter().map(|r| (*r).to_owned()).collect(),
            properties: name
                .map(|n| ("volume.display_name".to_owned(), PropValue::Text(n.into())))
                .into_iter()
                .collect(),
            ..SourceVolume::default()
        };
        let device = SourceDevice {
            name: "pc".into(),
            volumes: vec![
                vol(&[r"\\?\G:\"], Some("Data (G:)")),
                vol(&[r"H:\a", r"H:\b"], Some("Media (H:)")),
                vol(&[r"I:\"], None),
            ],
            ..SourceDevice::default()
        };
        let tree = location_tree(&[device]);
        let labels: Vec<(&str, &str)> = tree[0]
            .1
            .iter()
            .map(|r| (r.path.as_str(), r.label()))
            .collect();
        assert_eq!(
            labels,
            [
                (r"G:\", "Data (G:)"),
                (r"H:\a", r"H:\a"),
                (r"H:\b", r"H:\b"),
                (r"I:\", r"I:\")
            ]
        );
    }
}
