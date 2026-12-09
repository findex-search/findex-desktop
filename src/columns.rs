//! Result columns, like the Everything app's: right-click the header to show or hide them.

use crate::api::{Hit, Sort};
use crate::format;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Col {
    Name,
    Path,
    Device,
    Size,
    Extension,
    Type,
    DateModified,
}

pub const ALL: [Col; 7] = [
    Col::Name,
    Col::Path,
    Col::Device,
    Col::Size,
    Col::Extension,
    Col::Type,
    Col::DateModified,
];

/// Shown when nothing is configured.
pub const DEFAULT: [&str; 5] = ["name", "path", "device", "size", "date_modified"];

impl Col {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Path => "path",
            Self::Device => "device",
            Self::Size => "size",
            Self::Extension => "extension",
            Self::Type => "type",
            Self::DateModified => "date_modified",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Path => "Path",
            Self::Device => "Device",
            Self::Size => "Size",
            Self::Extension => "Extension",
            Self::Type => "Type",
            Self::DateModified => "Date modified",
        }
    }

    /// The Server-side sort for this column, if it has one.
    #[must_use]
    pub fn sort(self) -> Option<Sort> {
        match self {
            Self::Name => Some(Sort::Name),
            Self::Size => Some(Sort::Size),
            Self::DateModified => Some(Sort::DateModified),
            _ => None,
        }
    }

    /// Starting width in points.
    #[must_use]
    pub fn width(self) -> f32 {
        match self {
            Self::Name => 300.0,
            Self::Path => 380.0,
            Self::Device => 110.0,
            Self::Size | Self::Extension => 80.0,
            Self::Type => 100.0,
            Self::DateModified => 130.0,
        }
    }

    #[must_use]
    pub fn right_aligned(self) -> bool {
        self == Self::Size
    }

    #[must_use]
    pub fn text(self, h: &Hit) -> String {
        match self {
            Self::Name => h.name.clone(),
            Self::Path => h.parent_path.clone(),
            Self::Device => h.device.clone(),
            Self::Size => {
                if h.folder {
                    String::new()
                } else {
                    format::size(h.size)
                }
            }
            Self::Extension => {
                if h.folder {
                    String::new()
                } else {
                    extension(&h.name)
                }
            }
            Self::Type => {
                if h.folder {
                    "Folder".into()
                } else {
                    match extension(&h.name).as_str() {
                        "" => "File".into(),
                        e => format!("{} file", e.to_uppercase()),
                    }
                }
            }
            Self::DateModified => format::date(h.date_modified_ns),
        }
    }
}

/// Lowercase extension without the dot ("" for none or dotfiles).
#[must_use]
pub fn extension(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// The configured keys as columns, Name always first; unknown keys are skipped.
#[must_use]
pub fn from_keys(keys: &[String]) -> Vec<Col> {
    let mut cols: Vec<Col> = ALL
        .iter()
        .copied()
        .filter(|c| keys.iter().any(|k| k == c.key()))
        .collect();
    if !cols.contains(&Col::Name) {
        cols.insert(0, Col::Name);
    }
    cols
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_name_stays() {
        let cols = from_keys(&["size".into(), "bogus".into()]);
        assert_eq!(cols, [Col::Name, Col::Size]);
        assert_eq!(extension("a.TAR.GZ"), "gz");
        assert_eq!(extension(".bashrc"), "");
    }
}
