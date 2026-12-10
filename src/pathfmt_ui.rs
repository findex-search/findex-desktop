//! The Path formats dialog and the "Copy as …" menu entries, on the [`App`].

use std::path::PathBuf;

use slint::{ComponentHandle as _, ModelRc, VecModel};

use crate::api::Hit;
use crate::app::App;
use crate::pathfmt::{PathFormat, Separator, preset};
use crate::{FormatItem, PathChoice};

/// One line under a format's name in the list.
fn summary(f: &PathFormat) -> String {
    let device = if f.device.trim().is_empty() {
        "any device"
    } else {
        f.device.trim()
    };
    if f.mount.trim().is_empty() {
        format!("{device}: {}", f.pattern)
    } else {
        format!("{device}: / at {}", f.mount.trim())
    }
}

impl App {
    pub fn show_formats(&mut self) {
        if self.formats_current.is_none() && !self.config.path_formats.is_empty() {
            self.formats_current = Some(0);
        }
        self.show_format_list();
        self.load_format();
        let _ = self.formats_ui.show();
    }

    fn show_format_list(&self) {
        let items: Vec<FormatItem> = self
            .config
            .path_formats
            .iter()
            .map(|f| FormatItem {
                name: f.name.as_str().into(),
                summary: summary(f).into(),
            })
            .collect();
        self.formats_ui
            .set_formats(ModelRc::new(VecModel::from(items)));
        self.formats_ui.set_current(
            self.formats_current
                .and_then(|i| i32::try_from(i).ok())
                .unwrap_or(-1),
        );
    }

    /// Puts the current format into the editor fields.
    fn load_format(&self) {
        let w = &self.formats_ui;
        let Some(f) = self
            .formats_current
            .and_then(|i| self.config.path_formats.get(i))
        else {
            return;
        };
        w.set_name(f.name.as_str().into());
        w.set_device(f.device.as_str().into());
        w.set_mount(f.mount.as_str().into());
        w.set_pattern(f.pattern.as_str().into());
        w.set_replacement(f.replacement.as_str().into());
        w.set_separator(f.separator.index());
        w.set_advanced(f.mount.is_empty());
        self.check_format(f);
    }

    /// The regex error and the preview of the selected Result.
    fn check_format(&self, f: &PathFormat) {
        let w = &self.formats_ui;
        w.set_regex_error(f.regex().err().unwrap_or_default().into());
        let (from, to) = self.selected_hit().map_or_else(Default::default, |h| {
            let to = f
                .apply(&h.device, &h.path())
                .unwrap_or_else(|| "(doesn't match)".into());
            (format!("{}  {}", h.device, h.path()), to)
        });
        w.set_preview_from(from.into());
        w.set_preview_to(to.into());
    }

    /// The selection changed: preview it in the open dialog.
    pub fn refresh_format_preview(&self) {
        if let Some(f) = self
            .formats_current
            .and_then(|i| self.config.path_formats.get(i))
        {
            self.check_format(f);
        }
    }

    pub fn select_format(&mut self, index: i32) {
        self.formats_current = usize::try_from(index)
            .ok()
            .filter(|&i| i < self.config.path_formats.len());
        self.show_format_list();
        self.load_format();
    }

    pub fn add_format(&mut self, preset_one: bool) {
        let f = if preset_one {
            preset()
        } else {
            PathFormat {
                name: "New format".into(),
                pattern: "^/(.*)".into(),
                replacement: "$1".into(),
                ..PathFormat::default()
            }
        };
        self.config.path_formats.push(f);
        self.formats_current = Some(self.config.path_formats.len() - 1);
        self.show_format_list();
        self.load_format();
        self.save_config_soon();
    }

    pub fn remove_format(&mut self) {
        let Some(i) = self.formats_current else {
            return;
        };
        if i < self.config.path_formats.len() {
            self.config.path_formats.remove(i);
        }
        self.formats_current = if self.config.path_formats.is_empty() {
            None
        } else {
            Some(i.min(self.config.path_formats.len() - 1))
        };
        self.show_format_list();
        self.load_format();
        self.save_config_soon();
    }

    /// Reads the editor back into the current format.
    pub fn format_edited(&mut self) {
        let Some(i) = self.formats_current else {
            return;
        };
        let w = &self.formats_ui;
        let mut f = PathFormat {
            name: w.get_name().trim().to_owned(),
            device: w.get_device().trim().to_owned(),
            pattern: w.get_pattern().to_string(),
            replacement: w.get_replacement().to_string(),
            separator: Separator::from_index(w.get_separator()),
            mount: String::new(),
        };
        if !w.get_advanced() {
            w.get_mount().trim().clone_into(&mut f.mount);
            f.fill_from_mount();
            w.set_pattern(f.pattern.as_str().into());
            w.set_replacement(f.replacement.as_str().into());
            w.set_separator(f.separator.index());
        }
        self.check_format(&f);
        if let Some(slot) = self.config.path_formats.get_mut(i) {
            *slot = f;
        }
        self.show_format_list();
        self.save_config_soon();
    }

    /// The selected Result, if any.
    pub fn selected_hit(&self) -> Option<Hit> {
        let s = self.session.as_ref()?;
        usize::try_from(self.ui.get_selected())
            .ok()
            .and_then(|i| s.hits.get(i))
    }

    /// The "Copy as …" entries for a Result (only formats that apply).
    #[must_use]
    pub fn path_choices(&self, h: &Hit) -> Vec<PathChoice> {
        let path = h.path();
        self.config
            .path_formats
            .iter()
            .enumerate()
            .filter(|(_, f)| f.apply(&h.device, &path).is_some())
            .map(|(i, f)| PathChoice {
                label: if f.name.is_empty() {
                    "(no name)".into()
                } else {
                    f.name.as_str().into()
                },
                index: i32::try_from(i).unwrap_or(i32::MAX),
            })
            .collect()
    }

    pub fn copy_as(&mut self, row: i32, format: i32) {
        let hit = self
            .session
            .as_ref()
            .and_then(|s| usize::try_from(row).ok().and_then(|i| s.hits.get(i)));
        let f = usize::try_from(format)
            .ok()
            .and_then(|i| self.config.path_formats.get(i))
            .cloned();
        if let (Some(h), Some(f)) = (hit, f)
            && let Some(p) = f.apply(&h.device, &h.path())
        {
            let what = format!("Path as {}", f.name);
            self.copy(p, &what);
        }
    }

    /// The Result's path on this computer through a Path format (a mounted share), when it
    /// exists there.
    #[must_use]
    pub fn mapped_local(&self, h: &Hit) -> Option<PathBuf> {
        let path = h.path();
        self.config
            .path_formats
            .iter()
            .filter_map(|f| f.apply(&h.device, &path))
            .map(PathBuf::from)
            .find(|p| p.exists())
    }
}
