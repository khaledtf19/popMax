use popmax_core::{Item, config::AppConfig};
use std::fs;

use crate::utils::get_load_path;

fn settings_file(name: &str) -> Option<std::path::PathBuf> {
    Some(get_load_path()?.join(name))
}

pub fn load_config() -> AppConfig {
    settings_file("config.json")
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|content| AppConfig::from_json(&content))
        .unwrap_or_default()
}

pub fn save_config(config: &AppConfig) {
    let Some(path) = settings_file("config.json") else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, config.to_json());
}

pub fn load_favorites() -> Vec<Item> {
    settings_file("favorites.json")
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_default()
}

pub fn save_favorites(favorites: &[Item]) {
    let Some(path) = settings_file("favorites.json") else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(content) = serde_json::to_string(favorites) {
        let _ = fs::write(path, content);
    }
}
