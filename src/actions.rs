//! What a Result can do: open it (locally or fetched through the Server), open its folder, save
//! it to Downloads. Slow work runs on its own thread and reports back with a status message.

use std::path::{Path, PathBuf};

use crate::api::{Api, Hit};

/// Sends a status bar message to the UI (from any thread).
pub type Notify = fn(String);

/// Opens a Result: the local File when it exists on this computer, else a copy fetched from its
/// Device through the Server (into the temp folder). `local` is the same File as a Path format
/// maps it onto this computer (a mounted share), when that exists.
pub fn open(api: &Api, hit: &Hit, local: Option<&Path>, notify: Notify) {
    let path = local.map_or_else(|| hit.path(), |p| p.to_string_lossy().into_owned());
    if Path::new(&path).exists() {
        if let Err(e) = opener::open(&path) {
            notify(format!("Can't open {path}: {e}"));
        }
        return;
    }
    if hit.folder {
        notify("Folders on other devices can't be opened; search inside with parent:".into());
        return;
    }
    if !hit.online() {
        notify(format!("{} is offline", hit.device));
        return;
    }
    let (api, hit) = (api.clone(), hit.clone());
    notify(format!("Fetching {} from {}…", hit.name, hit.device));
    std::thread::spawn(move || {
        // Names come from other Devices: keep only a plain file name, in a folder of its own.
        let dir = std::env::temp_dir().join("findex").join(format!(
            "{:x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let dest = dir.join(safe_name(&hit.name));
        let result = std::fs::create_dir_all(&dir)
            .map_err(anyhow::Error::from)
            .and_then(|()| api.download(&hit, &dest))
            .and_then(|()| opener::open(&dest).map_err(anyhow::Error::from));
        notify(match result {
            Ok(()) => format!("Opened {}", hit.name),
            Err(e) => format!("Can't open {}: {e:#}", hit.name),
        });
    });
}

/// The Result's folder when it exists on this computer (directly, or through `local`, the
/// Result's path as a Path format maps it here).
#[must_use]
pub fn local_folder(hit: &Hit, local: Option<&Path>) -> Option<PathBuf> {
    if let Some(parent) = local.and_then(Path::parent)
        && parent.is_dir()
    {
        return Some(parent.to_path_buf());
    }
    let folder = PathBuf::from(&hit.parent_path);
    (!hit.parent_path.is_empty() && folder.is_dir()).then_some(folder)
}

/// Opens the folder holding a Result, when it's on this computer.
pub fn open_folder(hit: &Hit, local: Option<&Path>, notify: Notify) {
    match local_folder(hit, local) {
        Some(folder) => {
            if let Err(e) = opener::open(&folder) {
                notify(format!("Can't open {}: {e}", folder.display()));
            }
        }
        None => notify("That folder is on another device".into()),
    }
}

/// Whether "Download" can work now.
#[must_use]
pub fn can_download(hit: &Hit) -> bool {
    !hit.folder && hit.online() && hit.id.len() == 3
}

/// Saves a File from its Device into this computer's Downloads folder (never overwriting).
pub fn save_to_downloads(api: &Api, hit: &Hit, notify: Notify) {
    if !can_download(hit) {
        notify(format!("{} can't be downloaded now", hit.name));
        return;
    }
    let Some(dir) = dirs::download_dir() else {
        notify("No Downloads folder on this computer".into());
        return;
    };
    let dest = free_name(&dir, &safe_name(&hit.name));
    let (api, hit) = (api.clone(), hit.clone());
    notify(format!("Downloading {} from {}…", hit.name, hit.device));
    std::thread::spawn(move || {
        notify(match api.download(&hit, &dest) {
            Ok(()) => format!("Saved {}", dest.display()),
            Err(e) => {
                let _ = std::fs::remove_file(&dest);
                format!("Can't download {}: {e:#}", hit.name)
            }
        });
    });
}

/// `name` in `dir`, or `stem (n).ext` when taken.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_owned(), format!(".{e}")),
        _ => (name.to_owned(), String::new()),
    };
    (0..1000)
        .map(|n| {
            if n == 0 {
                dir.join(name)
            } else {
                dir.join(format!("{stem} ({n}){ext}"))
            }
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(name))
}

/// A remote Entry name as a harmless local file name: no folders, drive letters or `..`, and
/// nothing Windows reserves.
#[must_use]
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim_matches([' ', '.']);
    if clean.is_empty() {
        "file".into()
    } else {
        clean.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_names_cannot_leave_the_folder() {
        assert_eq!(safe_name(r"..\..\Startup\x.bat"), "x.bat");
        assert_eq!(safe_name("../../etc/x"), "x");
        assert_eq!(safe_name(r"C:evil.txt"), "C_evil.txt");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name("photo 1.jpg"), "photo 1.jpg");
    }

    #[test]
    fn free_names_count_up() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("findex-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        assert_eq!(free_name(&dir, "a.txt"), dir.join("a.txt"));
        std::fs::write(dir.join("a.txt"), "x")?;
        assert_eq!(free_name(&dir, "a.txt"), dir.join("a (1).txt"));
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
