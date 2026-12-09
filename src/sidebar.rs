//! The sidebar: Filters (built-in and the user's own), Locations and Bookmarks.

use eframe::egui::{self, RichText};

use crate::app::Search;
use crate::prefs::{Current, Pick};

/// Quick Filters, like the Everything app's (macros of findex Query Syntax).
pub(crate) const FILTERS: &[(&str, &str)] = &[
    ("Everything", ""),
    ("Audio", "audio:"),
    ("Compressed", "zip:"),
    ("Document", "doc:"),
    ("Executable", "exe:"),
    ("Folder", "folder:"),
    ("Image", "image:"),
    ("Video", "video:"),
];

/// Quick Filters, like the Everything app's Filters pane.
pub(crate) fn show(ui: &mut egui::Ui, s: &mut Search) {
    egui::Panel::left("filters")
        .resizable(false)
        .exact_size(170.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("FILTERS").small().weak());
                let mut pick = None;
                for (label, prefix) in FILTERS {
                    if ui.selectable_label(s.filter == *prefix, *label).clicked() {
                        pick = Some(Pick::Filter((*prefix).to_owned()));
                    }
                }
                if let Some(p) = s.prefs.filters_ui(ui, &s.api, &s.filter) {
                    pick = Some(p);
                }
                if s.locations.ui(ui) {
                    s.search_now();
                }
                let now = Current {
                    query: s.query.trim(),
                    filter: &s.filter,
                    location: &s.locations.active,
                };
                if let Some(p) = s.prefs.bookmarks_ui(ui, &s.api, &now) {
                    pick = Some(p);
                }
                match pick {
                    Some(Pick::Filter(f)) if f != s.filter => {
                        s.filter = f;
                        s.search_now();
                    }
                    Some(Pick::Bookmark(b)) => {
                        s.query = b.query;
                        s.filter = b.filter;
                        s.locations.active = b.location;
                        s.search_now();
                    }
                    _ => {}
                }
            });
        });
}
