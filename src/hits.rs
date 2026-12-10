//! The Results as a Slint model. Rows are formatted only when a view asks for them (only the rows
//! on screen), and new pages are appended without rebuilding what is already shown.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use slint::{Image, Model, ModelNotify, ModelTracker, SharedString};

use crate::Row;
use crate::api::Hit;
use crate::columns::Col;

/// Thumbnails kept; about 256 KB each at 256 px.
const CAP: usize = 600;

type Key = Vec<i64>;

#[derive(Default)]
pub struct Hits {
    rows: RefCell<Vec<Hit>>,
    images: RefCell<HashMap<Key, Image>>,
    order: RefCell<VecDeque<Key>>,
    notify: ModelNotify,
}

impl Hits {
    /// A new search: the old rows go.
    pub fn replace(&self, hits: Vec<Hit>) {
        *self.rows.borrow_mut() = hits;
        self.notify.reset();
    }

    /// The next page of the same search.
    pub fn extend(&self, more: Vec<Hit>) {
        let start = self.len();
        let n = more.len();
        self.rows.borrow_mut().extend(more);
        if n > 0 {
            self.notify.row_added(start, n);
        }
    }

    pub fn clear(&self) {
        self.replace(Vec::new());
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.borrow().len()
    }

    #[must_use]
    pub fn get(&self, i: usize) -> Option<Hit> {
        self.rows.borrow().get(i).cloned()
    }

    /// The Results in `first..=last` (clamped).
    #[must_use]
    pub fn range(&self, first: usize, last: usize) -> Vec<Hit> {
        let hits = self.rows.borrow();
        let end = last.saturating_add(1).min(hits.len());
        hits.get(first.min(end)..end)
            .map(<[Hit]>::to_vec)
            .unwrap_or_default()
    }

    #[must_use]
    pub fn has_image(&self, key: &[i64]) -> bool {
        self.images.borrow().contains_key(key)
    }

    /// Stores a thumbnail and refreshes the rows in `near` that show it.
    pub fn set_image(&self, key: &[i64], image: Image, near: (usize, usize)) {
        {
            let mut images = self.images.borrow_mut();
            let mut order = self.order.borrow_mut();
            if images.insert(key.to_vec(), image).is_none() {
                order.push_back(key.to_vec());
            }
            while order.len() > CAP {
                if let Some(old) = order.pop_front() {
                    images.remove(&old);
                }
            }
        }
        let changed: Vec<usize> = {
            let hits = self.rows.borrow();
            let end = near.1.saturating_add(1).min(hits.len());
            (near.0.min(end)..end)
                .filter(|&i| hits[i].id == key)
                .collect()
        };
        for i in changed {
            self.notify.row_changed(i);
        }
    }

    fn row(&self, h: &Hit) -> Row {
        let image = self.images.borrow().get(&h.id).cloned();
        Row {
            name: h.name.as_str().into(),
            path: h.parent_path.as_str().into(),
            device: h.device.as_str().into(),
            size: Col::Size.text(h).into(),
            ext: Col::Extension.text(h).into(),
            kind: Col::Type.text(h).into(),
            date: Col::DateModified.text(h).into(),
            folder: h.folder,
            online: h.online(),
            picture: crate::thumbs::has_thumbnail(h),
            has_thumb: image.is_some(),
            thumb: image.unwrap_or_default(),
        }
    }
}

impl Model for Hits {
    type Data = Row;

    fn row_count(&self) -> usize {
        self.len()
    }

    fn row_data(&self, row: usize) -> Option<Row> {
        let hits = self.rows.borrow();
        hits.get(row).map(|h| self.row(h))
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

/// Text for the status bar about one Result: device, path, size, date, volume path.
#[must_use]
pub fn describe(h: &Hit) -> SharedString {
    [
        h.device.clone(),
        h.path(),
        Col::Size.text(h),
        Col::DateModified.text(h),
        h.volume_path().unwrap_or_default(),
    ]
    .into_iter()
    .filter(|p| !p.is_empty())
    .collect::<Vec<_>>()
    .join("  ·  ")
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(name: &str) -> Hit {
        Hit {
            id: vec![1, 2, name.len().try_into().unwrap_or(0)],
            name: name.into(),
            parent_path: "/srv".into(),
            device: "nas".into(),
            folder: false,
            size: Some(2048),
            date_modified_ns: None,
            availability: "online".into(),
            volume_parent_path: None,
        }
    }

    #[test]
    fn appends_and_formats_lazily() {
        let m = Hits::default();
        m.replace(vec![hit("a.jpg")]);
        m.extend(vec![hit("bb.txt"), hit("ccc")]);
        assert_eq!(m.row_count(), 3);
        let r = m.row_data(1).expect("row 1");
        assert_eq!(r.name, "bb.txt");
        assert_eq!(r.size, "2.0 KB");
        assert_eq!(r.kind, "TXT file");
        assert!(m.row_data(0).expect("row 0").picture);
        assert_eq!(m.range(1, 99).len(), 2);
        assert_eq!(m.range(5, 9).len(), 0);
        assert_eq!(describe(&hit("a")), "nas  ·  /srv/a  ·  2.0 KB");
    }
}
