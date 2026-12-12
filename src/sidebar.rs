//! The sidebar: built-in and user Filters, Locations (Devices and their Index Roots) and
//! Bookmarks, plus the dialog that names a new or edited Filter or Bookmark. User Filters and
//! Bookmarks live on the Server (`/api/v1/prefs/{key}`), shared with the Web UI.

use slint::{ModelRc, VecModel};

use crate::api::Api;
use crate::locations::{Root, Tree, location_query};
use crate::prefs::{Bookmark, UserFilter};
use crate::{MainWindow, SideItem};

/// Quick Filters, like the Everything app's (macros of findex Query Syntax).
pub const FILTERS: &[(&str, &str)] = &[
    ("Everything", ""),
    ("Audio", "audio:"),
    ("Compressed", "zip:"),
    ("Document", "doc:"),
    ("Executable", "exe:"),
    ("Folder", "folder:"),
    ("Image", "image:"),
    ("Video", "video:"),
];

/// Item kinds, as in `ui/sidebar.slint`.
const BUILTIN: i32 = 0;
const USER_FILTER: i32 = 1;
const LOCATION: i32 = 2;
const BOOKMARK: i32 = 3;

/// What the edit dialog is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    NewFilter,
    EditFilter(usize),
    NewBookmark,
    EditBookmark(usize),
}

/// What a Location item stands for (its Properties show the Sources behind it).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    All,
    Device(String),
    /// A Device and one of its Index Roots.
    Root(String, Root),
}

/// What the user picked, for the search to apply.
pub enum Pick {
    Filter(String),
    Location(String),
    Bookmark(Bookmark),
}

#[derive(Default)]
pub struct Side {
    pub tree: Tree,
    /// The Location items' Query fragments, by item index.
    locations: Vec<String>,
    /// The Location items' scopes, by item index.
    scopes: Vec<Scope>,
    pub bookmarks: Vec<Bookmark>,
    pub filters: Vec<UserFilter>,
    pub error: String,
    pub dialog: Option<Dialog>,
}

fn item(label: &str, tip: &str, kind: i32, index: usize, active: bool) -> SideItem {
    SideItem {
        label: label.into(),
        tip: tip.into(),
        kind,
        index: i32::try_from(index).unwrap_or(i32::MAX),
        depth: 0,
        icon: 0,
        active,
    }
}

fn model(items: Vec<SideItem>) -> ModelRc<SideItem> {
    ModelRc::new(VecModel::from(items))
}

