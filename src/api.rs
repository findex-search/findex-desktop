//! The findex Server's HTTP API: search, API Tokens, File content.

use std::io::Read as _;
use std::time::Duration;

use serde::Deserialize;

/// One Result.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Hit {
    /// `[device, volume, local_id]`, for `entries/{id}/content`.
    #[serde(default)]
    pub id: Vec<i64>,
    pub name: String,
    pub parent_path: String,
    pub device: String,
    #[serde(default)]
    pub folder: bool,
    pub size: Option<i64>,
    pub date_modified_ns: Option<i64>,
    #[serde(default)]
    pub availability: String,
    /// The parent path in volume GUID form (`\\?\Volume{GUID}\folder`), when the Volume has one.
    #[serde(default)]
    pub volume_parent_path: Option<String>,
}

impl Hit {
    /// Full path, joined with the Device's own separator.
    #[must_use]
    pub fn path(&self) -> String {
        if self.parent_path.is_empty() {
            return self.name.clone();
        }
        let sep = if self.parent_path.contains('\\') {
            '\\'
        } else {
            '/'
        };
        let parent = self.parent_path.trim_end_matches(['/', '\\']);
        format!("{parent}{sep}{}", self.name)
    }

    /// The full path in volume GUID form, when the Volume has one.
    #[must_use]
    pub fn volume_path(&self) -> Option<String> {
        let parent = self.volume_parent_path.as_deref()?;
        Some(if parent.ends_with('\\') {
            format!("{parent}{}", self.name)
        } else {
            format!("{parent}\\{}", self.name)
        })
    }

    #[must_use]
    pub fn online(&self) -> bool {
        self.availability == "online"
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
pub struct Counts {
    pub items: u64,
    pub folders: u64,
    pub size: u64,
}

/// One page of Results plus totals.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Page {
    pub total: u64,
    pub results: Vec<Hit>,
    #[serde(default)]
    pub matched: Counts,
    #[serde(default)]
    pub indexed: Counts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    Size,
    DateModified,
}

impl Sort {
    fn param(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Size => "size",
            Self::DateModified => "date_modified",
        }
    }
}

/// The Server answered 401: the token is gone (revoked) and the user must log in again.
#[derive(Debug)]
pub struct Unauthorized;

impl std::fmt::Display for Unauthorized {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not logged in")
    }
}

impl std::error::Error for Unauthorized {}

/// A client for one Server.
#[derive(Clone)]
pub struct Api {
    base: String,
    token: String,
    agent: ureq::Agent,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// The reply body as text, capped (error messages).
fn text(mut r: ureq::http::Response<ureq::Body>) -> String {
    let mut s = String::new();
    let _ = r.body_mut().as_reader().take(4096).read_to_string(&mut s);
    s
}

impl Api {
    #[must_use]
    pub fn new(base: &str, token: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_owned(),
            token: token.to_owned(),
            agent: agent(),
        }
    }

