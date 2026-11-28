use serde::{Deserialize, Serialize};

pub const DEFAULT_THEME: &str = "Tokyo Night";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: DEFAULT_THEME.to_string(),
        }
    }
}

impl AppConfig {
    /// Parse a config from JSON, falling back to defaults on invalid input.
    /// File I/O belongs to the platform layer; core only owns the data shape.
    pub fn from_json(content: &str) -> Self {
        serde_json::from_str(content).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_uses_tokyo_night() {
        assert_eq!(AppConfig::default().theme, DEFAULT_THEME);
    }

    #[test]
    fn round_trips_theme() {
        let config = AppConfig {
            theme: "Catppuccin".to_string(),
        };
        let json = config.to_json();
        assert_eq!(AppConfig::from_json(&json), config);
    }

    #[test]
    fn invalid_json_falls_back_to_default() {
        assert_eq!(AppConfig::from_json("{not json"), AppConfig::default());
    }
}
