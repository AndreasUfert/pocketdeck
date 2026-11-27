//! Partial reading progress from the firmware reader's cache
//! (/mnt/ext1/system/state/cache/reader/<hash>/, see docs/firmware-notes.md).
//!
//! The firmware writes the current page there whenever the reader is left, but keeps only the
//! last few books and the hash cannot be derived from the file. So the app correlates by time:
//! after returning from a book it opened, the newest cache entry is that book. The result is kept
//! by `tracking` in progress.json (with the hash, to refresh it while the entry still exists).

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::SystemTime;

pub const READER_CACHE: &str = "/mnt/ext1/system/state/cache/reader";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub hash: String,
    /// Current page, 1-based.
    pub page: u32,
    pub pages: u32,
}

impl Entry {
    pub fn progress(&self) -> f32 {
        if self.pages <= 1 {
            return 0.0;
        }
        let p = (self.page.saturating_sub(1)) as f32 / (self.pages - 1) as f32;
        p.clamp(0.0, 1.0)
    }
}

fn cfg_value(path: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix('=').map(|v| v.trim().to_string()))
}

/// Reads page and page count of one cache entry.
pub fn read_entry(cache: &Path, hash: &str) -> Option<Entry> {
    let dir = cache.join(hash);
    let page = cfg_value(&dir.join("pages.cfg"), "0.page_number")?.parse().ok()?;
    let pages = cfg_value(&dir.join("settings.cfg"), "page_count")?.parse().ok()?;
    Some(Entry { hash: hash.to_string(), page, pages })
}

/// The cache entry whose position.cfg changed last, if that was at or after `since`.
pub fn newest_since(cache: &Path, since: SystemTime) -> Option<Entry> {
    let mut best: Option<(SystemTime, String)> = None;
    for e in std::fs::read_dir(cache).ok()?.flatten() {
        let hash = e.file_name().to_string_lossy().into_owned();
        if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let Ok(mtime) = e.path().join("position.cfg").metadata().and_then(|m| m.modified()) else {
            continue;
        };
        if mtime >= since && best.as_ref().is_none_or(|(t, _)| mtime > *t) {
            best = Some((mtime, hash));
        }
    }
    read_entry(cache, &best?.1)
}
