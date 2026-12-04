use std::path::PathBuf;

use crate::{
    config::AppConfig,
    scan::ScanEntry,
    types::{Item, RunCommand},
};

/// Discovers apps and extracts their icons. Implemented by each platform.
pub trait AppSource {
    fn scan(&self) -> Vec<ScanEntry>;
    fn extract_icons(&self, entries: &[ScanEntry]) -> Vec<(String, Option<PathBuf>)>;

    /// Fast-path startup hook: return previously cached entries (with any
    /// already-cached icon paths pre-populated) without walking the filesystem,
    /// so the UI can paint immediately while [`scan`](Self::scan) validates in
    /// the background.
    fn load_cached_scan(&self) -> Option<Vec<ScanEntry>> {
        None
    }
}

/// Launches commands and URLs, and shows/hides the launcher window.
pub trait AppLauncher {
    fn launch(&self, command: &RunCommand) -> Result<(), String>;
    fn open_url(&self, url: &str) -> Result<(), String>;
    fn show_window(&self);
    fn hide_window(&self);
}

/// Reads and writes user settings and favorites.
pub trait SettingsStore {
    fn load_config(&self) -> AppConfig;
    fn save_config(&self, config: &AppConfig);
    fn load_favorites(&self) -> Vec<Item>;
    fn save_favorites(&self, favorites: &[Item]);
}

/// Resolves paths to assets shipped alongside the application.
pub trait AssetLocator {
    fn asset_path(&self, relative: &str) -> Option<PathBuf>;
}

/// System tray integration. No-op on platforms that have no tray.
pub trait TrayService {
    fn start(&self);
}

/// Login-item integration. No-op on platforms without startup settings.
pub trait StartupService {
    fn apply(&self);
    fn is_enabled(&self) -> bool;
    fn toggle(&self) -> Option<bool>;
}

/// All capabilities the UI needs from its host platform.
pub trait Platform:
    AppSource + AppLauncher + SettingsStore + AssetLocator + TrayService + StartupService
{
}

impl<T> Platform for T where
    T: AppSource + AppLauncher + SettingsStore + AssetLocator + TrayService + StartupService
{
}
