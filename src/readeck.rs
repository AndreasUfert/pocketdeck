//! Minimal Readeck API client (bookmarks).

use anyhow::{Context, Result};
use serde::Deserialize;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub site_name: String,
    pub created: String,
    #[serde(default)]
    pub is_archived: bool,
    /// Favourite in Readeck.
    #[serde(default)]
    pub is_marked: bool,
    #[serde(default)]
    pub read_progress: u32,
    #[serde(default)]
    pub has_article: bool,
    #[serde(default)]
    pub reading_time: Option<u32>,
    #[serde(default)]
    pub resources: Resources,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Resources {
    pub thumbnail: Option<Resource>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Resource {
    pub src: String,
}

pub struct Client {
    agent: ureq::Agent,
    base: String,
    auth: String,
}

impl Client {
    pub fn new(agent: ureq::Agent, base: &str, token: &str) -> Self {
        Self {
            agent,
            base: base.trim_end_matches('/').to_string(),
            auth: format!("Bearer {token}"),
        }
    }

    fn get(&self, path: &str) -> ureq::Request {
        self.agent
            .get(&format!("{}/api{path}", self.base))
            .set("Authorization", &self.auth)
    }

    /// Name of the user the token belongs to.
    pub fn username(&self) -> Result<String> {
        #[derive(Deserialize)]
        struct User {
            username: String,
        }
        #[derive(Deserialize)]
        struct Profile {
            user: User,
        }
        let p: Profile = self.get("/profile").call().context("profile")?.into_json()?;
        Ok(p.user.username)
    }

    /// Reports reading progress (0..=100) for a bookmark.
    pub fn set_read_progress(&self, id: &str, percent: u32) -> Result<()> {
        self.agent
            .request("PATCH", &format!("{}/api/bookmarks/{id}", self.base))
            .set("Authorization", &self.auth)
            .send_json(serde_json::json!({ "read_progress": percent.min(100) }))
            .with_context(|| format!("report progress {id}"))?;
        Ok(())
    }

    /// Marks or unmarks a bookmark as favourite.
    pub fn set_marked(&self, id: &str, marked: bool) -> Result<()> {
        self.agent
            .request("PATCH", &format!("{}/api/bookmarks/{id}", self.base))
            .set("Authorization", &self.auth)
            .send_json(serde_json::json!({ "is_marked": marked }))
            .with_context(|| format!("set favourite {id}"))?;
        Ok(())
    }

    /// Archives a bookmark in Readeck (reversible there).
    pub fn archive(&self, id: &str) -> Result<()> {
        self.agent
            .request("PATCH", &format!("{}/api/bookmarks/{id}", self.base))
            .set("Authorization", &self.auth)
            .send_json(serde_json::json!({ "is_archived": true }))
            .with_context(|| format!("archive {id}"))?;
        Ok(())
    }

    /// All unarchived articles, newest first (follows pagination).
    pub fn unread_articles(&self) -> Result<Vec<Bookmark>> {
        const LIMIT: usize = 50;
        let mut out = Vec::new();
        let mut offset = 0;
        loop {
            let resp = self
                .get("/bookmarks")
                .query("is_archived", "false")
                .query("type", "article")
                .query("sort", "-created")
                .query("limit", &LIMIT.to_string())
                .query("offset", &offset.to_string())
                .call()
                .context("list bookmarks")?;
            let total: usize = resp
                .header("Total-Count")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let page: Vec<Bookmark> = resp.into_json()?;
            let n = page.len();
            out.extend(page);
            offset += n;
            if n == 0 || offset >= total {
                break;
            }
        }
        Ok(out)
    }

    /// Downloads the EPUB of a bookmark to `dest`, atomically (temp file + rename).
    pub fn download_epub(&self, id: &str, dest: &Path) -> Result<u64> {
        let resp = self
            .get(&format!("/bookmarks/{id}/article.epub"))
            .call()
            .with_context(|| format!("download {id}"))?;
        save(resp, dest)
    }

    /// Downloads a resource URL from this Readeck instance (e.g. a thumbnail) to `dest`.
    pub fn download_resource(&self, url: &str, dest: &Path) -> Result<u64> {
        anyhow::ensure!(url.starts_with(&self.base), "foreign URL {url}");
        let resp = self
            .agent
            .get(url)
            .set("Authorization", &self.auth)
            .call()
            .with_context(|| format!("download {url}"))?;
        save(resp, dest)
    }
}

/// Writes a response body to `dest` atomically (temp file + rename).
fn save(resp: ureq::Response, dest: &Path) -> Result<u64> {
    let tmp = dest.with_extension("part");
    let r = write_body(resp, &tmp, dest);
    if r.is_err() {
        // A half-written file would only take space (e.g. Wi-Fi lost mid-download).
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

fn write_body(resp: ureq::Response, tmp: &Path, dest: &Path) -> Result<u64> {
    let mut file = std::fs::File::create(tmp)?;
    let n = std::io::copy(&mut resp.into_reader(), &mut file)?;
    file.flush()?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(tmp, dest)?;
    Ok(n)
}

/// Checks that `base` is a Readeck instance (public /api/info answers with a version).
pub fn check_server(agent: &ureq::Agent, base: &str) -> Result<String> {
    #[derive(Deserialize)]
    struct Info {
        version: serde_json::Value,
    }
    let info: Info = agent
        .get(&format!("{}/api/info", base.trim_end_matches('/')))
        .call()
        .with_context(|| format!("{base} does not answer like Readeck"))?
        .into_json()
        .with_context(|| format!("{base} is not a Readeck server"))?;
    Ok(match info.version {
        serde_json::Value::String(s) => s,
        serde_json::Value::Object(o) => o
            .get("canonical")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string(),
        other => other.to_string(),
    })
}

