//! Brings the local article folder up to date: downloads new unread articles and removes those
//! that are no longer unread in Readeck.
//! The folder holds `<id>.epub` files plus `index.json` with the metadata for the list.

use crate::readeck::{Bookmark, Client};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Local file name of an article: the Readeck ID, so it maps back without a database.
pub fn epub_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.epub"))
}

/// Metadata kept next to the EPUBs so the list works offline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Article {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub site_name: String,
    pub created: String,
    #[serde(default)]
    pub reading_time: Option<u32>,
    /// Progress in Readeck (0..=100) at the last sync, e.g. read on the phone.
    #[serde(default)]
    pub read_progress: u32,
    /// Favourite in Readeck at the last sync.
    #[serde(default)]
    pub is_marked: bool,
}

impl From<&Bookmark> for Article {
    fn from(b: &Bookmark) -> Self {
        Self {
            id: b.id.clone(),
            title: b.title.clone(),
            site_name: b.site_name.clone(),
            created: b.created.clone(),
            reading_time: b.reading_time,
            read_progress: b.read_progress,
            is_marked: b.is_marked,
        }
    }
}

/// Local thumbnail (JPEG from Readeck), may be missing.
pub fn thumb_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.jpg"))
}

fn index_path(dir: &Path) -> PathBuf {
    dir.join("index.json")
}

/// Articles from the index whose EPUB exists locally, newest first.
pub fn local_articles(dir: &Path) -> Vec<Article> {
    let mut list: Vec<Article> = std::fs::read(index_path(dir))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    list.retain(|a| epub_path(dir, &a.id).exists());
    list.sort_by(|a, b| b.created.cmp(&a.created));
    list
}

fn write_index(dir: &Path, list: &[Article]) -> Result<()> {
    let tmp = dir.join("index.json.part");
    std::fs::write(&tmp, serde_json::to_vec_pretty(list)?)?;
    std::fs::rename(&tmp, index_path(dir))?;
    Ok(())
}

/// Updates the favourite flag of an article in the local index (the change itself is sent to
/// Readeck separately), so the list shows it right away and after the change was sent.
pub fn set_marked_local(dir: &Path, id: &str, marked: bool) -> Result<()> {
    let mut list = local_articles(dir);
    if let Some(a) = list.iter_mut().find(|a| a.id == id) {
        a.is_marked = marked;
        write_index(dir, &list)?;
    }
    Ok(())
}

/// Deletes the local files of an article (EPUB, thumbnail). Missing files are fine.
pub fn remove_local(dir: &Path, id: &str) {
    let _ = std::fs::remove_file(epub_path(dir, id));
    let _ = std::fs::remove_file(thumb_path(dir, id));
}

#[derive(Debug, Default)]
pub struct Report {
    pub downloaded: Vec<Bookmark>,
    pub already_present: usize,
    pub failed: Vec<(Bookmark, String)>,
    /// Local articles no longer unread in Readeck (archived or deleted there), now removed.
    pub removed: Vec<String>,
    /// Readeck's progress (0..=100) per unread article.
    pub server_progress: Vec<(String, u32)>,
}

/// Downloads every unread article that is not yet in `dir` and rewrites the index.
/// `progress(done, total, title)` is called before each download.
pub fn pull_new(
    client: &Client,
    dir: &Path,
    mut progress: impl FnMut(usize, usize, &str),
) -> Result<Report> {
    std::fs::create_dir_all(dir)?;
    let unread = client.unread_articles()?;
    let mut report = Report::default();

    report.server_progress = unread.iter().map(|b| (b.id.clone(), b.read_progress)).collect();

    // Readeck is authoritative: what is no longer unread there (archived or deleted, e.g. on the
    // phone or by our own clean-up) is removed from the device.
    for a in local_articles(dir) {
        if !unread.iter().any(|b| b.id == a.id) {
            remove_local(dir, &a.id);
            report.removed.push(a.id);
        }
    }
    let mut index: Vec<Article> = Vec::new();

    let missing: Vec<&Bookmark> = unread
        .iter()
        .filter(|b| {
            let present = epub_path(dir, &b.id).exists();
            if present {
                report.already_present += 1;
            }
            !present && b.has_article
        })
        .collect();
    let total = missing.len();
    for (i, b) in missing.into_iter().enumerate() {
        progress(i, total, &b.title);
        match client.download_epub(&b.id, &epub_path(dir, &b.id)) {
            Ok(_) => report.downloaded.push(b.clone()),
            Err(e) => report.failed.push((b.clone(), format!("{e:#}"))),
        }
    }

    // Thumbnails are optional: a failure only means no picture in the list.
    for b in unread.iter().filter(|b| epub_path(dir, &b.id).exists()) {
        let thumb = thumb_path(dir, &b.id);
        if let (false, Some(t)) = (thumb.exists(), &b.resources.thumbnail) {
            let _ = client.download_resource(&t.src, &thumb);
        }
    }

    index.extend(
        unread
            .iter()
            .filter(|b| epub_path(dir, &b.id).exists())
            .map(Article::from),
    );
    write_index(dir, &index)?;
    Ok(report)
}
