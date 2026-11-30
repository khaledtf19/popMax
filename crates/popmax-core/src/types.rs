use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCommand {
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub icon_path: Option<PathBuf>,
    pub running_command: Option<RunCommand>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Command,
    App,
    /// Virtual item for a bang search shortcut (e.g. `!g query`)
    Search,
}

/// Platform-level input events forwarded to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    ToggleLauncher,
}

impl Item {
    /// A minimal item, useful for tests and platform adapters that only know a name.
    pub fn app(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: Kind::App,
            icon_path: None,
            running_command: None,
        }
    }
}
