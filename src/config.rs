use crate::utils::get_load_path;
use popmax_core::config::AppConfig;
use std::fs;

/// Load the config from the platform's settings directory, falling back to
/// defaults when the file is missing or invalid.
pub fn load() -> AppConfig {
    let Some(mut path) = get_load_path() else {
        return AppConfig::default();
    };
    path.push("config.json");

    if let Ok(content) = fs::read_to_string(&path) {
        return AppConfig::from_json(&content);
    }
    AppConfig::default()
}

pub fn save(config: &AppConfig) {
    let Some(mut path) = get_load_path() else {
        return;
    };
    let _ = fs::create_dir_all(&path);
    path.push("config.json");
    let _ = fs::write(&path, config.to_json());
}
