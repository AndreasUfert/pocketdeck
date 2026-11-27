//! Reading progress the firmware keeps for books outside the library.
//! Source: /mnt/ext1/system/config/books.db (see docs/firmware-notes.md).
//!
//! books.db is a WAL database: even a read-only open creates -wal/-shm files next to it.
//! To never write next to the firmware's files, we copy the database (plus -wal/-shm if
//! present) into our own directory and open only the copy.

use anyhow::{Context, Result};
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::Path;

pub const BOOKS_DB: &str = "/mnt/ext1/system/config/books.db";

/// Progress (0.0 ..= 1.0) per Readeck ID for EPUBs in `dir`, e.g. "/mnt/ext1/.readeck".
/// `work` is a directory of ours for the copy. Articles never opened are missing from the map.
pub fn read_progress(db: &Path, dir: &str, work: &Path) -> Result<HashMap<String, f32>> {
    std::fs::create_dir_all(work)?;
    let copy = work.join("books.db");
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(work.join(format!("books.db{suffix}")));
    }
    // Plain read + write: std::fs::copy also copies permissions, which FAT rejects (EPERM).
    let raw = |src: &Path, dst: &Path| -> Result<()> {
        let bytes = std::fs::read(src).with_context(|| format!("read {}", src.display()))?;
        std::fs::write(dst, bytes).with_context(|| format!("write {}", dst.display()))
    };
    raw(db, &copy)?;
    for suffix in ["-wal", "-shm"] {
        let src = db.with_file_name(format!("books.db{suffix}"));
        if src.exists() {
            raw(&src, &work.join(format!("books.db{suffix}")))?;
        }
    }

    let conn = Connection::open(&copy)?;
    let path = format!("{}/", dir.trim_end_matches('/'));
    let mut stmt = conn.prepare(
        "SELECT f.Name, t.Val FROM Files f
           JOIN Paths p ON p.OID = f.PathID
           JOIN Tags t ON t.ItemID = f.BookID
           JOIN TagNames n ON n.OID = t.TagID
          WHERE p.Path = ?1 AND n.TagName = 'doc.read_progress'",
    )?;
    let rows = stmt.query_map([path], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = HashMap::new();
    for row in rows {
        let (name, val) = row?;
        if let (Some(id), Ok(p)) = (name.strip_suffix(".epub"), val.trim().parse::<f32>()) {
            out.insert(id.to_string(), p.clamp(0.0, 1.0));
        }
    }
    Ok(out)
}
