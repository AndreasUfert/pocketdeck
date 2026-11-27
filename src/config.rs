//! App configuration (config.json next to the token). No built-in server: it is entered in the
//! app or provided as a file.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    /// Base URL of the Readeck instance, e.g. "https://readeck.example.org".
    #[serde(default)]
    pub server: Option<String>,
    /// Readeck user name of the stored token, for display only.
    #[serde(default)]
    pub user: Option<String>,
}

fn path(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

impl Config {
    pub fn load(dir: &Path) -> Self {
        std::fs::read(path(dir))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join("config.json.part");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path(dir))?;
        Ok(())
    }
}

/// Normalizes user input: trims, adds https:// if no scheme, drops trailing slashes and "/api".
pub fn normalize_server(input: &str) -> Option<String> {
    let mut s = input.trim().to_string();
    if s.is_empty() {
        return None;
    }
    if !s.contains("://") {
        s = format!("https://{s}");
    }
    let mut s = s.trim_end_matches('/').to_string();
    if let Some(stripped) = s.strip_suffix("/api") {
        s = stripped.to_string();
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::normalize_server;

    #[test]
    fn normalizes() {
        assert_eq!(normalize_server(" readeck.example.org/ ").as_deref(), Some("https://readeck.example.org"));
        assert_eq!(normalize_server("http://host:8000/api").as_deref(), Some("http://host:8000"));
        assert_eq!(normalize_server("   "), None);
    }
}
