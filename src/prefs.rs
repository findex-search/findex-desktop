//! Bookmarks and user-defined Filters, like the Everything app's. Stored on the Server per User
//! (`/api/v1/prefs/{key}`), so the Web UI and this app share them.

use std::sync::mpsc;

use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use crate::api::Api;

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

fn parse_bookmarks(v: serde_json::Value) -> Vec<Bookmark> {
    parse(v, |b: &Bookmark| !b.name.is_empty())
}

fn parse_filters(v: serde_json::Value) -> Vec<UserFilter> {
    parse(v, |f: &UserFilter| {
        !f.name.is_empty() && !f.search.is_empty()
    })
}

/// What the user picked in the sidebar.
pub enum Pick {
    Filter(String),
    Bookmark(Bookmark),
}

/// The search state a new Bookmark saves.
pub struct Current<'a> {
    pub query: &'a str,
    pub filter: &'a str,
    pub location: &'a str,
}

type Loaded = (Vec<Bookmark>, Vec<UserFilter>);

pub struct Prefs {
    pub bookmarks: Vec<Bookmark>,
    pub filters: Vec<UserFilter>,
    rx: Option<mpsc::Receiver<Loaded>>,
    /// Errors from saving threads.
    errors: (mpsc::Sender<String>, mpsc::Receiver<String>),
    pub error: String,
    /// The "New filter" form: (name, search), open when Some.
    new_filter: Option<(String, String)>,
    /// The "Bookmark this search" form: name, open when Some.
    new_bookmark: Option<String>,
}

impl Prefs {
    /// Starts loading both lists in the background.
    pub fn new(api: &Api, ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let (api, ctx) = (api.clone(), ctx.clone());
        std::thread::spawn(move || {
            let b = api
                .pref("bookmarks")
                .map(parse_bookmarks)
                .unwrap_or_default();
            let f = api.pref("filters").map(parse_filters).unwrap_or_default();
            let _ = tx.send((b, f));
            ctx.request_repaint();
        });
        Self {
            bookmarks: Vec::new(),
            filters: Vec::new(),
            rx: Some(rx),
            errors: mpsc::channel(),
            error: String::new(),
            new_filter: None,
            new_bookmark: None,
        }
    }

    fn receive(&mut self) {
        if let Some(rx) = &self.rx
            && let Ok((b, f)) = rx.try_recv()
        {
            self.bookmarks = b;
            self.filters = f;
            self.rx = None;
        }
        if let Ok(e) = self.errors.1.try_recv() {
            self.error = e;
        }
    }

    fn save(&self, api: &Api, key: &'static str, value: serde_json::Value) {
        let (api, tx) = (api.clone(), self.errors.0.clone());
        std::thread::spawn(move || {
            if let Err(e) = api.set_pref(key, &value) {
                let _ = tx.send(format!("{e:#}"));
            }
        });
    }

    fn save_filters(&self, api: &Api) {
        self.save(api, "filters", serde_json::json!(self.filters));
    }

    fn save_bookmarks(&self, api: &Api) {
        self.save(api, "bookmarks", serde_json::json!(self.bookmarks));
    }

    /// The user's own Filters (below the built-in ones) with "New filter…".
    pub fn filters_ui(&mut self, ui: &mut egui::Ui, api: &Api, active: &str) -> Option<Pick> {
        self.receive();
        let mut pick = None;
        let mut remove = None;
        for (i, f) in self.filters.iter().enumerate() {
            let r = ui
                .selectable_label(active == f.search, &f.name)
                .on_hover_text(format!("{}\nRight-click to remove", f.search));
            if r.clicked() {
                pick = Some(Pick::Filter(f.search.clone()));
            }
            if r.secondary_clicked() {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            let f = self.filters.remove(i);
            if f.search == active {
                pick = Some(Pick::Filter(String::new()));
            }
            self.save_filters(api);
        }
        match &mut self.new_filter {
            None => {
                if ui.small_button("＋ New filter…").clicked() {
                    self.new_filter = Some((String::new(), String::new()));
                }
            }
            Some((name, search)) => {
                ui.add(egui::TextEdit::singleline(name).hint_text("Name"));
                ui.add(egui::TextEdit::singleline(search).hint_text("Search, e.g. ext:psd;ai"));
                let (mut done, mut cancel) = (false, false);
                ui.horizontal(|ui| {
                    let ready = !name.trim().is_empty() && !search.trim().is_empty();
                    if ui.add_enabled(ready, egui::Button::new("Add")).clicked() {
                        self.filters.push(UserFilter {
                            name: name.trim().to_owned(),
                            search: search.trim().to_owned(),
                        });
                        done = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
                if cancel {
                    self.new_filter = None;
                }
                if done {
                    self.new_filter = None;
                    self.save_filters(api);
                }
            }
        }
        pick
    }

    /// The Bookmarks list with "Bookmark this search".
    pub fn bookmarks_ui(&mut self, ui: &mut egui::Ui, api: &Api, now: &Current) -> Option<Pick> {
        self.receive();
        ui.add_space(8.0);
        ui.label(RichText::new("BOOKMARKS").small().weak());
        let mut pick = None;
        let mut remove = None;
        for (i, b) in self.bookmarks.iter().enumerate() {
            let on = b.query == now.query && b.filter == now.filter && b.location == now.location;
            let what = [&b.filter, &b.location, &b.query]
                .iter()
                .filter(|p| !p.is_empty())
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let r = ui
                .selectable_label(on, format!("★ {}", b.name))
                .on_hover_text(format!("{what}\nRight-click to remove"));
            if r.clicked() {
                pick = Some(Pick::Bookmark(b.clone()));
            }
            if r.secondary_clicked() {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            self.bookmarks.remove(i);
            self.save_bookmarks(api);
        }
        match &mut self.new_bookmark {
            None => {
                if ui.small_button("＋ Bookmark this search").clicked() {
                    self.new_bookmark = Some(now.query.to_owned());
                }
            }
            Some(name) => {
                ui.add(egui::TextEdit::singleline(name).hint_text("Bookmark name"));
                let (mut done, mut cancel) = (false, false);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!name.trim().is_empty(), egui::Button::new("Save"))
                        .clicked()
                    {
                        self.bookmarks.push(Bookmark {
                            name: name.trim().to_owned(),
                            query: now.query.to_owned(),
                            filter: now.filter.to_owned(),
                            location: now.location.to_owned(),
                        });
                        done = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
                if cancel {
                    self.new_bookmark = None;
                }
                if done {
                    self.new_bookmark = None;
                    self.save_bookmarks(api);
                }
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        pick
    }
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