impl Side {
    /// Redraws the three lists, marking what the search currently uses.
    pub fn show(&mut self, ui: &MainWindow, filter: &str, location: &str, query: &str) {
        let mut filters: Vec<SideItem> = FILTERS
            .iter()
            .enumerate()
            .map(|(i, (label, prefix))| item(label, prefix, BUILTIN, i, filter == *prefix))
            .collect();
        filters.extend(self.filters.iter().enumerate().map(|(i, f)| {
            let tip = format!("{}\nRight-click to edit or delete", f.search);
            item(&f.name, &tip, USER_FILTER, i, filter == f.search)
        }));
        ui.set_filters(model(filters));

        self.locations = vec![String::new()];
        self.scopes = vec![Scope::All];
        let mut locs = vec![SideItem {
            icon: 1,
            ..item("All locations", "", LOCATION, 0, location.is_empty())
        }];
        for (device, roots) in &self.tree {
            let q = location_query(device, None);
            locs.push(SideItem {
                icon: 2,
                ..item(device, &q, LOCATION, self.locations.len(), location == q)
            });
            self.locations.push(q);
            self.scopes.push(Scope::Device(device.clone()));
            if roots.len() > 1 {
                for r in roots {
                    let q = location_query(device, Some(&r.path));
                    let tip = if r.name.is_some() {
                        format!("{}\n{q}", r.path)
                    } else {
                        q.clone()
                    };
                    locs.push(SideItem {
                        icon: 3,
                        depth: 1,
                        ..item(
                            r.label(),
                            &tip,
                            LOCATION,
                            self.locations.len(),
                            location == q,
                        )
                    });
                    self.locations.push(q);
                    self.scopes.push(Scope::Root(device.clone(), r.clone()));
                }
            }
        }
        ui.set_locations(model(locs));

        let marks: Vec<SideItem> = self
            .bookmarks
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let on = b.query == query && b.filter == filter && b.location == location;
                let what = [&b.filter, &b.location, &b.query]
                    .iter()
                    .filter(|p| !p.is_empty())
                    .map(|p| p.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let tip = format!("{what}\nRight-click to edit or delete");
                SideItem {
                    icon: 4,
                    ..item(&b.name, &tip, BOOKMARK, i, on)
                }
            })
            .collect();
        ui.set_bookmarks(model(marks));
        ui.set_prefs_error(self.error.as_str().into());
    }

    /// The entry clicked in the sidebar.
    #[must_use]
    pub fn pick(&self, kind: i32, index: i32) -> Option<Pick> {
        let i = usize::try_from(index).ok()?;
        match kind {
            BUILTIN => FILTERS.get(i).map(|f| Pick::Filter(f.1.to_owned())),
            USER_FILTER => self.filters.get(i).map(|f| Pick::Filter(f.search.clone())),
            LOCATION => self.locations.get(i).cloned().map(Pick::Location),
            BOOKMARK => self.bookmarks.get(i).cloned().map(Pick::Bookmark),
            _ => None,
        }
    }

    /// The scope of a Location item.
    #[must_use]
    pub fn scope(&self, index: i32) -> Option<Scope> {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.scopes.get(i).cloned())
    }

    /// Opens the dialog: `edit` a user Filter or Bookmark, or a new one.
    pub fn open_dialog(&mut self, ui: &MainWindow, dialog: Dialog, query: &str) {
        let (title, a, b) = match dialog {
            Dialog::NewFilter => ("New filter", String::new(), String::new()),
            Dialog::EditFilter(i) => match self.filters.get(i) {
                Some(f) => ("Edit filter", f.name.clone(), f.search.clone()),
                None => return,
            },
            Dialog::NewBookmark => ("Bookmark this search", query.to_owned(), String::new()),
            Dialog::EditBookmark(i) => match self.bookmarks.get(i) {
                Some(b) => ("Rename bookmark", b.name.clone(), String::new()),
                None => return,
            },
        };
        let filter = matches!(dialog, Dialog::NewFilter | Dialog::EditFilter(_));
        self.dialog = Some(dialog);
        ui.set_dialog_title(title.into());
        ui.set_dialog_fields(if filter { 2 } else { 1 });
        ui.set_dialog_label_a(if filter { "Name" } else { "Bookmark name" }.into());
        ui.set_dialog_label_b("Search".into());
        ui.set_dialog_hint_b("e.g. ext:psd;ai".into());
        ui.set_dialog_a(a.into());
        ui.set_dialog_b(b.into());
        ui.set_dialog_open(true);
    }

    /// Applies the dialog. `now` is the search a new Bookmark saves. Returns the pref key that
    /// changed, to be saved.
    pub fn save_dialog(&mut self, ui: &MainWindow, now: &Bookmark) -> Option<&'static str> {
        let dialog = self.dialog.take()?;
        ui.set_dialog_open(false);
        let a = ui.get_dialog_a().trim().to_owned();
        let b = ui.get_dialog_b().trim().to_owned();
        match dialog {
            Dialog::NewFilter | Dialog::EditFilter(_) if a.is_empty() || b.is_empty() => None,
            Dialog::NewFilter => {
                self.filters.push(UserFilter { name: a, search: b });
                Some("filters")
            }
            Dialog::EditFilter(i) => {
                let f = self.filters.get_mut(i)?;
                *f = UserFilter { name: a, search: b };
                Some("filters")
            }
            _ if a.is_empty() => None,
            Dialog::NewBookmark => {
                self.bookmarks.push(Bookmark {
                    name: a,
                    ..now.clone()
                });
                Some("bookmarks")
            }
            Dialog::EditBookmark(i) => {
                self.bookmarks.get_mut(i)?.name = a;
                Some("bookmarks")
            }
        }
    }

    /// Deletes a user Filter or Bookmark; returns the pref key that changed and, for a Filter,
    /// its Query fragment.
    pub fn delete(&mut self, kind: i32, index: i32) -> Option<(&'static str, String)> {
        let i = usize::try_from(index).ok()?;
        match kind {
            USER_FILTER if i < self.filters.len() => {
                Some(("filters", self.filters.remove(i).search))
            }
            BOOKMARK if i < self.bookmarks.len() => {
                self.bookmarks.remove(i);
                Some(("bookmarks", String::new()))
            }
            _ => None,
        }
    }

    /// The dialog for an "edit" on a sidebar entry.
    #[must_use]
    pub fn edit_dialog(kind: i32, index: i32) -> Option<Dialog> {
        let i = usize::try_from(index).ok()?;
        match kind {
            USER_FILTER => Some(Dialog::EditFilter(i)),
            BOOKMARK => Some(Dialog::EditBookmark(i)),
            _ => None,
        }
    }

    /// The stored value for a pref key.
    #[must_use]
    pub fn value(&self, key: &str) -> serde_json::Value {
        if key == "filters" {
            serde_json::json!(self.filters)
        } else {
            serde_json::json!(self.bookmarks)
        }
    }
}

/// Saves a pref on a thread; `fail` gets the error.
pub fn save(api: &Api, key: &'static str, value: serde_json::Value, fail: fn(String)) {
    let api = api.clone();
    std::thread::spawn(move || {
        if let Err(e) = api.set_pref(key, &value) {
            fail(format!("{e:#}"));
        }
    });
}
