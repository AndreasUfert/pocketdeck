//! Reading progress per article: "the last position counts".
//!
//! - Local: the page where the reader was left (from the reader cache, see `readercache`).
//!   Leaving a book on its last page means read (100 %); leaving it earlier means partly read,
//!   even if the end was visited in between (e.g. to look at the sources).
//! - Readeck: every local change is reported, also downwards. A value that changed in Readeck
//!   since we last reported or saw it (e.g. read on the phone) is taken over.
//!
//! - Clean-up: an article read (100 %) for longer than a grace period is archived in Readeck and
//!   then removed from the device by the next sync (Readeck is authoritative).
//!
//! Stored in progress.json next to the articles.

use crate::readeck::Client;
use crate::readercache::{self, Entry};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Track {
    /// Reader cache entry, to pick up changes while it is still cached.
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default)]
    pub page: u32,
    #[serde(default)]
    pub pages: u32,
    /// Current progress in percent, shown in the list.
    #[serde(default)]
    pub percent: u32,
    /// Last value Readeck has (sent by us or seen at a sync); None = never synced.
    #[serde(default)]
    pub reported: Option<u32>,
    /// Unix time since when the article counts as read (100 %); None while not read.
    #[serde(default)]
    pub read_since: Option<u64>,
    /// Favourite set or cleared on the device and not yet sent to Readeck.
    #[serde(default)]
    pub mark: Option<bool>,
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Track {
    /// Keeps read_since in line with percent.
    fn update_read_since(&mut self) {
        if self.percent >= 100 {
            self.read_since.get_or_insert_with(now);
        } else {
            self.read_since = None;
        }
    }
}

pub struct Tracking {
    path: PathBuf,
    pub tracks: HashMap<String, Track>,
}

fn percent_of(e: &Entry) -> u32 {
    (e.progress() * 100.0).round() as u32
}

impl Tracking {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("progress.json");
        let mut tracks: HashMap<String, Track> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // Older files only had hash/page/pages.
        for t in tracks.values_mut() {
            if t.percent == 0 && t.pages > 0 && t.reported.is_none() {
                t.percent = percent_of(&Entry { hash: String::new(), page: t.page, pages: t.pages });
            }
        }
        Self { path, tracks }
    }

    pub fn save(&self) -> Result<()> {
        let tmp = self.path.with_extension("part");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.tracks)?)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    fn set_local(&mut self, id: &str, e: &Entry) {
        let t = self.tracks.entry(id.to_string()).or_default();
        t.hash = Some(e.hash.clone());
        t.page = e.page;
        t.pages = e.pages;
        t.percent = percent_of(e);
        t.update_read_since();
    }

    /// The article was just left in the reader at this cache entry.
    pub fn record_read(&mut self, id: &str, e: &Entry) {
        self.set_local(id, e);
    }

    /// Picks up pages changed in the reader cache (e.g. book opened outside the app).
    pub fn refresh_from_cache(&mut self, cache: &Path) -> bool {
        let mut changed = Vec::new();
        for (id, t) in &self.tracks {
            if let Some(h) = &t.hash {
                if let Some(e) = readercache::read_entry(cache, h) {
                    if e.page != t.page || e.pages != t.pages {
                        changed.push((id.clone(), e));
                    }
                }
            }
        }
        let any = !changed.is_empty();
        for (id, e) in changed {
            self.set_local(&id, &e);
        }
        any
    }

    /// Takes over progress from Readeck (`server` = id -> read_progress of unread articles).
    pub fn apply_server(&mut self, server: &[(String, u32)]) {
        for (id, s) in server {
            match self.tracks.get_mut(id) {
                None if *s > 0 => {
                    let mut t = Track { percent: *s, reported: Some(*s), ..Default::default() };
                    t.update_read_since();
                    self.tracks.insert(id.clone(), t);
                }
                None => {}
                Some(t) => {
                    let in_sync = t.reported == Some(t.percent);
                    if t.reported == Some(*s) {
                        continue;
                    }
                    if in_sync || t.reported.is_none() && t.percent == *s {
                        // Changed elsewhere (or first time seen): Readeck's value counts.
                        t.percent = *s;
                        t.reported = Some(*s);
                        t.update_read_since();
                    }
                    // Otherwise a local change is not reported yet; it wins and is sent next.
                }
            }
        }
    }

    /// Changes not yet in Readeck.
    pub fn pending(&self) -> Vec<(String, u32)> {
        self.tracks
            .iter()
            .filter(|(_, t)| t.reported != Some(t.percent) && (t.reported.is_some() || t.percent > 0))
            .filter(|(_, t)| t.read_since != Some(0) || t.percent > 0)
            .map(|(id, t)| (id.clone(), t.percent))
            .collect()
    }

    /// Favourite changes not yet in Readeck.
    pub fn pending_marks(&self) -> Vec<(String, bool)> {
        self.tracks.iter().filter_map(|(id, t)| t.mark.map(|m| (id.clone(), m))).collect()
    }

    /// Anything to send to Readeck (progress or favourites).
    pub fn has_pending(&self) -> bool {
        !self.pending().is_empty() || !self.pending_marks().is_empty()
    }

    /// Sets or clears the favourite on the device; sent with the next push.
    pub fn set_mark(&mut self, id: &str, marked: bool) {
        self.tracks.entry(id.to_string()).or_default().mark = Some(marked);
    }

    /// Favourite state as shown: a change not yet sent wins over Readeck's value.
    pub fn marked(&self, id: &str, in_readeck: bool) -> bool {
        self.tracks.get(id).and_then(|t| t.mark).unwrap_or(in_readeck)
    }

    /// Sends pending changes; returns (sent, failed).
    pub fn push(&mut self, client: &Client) -> (usize, usize) {
        let (mut sent, mut failed) = (0, 0);
        for (id, marked) in self.pending_marks() {
            match client.set_marked(&id, marked) {
                Ok(()) => {
                    if let Some(t) = self.tracks.get_mut(&id) {
                        t.mark = None;
                    }
                    sent += 1;
                }
                Err(e) if is_not_found(&e) => {
                    self.tracks.remove(&id);
                }
                Err(_) => failed += 1,
            }
        }
        for (id, percent) in self.pending() {
            match client.set_read_progress(&id, percent) {
                Ok(()) => {
                    if let Some(t) = self.tracks.get_mut(&id) {
                        t.reported = Some(percent);
                    }
                    sent += 1;
                }
                Err(e) if is_not_found(&e) => {
                    self.tracks.remove(&id);
                }
                Err(_) => failed += 1,
            }
        }
        (sent, failed)
    }

    /// Articles read for longer than `grace_secs`, to be archived.
    pub fn due_for_archive(&self, grace_secs: u64) -> Vec<String> {
        let now = now();
        self.tracks
            .iter()
            .filter(|(_, t)| t.read_since.is_some_and(|since| now.saturating_sub(since) >= grace_secs))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Marks an article to be archived at the next sync (or right away by the caller).
    pub fn archive_now(&mut self, id: &str) {
        let t = self.tracks.entry(id.to_string()).or_default();
        t.read_since = Some(0);
    }

    /// Marks an article as unread again (reported to Readeck as 0 %).
    pub fn mark_unread(&mut self, id: &str) {
        let t = self.tracks.entry(id.to_string()).or_default();
        t.percent = 0;
        t.read_since = None;
        if t.reported.is_none() {
            // Make sure Readeck hears about it even if it never had a value from us.
            t.reported = Some(u32::MAX);
        }
    }

    pub fn forget(&mut self, id: &str) {
        self.tracks.remove(id);
    }

    /// Progress (0.0 ..= 1.0) per article for display.
    pub fn progress(&self) -> HashMap<String, f32> {
        self.tracks.iter().map(|(id, t)| (id.clone(), t.percent as f32 / 100.0)).collect()
    }
}