    /// Trades user name and password for an API Token named after this computer.
    ///
    /// # Errors
    /// Wrong credentials, rate limit, or an unreachable Server.
    pub fn issue_token(
        base: &str,
        user: &str,
        password: &str,
        name: &str,
    ) -> anyhow::Result<String> {
        let base = base.trim_end_matches('/');
        let r = agent()
            .post(&format!("{base}/api/v1/tokens"))
            .send_json(serde_json::json!({ "user": user, "password": password, "name": name }))?;
        match r.status().as_u16() {
            201 => {
                let v: serde_json::Value = serde_json::from_str(&text(r))?;
                v["token"]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| anyhow::anyhow!("the Server sent no token"))
            }
            401 => anyhow::bail!("wrong user name or password"),
            429 => anyhow::bail!("too many logins; try again in an hour"),
            s => anyhow::bail!("the Server answered HTTP {s}"),
        }
    }

    /// One page of Results.
    ///
    /// # Errors
    /// [`Unauthorized`], an invalid Query (with the Server's reason), or network errors.
    pub fn search(
        &self,
        q: &str,
        sort: Sort,
        desc: bool,
        offset: u64,
        count: u64,
    ) -> anyhow::Result<Page> {
        let r = self
            .agent
            .get(&format!("{}/api/v1/search", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .query("q", q)
            .query("sort", sort.param())
            .query("desc", if desc { "1" } else { "0" })
            .query("offset", offset.to_string())
            .query("count", count.to_string())
            .call()?;
        match r.status().as_u16() {
            200 => Ok(serde_json::from_str(&text_unbounded(r))?),
            401 => Err(Unauthorized.into()),
            400 => {
                let v: serde_json::Value = serde_json::from_str(&text(r)).unwrap_or_default();
                anyhow::bail!("{}", v["error"].as_str().unwrap_or("invalid search"))
            }
            s => anyhow::bail!("search failed: HTTP {s}"),
        }
    }

    /// Downloads a File from its Device through the Server into `dest`.
    ///
    /// # Errors
    /// The Device is offline, refuses, or the download breaks.
    pub fn download(&self, hit: &Hit, dest: &std::path::Path) -> anyhow::Result<()> {
        let [device, volume, local] = hit.id.as_slice() else {
            anyhow::bail!("this Result has no id (old Server)");
        };
        let mut r = self
            .agent
            .get(&format!(
                "{}/api/v1/entries/{device}/{volume}/{local}/content",
                self.base
            ))
            .header("Authorization", &format!("Bearer {}", self.token))
            .config()
            .timeout_global(Some(Duration::from_secs(3600)))
            .build()
            .call()?;
        match r.status().as_u16() {
            200 => {
                let mut f = std::fs::File::create(dest)?;
                std::io::copy(&mut r.body_mut().as_reader(), &mut f)?;
                Ok(())
            }
            401 => Err(Unauthorized.into()),
            s => anyhow::bail!("{} (HTTP {s})", text(r).trim()),
        }
    }
}

/// One Volume Property value as `GET /api/v1/sources` reports it: `{"type": "int", "value": 5}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum PropValue {
    Int(i64),
    Float(f64),
    Text(String),
    Flag(bool),
    /// Unix ns.
    Time(i64),
    /// A type this version doesn't know; shown as such rather than failing the whole list.
    #[serde(other)]
    Unknown,
}

