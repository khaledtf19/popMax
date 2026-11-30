//! Platform-independent building blocks for PopMax.
//!
//! This crate owns the data model and pure logic only. It must not depend on
//! GPUI, Windows APIs, the filesystem layout, or process launching. Platform
//! crates adapt those capabilities to the core types.

pub mod bangs;
pub mod config;
pub mod favorites;
pub mod ports;
pub mod scan;
pub mod search;
pub mod selection;
pub mod types;

pub use scan::ScanEntry;
pub use types::{HotkeyEvent, Item, Kind, RunCommand};
