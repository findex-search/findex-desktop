//! The Locations pane: Devices and their Index Roots in the sidebar, like the Everything app's
//! folder list. Picking one narrows the search with `device:` and `location:`.

use crate::api::SourceDevice;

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

/// Device names with their Index Roots.
pub type Tree = Vec<(String, Vec<String>)>;

/// Devices with their Index Roots (hidden Volumes left out), sorted by name.
pub fn location_tree(devices: &[SourceDevice]) -> Tree {
    let mut tree: Tree = devices
        .iter()
        .map(|d| {
            let mut roots: Vec<String> = d
                .volumes
                .iter()
                .filter(|v| !v.hidden)
                .flat_map(|v| {
                    if v.index_roots.is_empty() {
                        vec![v.mount_point.clone()]
                    } else {
                        v.index_roots.clone()
                    }
                })
                .filter(|r| !r.is_empty())
                .map(|r| plain_root(&r))
                .collect();
            roots.sort();
            roots.dedup();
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
}