fn is_not_found(e: &anyhow::Error) -> bool {
    e.chain()
        .any(|c| matches!(c.downcast_ref::<ureq::Error>(), Some(ureq::Error::Status(404, _))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(dir: &str) -> Tracking {
        Tracking { path: PathBuf::from(dir).join("p.json"), tracks: HashMap::new() }
    }
    fn e(page: u32, pages: u32) -> Entry {
        Entry { hash: "h".into(), page, pages }
    }

    #[test]
    fn last_position_counts() {
        let mut tr = t("/tmp");
        tr.record_read("a", &e(5, 5)); // peeked at the end
        assert_eq!(tr.tracks["a"].percent, 100);
        tr.record_read("a", &e(3, 5)); // went back and left there
        assert_eq!(tr.tracks["a"].percent, 50);
        assert_eq!(tr.pending(), vec![("a".to_string(), 50)]);
    }

    #[test]
    fn read_grace_and_unread() {
        let mut tr = t("/tmp");
        tr.record_read("a", &e(5, 5));
        assert!(tr.tracks["a"].read_since.is_some());
        assert!(tr.due_for_archive(7 * 86400).is_empty());
        tr.tracks.get_mut("a").unwrap().read_since = Some(now() - 8 * 86400);
        assert_eq!(tr.due_for_archive(7 * 86400), vec!["a".to_string()]);
        tr.mark_unread("a");
        assert!(tr.due_for_archive(0).is_empty());
        assert_eq!(tr.pending(), vec![("a".to_string(), 0)]);
        tr.archive_now("b");
        assert_eq!(tr.due_for_archive(7 * 86400), vec!["b".to_string()]);
    }

    #[test]
    fn favourite_is_pending_until_sent() {
        let mut tr = t("/tmp");
        assert!(!tr.marked("a", false));
        tr.set_mark("a", true);
        assert!(tr.marked("a", false), "local change wins");
        assert!(tr.has_pending());
        assert!(tr.pending().is_empty(), "no progress to send");
        assert!(tr.due_for_archive(0).is_empty(), "a favourite alone is not read");
        tr.tracks.get_mut("a").unwrap().mark = None; // as if sent
        assert!(!tr.has_pending());
        assert!(tr.marked("a", true));
    }

    #[test]
    fn server_change_is_taken_over_unless_local_is_newer() {
        let mut tr = t("/tmp");
        tr.record_read("a", &e(3, 5)); // 50 %, not sent
        tr.apply_server(&[("a".into(), 20)]);
        assert_eq!(tr.tracks["a"].percent, 50, "unsent local change wins");
        tr.tracks.get_mut("a").unwrap().reported = Some(50); // as if pushed
        tr.apply_server(&[("a".into(), 80)]); // read further on the phone
        assert_eq!(tr.tracks["a"].percent, 80);
        assert!(tr.pending().is_empty());
        tr.apply_server(&[("b".into(), 30)]);
        assert_eq!(tr.tracks["b"].percent, 30);
    }
}
