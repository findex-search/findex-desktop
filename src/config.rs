//! Where the Server is and the API Token, in the user's config folder
//! (`%APPDATA%\findex\search.json`, `~/.config/findex/search.json`), readable by that user only.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `https://findex.example/`
    pub server: String,
    /// API Token from `POST /api/v1/tokens` (never the password).
    pub token: String,
    /// Visible result columns (keys of `columns::Col`); empty = the defaults.
    pub columns: Vec<String>,
    /// Column widths in logical pixels, by column key (dragged header edges).
    pub widths: std::collections::BTreeMap<String, f32>,
    /// "Copy as …" conversions of Result paths (this computer only).
    pub path_formats: Vec<crate::pathfmt::PathFormat>,
}

impl Config {
    #[must_use]
    pub fn path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("findex")
            .join("search.json")
    }

    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Writes the file; on Unix only its owner may read it.
    ///
    /// # Errors
    /// The file can't be written.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("findex-search-{}", std::process::id()));
        let p = dir.join("search.json");
        assert_eq!(Config::load(&p), Config::default());
        let c = Config {
            server: "https://findex.example/".into(),
            token: "fdx_x".into(),
            columns: vec!["name".into()],
            widths: [("name".to_owned(), 320.0)].into(),
            path_formats: vec![crate::pathfmt::preset()],
        };
        c.save(&p)?;
        assert_eq!(Config::load(&p), c);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
