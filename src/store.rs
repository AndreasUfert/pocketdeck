//! Token storage in a directory (device: /mnt/ext1/system/config/pocketdeck).

use anyhow::{Context, Result};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub fn token_path(dir: &Path) -> PathBuf {
    dir.join("token")
}

pub fn save_token(dir: &Path, token: &str) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(token_path(dir))
        .with_context(|| format!("write {}", token_path(dir).display()))?;
    f.write_all(token.as_bytes())?;
    f.sync_all()?;
    Ok(())
}

/// Returns None when no token has been stored yet.
pub fn load_token(dir: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(token_path(dir)) {
        Ok(t) if !t.trim().is_empty() => Ok(Some(t.trim().to_string())),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).context("read token"),
    }
}
