//! Browser implementation of the PopMax platform ports.
//!
//! The browser has no Start Menu, tray, global hotkey or process launching, so
//! those capabilities are either simulated with a seeded app list or no-ops.

use std::{cell::RefCell, path::PathBuf};

use popmax_core::{
    Item, RunCommand, ScanEntry,
    config::AppConfig,
    ports::{AppLauncher, AppSource, AssetLocator, SettingsStore, StartupService, TrayService},
};

#[derive(Debug, Default)]
pub struct WebPlatform {
    config: RefCell<AppConfig>,
    favorites: RefCell<Vec<Item>>,
}

impl WebPlatform {
    pub fn new() -> Self {
        Self {
            config: RefCell::new(AppConfig::default()),
            favorites: RefCell::new(Self::default_favorites()),
        }
    }

    fn default_favorites() -> Vec<Item> {
        vec![
            Item::app("claude-code", "Claude Code"),
            Item::app("chatgpt", "ChatGPT"),
            Item::app("zed", "Zed"),
            Item::app("zen", "Zen"),
        ]
    }

    fn seeded_apps() -> Vec<ScanEntry> {
        [
            ("claude-code", "Claude Code"),
            ("chatgpt", "ChatGPT"),
            ("discord", "Discord"),
            ("chrome", "Google Chrome"),
            ("obsidian", "Obsidian"),
            ("zed", "Zed"),
            ("zen", "Zen"),
        ]
        .into_iter()
        .map(|(id, name)| ScanEntry {
            item: Item::app(id, name),
            icon_location: PathBuf::new(),
            icon_index: 0,
        })
        .collect()
    }
}

impl AppSource for WebPlatform {
    fn scan(&self) -> Vec<ScanEntry> {
        Self::seeded_apps()
    }

    fn extract_icons(&self, _entries: &[ScanEntry]) -> Vec<(String, Option<PathBuf>)> {
        Vec::new()
    }

    fn load_cached_scan(&self) -> Option<Vec<ScanEntry>> {
        Some(Self::seeded_apps())
    }
}

impl AppLauncher for WebPlatform {
    fn launch(&self, _command: &RunCommand) -> Result<(), String> {
        Err("launching local apps is not available in the browser".to_string())
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        #[cfg(target_family = "wasm")]
        {
            let window = web_sys::window().ok_or_else(|| "no browser window".to_string())?;
            window
                .open_with_url(url)
                .map_err(|err| format!("failed to open URL: {err:?}"))?;
            Ok(())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let _ = url;
            Ok(())
        }
    }

    fn show_window(&self) {}

    fn hide_window(&self) {}
}

impl SettingsStore for WebPlatform {
    fn load_config(&self) -> AppConfig {
        self.config.borrow().clone()
    }

    fn save_config(&self, config: &AppConfig) {
        *self.config.borrow_mut() = config.clone();
    }

    fn load_favorites(&self) -> Vec<Item> {
        self.favorites.borrow().clone()
    }

    fn save_favorites(&self, favorites: &[Item]) {
        *self.favorites.borrow_mut() = favorites.to_vec();
    }
}

impl AssetLocator for WebPlatform {
    fn asset_path(&self, _relative: &str) -> Option<PathBuf> {
        None
    }
}

impl TrayService for WebPlatform {
    fn start(&self) {}
}

impl StartupService for WebPlatform {
    fn apply(&self) {}

    fn is_enabled(&self) -> bool {
        false
    }

    fn toggle(&self) -> Option<bool> {
        None
    }
}
