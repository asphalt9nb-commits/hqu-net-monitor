use crate::models::{AppConfig, TrafficSnapshot, UsageHistory};
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Storage {
    dir: PathBuf,
}

impl Storage {
    pub fn new(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        Self { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    fn cache_path(&self) -> PathBuf {
        self.dir.join("state_cache.json")
    }

    fn history_path(&self) -> PathBuf {
        self.dir.join("history.json")
    }

    pub fn credentials_path(&self) -> PathBuf {
        self.dir.join("credentials.bin")
    }

    pub fn load_config(&self) -> AppConfig {
        read_json(&self.config_path()).unwrap_or_default()
    }

    pub fn save_config(&self, config: &AppConfig) -> std::io::Result<()> {
        write_json_atomic(&self.config_path(), config)
    }

    pub fn load_cached_snapshot(&self) -> Option<TrafficSnapshot> {
        read_json(&self.cache_path())
    }

    pub fn save_cached_snapshot(&self, snap: &TrafficSnapshot) -> std::io::Result<()> {
        write_json_atomic(&self.cache_path(), snap)
    }

    pub fn load_history(&self) -> UsageHistory {
        read_json(&self.history_path()).unwrap_or_default()
    }

    pub fn save_history(&self, history: &UsageHistory) -> std::io::Result<()> {
        write_json_atomic(&self.history_path(), history)
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_json_atomic<T: Serialize>(path: &Path, val: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    let json = serde_json::to_string_pretty(val)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_storage_roundtrip() {
        let dir = tempdir().unwrap();
        let store = Storage::new(dir.path().to_path_buf());

        let mut cfg = AppConfig::default();
        cfg.refresh_interval_minutes = 12;
        cfg.warning_gb = 15.0;
        store.save_config(&cfg).unwrap();

        let loaded = store.load_config();
        assert_eq!(loaded.refresh_interval_minutes, 12);
        assert!((loaded.warning_gb - 15.0).abs() < 0.001);

        let snap = TrafficSnapshot::demo_snapshot();
        store.save_cached_snapshot(&snap).unwrap();
        let loaded_snap = store.load_cached_snapshot().unwrap();
        assert!((loaded_snap.remaining_gb() - snap.remaining_gb()).abs() < 0.001);
    }
}
