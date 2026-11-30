use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::types::Item;

/// A discovered app plus the data a platform needs to extract its icon later.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanEntry {
    pub item: Item,
    pub icon_location: PathBuf,
    pub icon_index: i32,
}