/// Volume Properties by key, in key order.
pub type Properties = std::collections::BTreeMap<String, PropValue>;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SourceVolume {
    pub volume_id: i64,
    pub mount_point: String,
    pub index_roots: Vec<String>,
    pub filesystem: Option<String>,
    pub items: u64,
    pub folders: u64,
    pub size: u64,
    pub hidden: bool,
    pub properties: Properties,
    pub last_synced_ns: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SourceDevice {
    pub id: i64,
    pub name: String,
    pub owner: String,
    pub state: String,
    pub rate_bps: Option<u64>,
    pub last_seen_ns: Option<i64>,
    pub last_synced_ns: Option<i64>,
    pub volumes: Vec<SourceVolume>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Sources {
    pub admin: bool,
    pub devices: Vec<SourceDevice>,
}

impl Api {
    /// Devices and Volumes (all Users' for admins).
    ///
    /// # Errors
    /// [`Unauthorized`] or network errors.
    pub fn sources(&self) -> anyhow::Result<Sources> {
        let r = self
            .agent
            .get(&format!("{}/api/v1/sources", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .call()?;
        match r.status().as_u16() {
            200 => Ok(serde_json::from_str(&text_unbounded(r))?),
            401 => Err(Unauthorized.into()),
            s => anyhow::bail!("sources failed: HTTP {s}"),
        }
    }
}

impl Api {
    /// A User preference (`bookmarks`, `filters`): a JSON array shared by all the User's clients.
    ///
    /// # Errors
    /// [`Unauthorized`] or network errors.
    pub fn pref(&self, key: &str) -> anyhow::Result<serde_json::Value> {
        let r = self
            .agent
            .get(&format!("{}/api/v1/prefs/{key}", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .call()?;
        match r.status().as_u16() {
            200 => Ok(serde_json::from_str(&text_unbounded(r))?),
            401 => Err(Unauthorized.into()),
            s => anyhow::bail!("loading {key} failed: HTTP {s}"),
        }
    }

    /// Hides a Volume from search, or shows it again (owner or admin).
    ///
    /// # Errors
    /// [`Unauthorized`], not allowed, or network errors.
    pub fn set_volume_hidden(&self, device: i64, volume: i64, hidden: bool) -> anyhow::Result<()> {
        let body =
            serde_json::json!({ "device_id": device, "volume_id": volume, "hidden": hidden });
        let r = self
            .agent
            .post(&format!("{}/api/v1/sources/hidden", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Content-Type", "application/json")
            .send(body.to_string())?;
        match r.status().as_u16() {
            204 | 200 => Ok(()),
            401 => Err(Unauthorized.into()),
            403 => anyhow::bail!("only the Device's owner or an admin can change this"),
            s => anyhow::bail!("changing it failed: HTTP {s}"),
        }
    }

    /// Forgets a Volume (owner or admin): its Entries and Volume Properties leave the Server.
    /// An Agent that still announces it brings it back on its next sync.
    ///
    /// # Errors
    /// [`Unauthorized`], not allowed, or network errors.
    pub fn forget_volume(&self, device: i64, volume: i64) -> anyhow::Result<()> {
        let r = self
            .agent
            .delete(&format!("{}/api/v1/sources/{device}/{volume}", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .call()?;
        match r.status().as_u16() {
            204 | 200 => Ok(()),
            401 => Err(Unauthorized.into()),
            403 => anyhow::bail!("only the Device's owner or an admin can forget a Volume"),
            404 => anyhow::bail!("the Server doesn't know this Volume (any more)"),
            s => anyhow::bail!("forgetting it failed: HTTP {s}"),
        }
    }

    /// Replaces a User preference.
    ///
    /// # Errors
    /// [`Unauthorized`] or network errors.
    pub fn set_pref(&self, key: &str, value: &serde_json::Value) -> anyhow::Result<()> {
        let r = self
            .agent
            .put(&format!("{}/api/v1/prefs/{key}", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Content-Type", "application/json")
            .send(value.to_string())?;
        match r.status().as_u16() {
            204 | 200 => Ok(()),
            401 => Err(Unauthorized.into()),
            s => anyhow::bail!("saving {key} failed: HTTP {s}"),
        }
    }
}

/// A Live Thumbnail answer.
pub enum Thumb {
    /// WebP bytes.
    Image(Vec<u8>),
    /// The File has none (not an image, too large, changed).
    None,
    /// Not now (Device offline or busy); ask again later.
    Later,
}

impl Api {
    /// A thumbnail of `hit`, at most `size` pixels on its long side.
    ///
    /// # Errors
    /// [`Unauthorized`] or network errors.
    pub fn thumbnail(&self, hit: &Hit, size: u32) -> anyhow::Result<Thumb> {
        let [device, volume, local] = hit.id.as_slice() else {
            return Ok(Thumb::None);
        };
        let mut r = self
            .agent
            .get(&format!(
                "{}/api/v1/entries/{device}/{volume}/{local}/thumbnail",
                self.base
            ))
            .header("Authorization", &format!("Bearer {}", self.token))
            .query("size", size.to_string())
            .call()?;
        match r.status().as_u16() {
            200 => {
                let mut b = Vec::new();
                r.body_mut().as_reader().take(8 << 20).read_to_end(&mut b)?;
                Ok(Thumb::Image(b))
            }
            401 => Err(Unauthorized.into()),
            404 | 415 => Ok(Thumb::None),
            _ => Ok(Thumb::Later),
        }
    }
}

/// The whole body (search pages can be large); limited to 64 MiB.
fn text_unbounded(mut r: ureq::http::Response<ureq::Body>) -> String {
    let mut s = String::new();
    let _ = r
        .body_mut()
        .as_reader()
        .take(64 << 20)
        .read_to_string(&mut s);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_search_page() -> anyhow::Result<()> {
        let page: Page = serde_json::from_str(
            r#"{"indexed":{"folders":4,"items":9,"size":100},"matched":{"folders":0,"items":1,"size":44},
                "results":[{"availability":"online","date_modified_ns":1,"device":"pc","folder":false,
                "id":[2,3,4],"name":"a.txt","parent_path":"C:\\Users","size":44}],"total":1}"#,
        )?;
        assert_eq!(page.total, 1);
        assert_eq!(page.results[0].path(), "C:\\Users\\a.txt");
        assert_eq!(page.matched.size, 44);
        assert!(page.results[0].online());
        Ok(())
    }

    #[test]
    fn joins_unix_paths() {
        let h = Hit {
            id: vec![],
            name: "b".into(),
            parent_path: "/srv/".into(),
            device: "nas".into(),
            folder: false,
            size: None,
            date_modified_ns: None,
            availability: String::new(),
            volume_parent_path: None,
        };
        assert_eq!(h.path(), "/srv/b");
    }
}
