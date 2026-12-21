//! App settings, kept in `%APPDATA%\ValorantTracker\settings.json` (always there, even
//! when matches are saved somewhere else).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::storage::Store;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Where matches are saved; None = the default folder.
    pub data_dir: Option<String>,
    /// When started with Windows, stay in the tray instead of opening the window.
    pub start_minimized: bool,
    /// Closing the window keeps the app running in the tray (so matches keep saving).
    pub close_to_tray: bool,
    /// Open the live match window automatically when a match starts.
    pub live_window: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { data_dir: None, start_minimized: true, close_to_tray: true, live_window: true }
    }
}

impl Settings {
    fn path() -> PathBuf {
        Store::default_dir().join("settings.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn data_dir(&self) -> PathBuf {
        self.data_dir.as_ref().map(PathBuf::from).unwrap_or_else(Store::default_dir)
    }
}
