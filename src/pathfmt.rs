//! Path formats: the user's own conversions of a Result's path (a NAS path into the drive letter
//! this computer mounts it at, a share name, …), offered as "Copy as {name}". Kept in this
//! client's config only. Paths are converted when a menu item is used, never while drawing rows.

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Which separator the converted part uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Separator {
    /// As the regex left it.
    #[default]
    Keep,
    Backslash,
    Slash,
}

impl Separator {
    /// Position in the dialog's dropdown.
    #[must_use]
    pub fn index(self) -> i32 {
        match self {
            Self::Keep => 0,
            Self::Backslash => 1,
            Self::Slash => 2,
        }
    }

    #[must_use]
    pub fn from_index(i: i32) -> Self {
        match i {
            1 => Self::Backslash,
            2 => Self::Slash,
            _ => Self::Keep,
        }
    }
}

/// One format. In simple mode, `mount` (where the Device's `/` is mounted here, like `N:\`)
/// fills in `pattern`, `replacement` and `separator`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PathFormat {
    pub name: String,
    /// Only Results on this Device ("" for any).
    pub device: String,
    /// A regex on the full path.
    pub pattern: String,
    /// With capture groups: `$1`, `${name}`.
    pub replacement: String,
    pub separator: Separator,
    /// Simple mode: the Device's root is mounted here (`N:\`, `/Volumes/nas`). Empty: advanced.
    pub mount: String,
}

impl PathFormat {
    /// "Device `device`'s `/` is mounted here at `mount`".
    #[must_use]
    pub fn mounted(name: &str, device: &str, mount: &str) -> Self {
        let mut f = Self {
            name: name.to_owned(),
            device: device.to_owned(),
            mount: mount.to_owned(),
            ..Self::default()
        };
        f.fill_from_mount();
        f
    }

    /// Simple mode: derives the regex fields from `mount`.
    pub fn fill_from_mount(&mut self) {
        let mount = self.mount.trim();
        if mount.is_empty() {
            return;
        }
        let windows = mount.contains('\\') || mount.contains(':');
        let sep = if windows { '\\' } else { '/' };
        let base = mount.trim_end_matches(['\\', '/']);
        self.pattern = "^/(.*)".into();
        // `$` in a mount path would read as a group; `$$` is a literal dollar.
        self.replacement = format!("{}{sep}${{1}}", base.replace('$', "$$"));
        self.separator = if windows {
            Separator::Backslash
        } else {
            Separator::Slash
        };
    }

    /// The regex, or why it doesn't compile.
    ///
    /// # Errors
    /// The pattern is empty or invalid.
    pub fn regex(&self) -> Result<Regex, String> {
        if self.pattern.is_empty() {
            return Err("enter a regex".into());
        }
        Regex::new(&self.pattern).map_err(|e| e.to_string())
    }

    /// Whether the format applies to a Result on `device`.
    fn device_ok(&self, device: &str) -> bool {
        self.device.trim().is_empty() || self.device.trim().eq_ignore_ascii_case(device)
    }

    /// The converted path, or None when the format doesn't apply (or its regex is invalid).
    #[must_use]
    pub fn apply(&self, device: &str, path: &str) -> Option<String> {
        if !self.device_ok(device) {
            return None;
        }
        let re = self.regex().ok()?;
        let caps = re.captures(path)?;
        let whole = caps.get(0)?;
        let mut replaced = String::new();
        caps.expand(&self.replacement, &mut replaced);
        // The replacement's own leading text (`N:\`) stays; what came from the path is converted.
        let keep = literal_prefix(&self.replacement).len().min(replaced.len());
        let (head, tail) = replaced.split_at(keep);
        let tail = format!("{tail}{}", &path[whole.end()..]);
        Some(format!(
            "{}{head}{}",
            &path[..whole.start()],
            self.separator.convert(&tail)
        ))
    }
}

impl Separator {
    fn convert(self, s: &str) -> String {
        match self {
            Self::Keep => s.to_owned(),
            Self::Backslash => s.replace('/', "\\"),
            Self::Slash => s.replace('\\', "/"),
        }
    }
}

/// The replacement's text before its first group reference (`$$` is a literal `$`).
fn literal_prefix(replacement: &str) -> String {
    let mut out = String::new();
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' {
            if chars.peek() == Some(&'$') {
                chars.next();
                out.push('$');
                continue;
            }
            break;
        }
        out.push(c);
    }
    out
}

/// The preset for a NAS whose root this computer mounts at `N:\`.
#[must_use]
pub fn preset() -> PathFormat {
    PathFormat::mounted("NAS on N:", "nas", r"N:\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounted_nas_root() {
        let f = preset();
        assert_eq!(f.pattern, "^/(.*)");
        assert_eq!(f.separator, Separator::Backslash);
        assert_eq!(
            f.apply("nas", "/mnt/disk5/media/Videos/holiday.mp4")
                .as_deref(),
            Some(r"N:\mnt\disk5\media\Videos\holiday.mp4")
        );
        // Same as the advanced form the owner wrote by hand.
        let hand = PathFormat {
            name: "x".into(),
            device: "nas".into(),
            pattern: "^/(.*)".into(),
            replacement: r"N:\$1".into(),
            separator: Separator::Backslash,
            mount: String::new(),
        };
        assert_eq!(
            hand.apply("NAS", "/mnt/disk5/media/Videos/holiday.mp4"),
            f.apply("nas", "/mnt/disk5/media/Videos/holiday.mp4")
        );
    }

    #[test]
    fn device_filter() {
        let f = preset();
        assert_eq!(f.apply("laptop", "/home/alex/a.txt"), None);
        let any = PathFormat {
            device: String::new(),
            ..preset()
        };
        assert_eq!(any.apply("laptop", "/a/b").as_deref(), Some(r"N:\a\b"));
    }

    #[test]
    fn groups_and_separators() {
        let mut f = PathFormat {
            name: "share".into(),
            pattern: "^/mnt/user/([^/]+)/(.*)".into(),
            replacement: r"\\nas\$1\$2".into(),
            separator: Separator::Keep,
            ..PathFormat::default()
        };
        let p = "/mnt/user/media/Videos/holiday.mp4";
        assert_eq!(
            f.apply("nas", p).as_deref(),
            Some(r"\\nas\media\Videos/holiday.mp4")
        );
        f.separator = Separator::Backslash;
        assert_eq!(
            f.apply("nas", p).as_deref(),
            Some(r"\\nas\media\Videos\holiday.mp4")
        );
        f.replacement = "smb://nas/${1}/$2".into();
        f.separator = Separator::Slash;
        assert_eq!(
            f.apply("nas", p).as_deref(),
            Some("smb://nas/media/Videos/holiday.mp4")
        );
        assert_eq!(f.apply("nas", "/srv/x"), None);
    }

    #[test]
    fn invalid_regex() {
        let f = PathFormat {
            pattern: "^/(".into(),
            replacement: "$1".into(),
            ..PathFormat::default()
        };
        assert!(f.regex().is_err());
        assert_eq!(f.apply("nas", "/a"), None);
        assert!(PathFormat::default().regex().is_err());
    }

    #[test]
    fn unix_mount_and_old_configs() -> anyhow::Result<()> {
        let f = PathFormat::mounted("mac", "nas", "/Volumes/nas/");
        assert_eq!(
            f.apply("nas", "/srv/a").as_deref(),
            Some("/Volumes/nas/srv/a")
        );
        let c: crate::config::Config =
            serde_json::from_str(r#"{"server":"https://findex.example/"}"#)?;
        assert_eq!(c.path_formats.len(), 0);
        Ok(())
    }
}
