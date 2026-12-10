//! Bookmarks and user-defined Filters, like the Everything app's. Stored on the Server per User
//! (`/api/v1/prefs/{key}`), so the Web UI and this app share them.

use serde::{Deserialize, Serialize};

/// A saved search: the typed Query plus the sidebar Filter and Location it ran with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    pub name: String,
    pub query: String,
    pub filter: String,
    pub location: String,
}

/// A user-defined Filter: a name and the Query fragment it prepends.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserFilter {
    pub name: String,
    pub search: String,
}

/// Keeps the well-formed items of a stored JSON array (other clients write it too).
fn parse<T: serde::de::DeserializeOwned>(v: serde_json::Value, ok: impl Fn(&T) -> bool) -> Vec<T> {
    match v {
        serde_json::Value::Array(items) => items
            .into_iter()
            .filter_map(|i| serde_json::from_value(i).ok())
            .filter(|i| ok(i))
            .collect(),
        _ => Vec::new(),
    }
}

pub fn parse_bookmarks(v: serde_json::Value) -> Vec<Bookmark> {
    parse(v, |b: &Bookmark| !b.name.is_empty())
}

pub fn parse_filters(v: serde_json::Value) -> Vec<UserFilter> {
    parse(v, |f: &UserFilter| {
        !f.name.is_empty() && !f.search.is_empty()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_well_formed_items() {
        let b = parse_bookmarks(serde_json::json!([
            {"name": "Photos", "query": "pic:", "location": "device:nas"},
            {"query": "x"},
            3
        ]));
        assert_eq!(
            b,
            vec![Bookmark {
                name: "Photos".into(),
                query: "pic:".into(),
                filter: String::new(),
                location: "device:nas".into(),
            }]
        );
        let f = parse_filters(serde_json::json!([{"name": "Design", "search": ""}]));
        assert_eq!(f, vec![]);
        assert_eq!(parse_filters(serde_json::json!({})), vec![]);
    }
}
