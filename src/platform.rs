//! Wiring between the UI and the active platform implementation.
//!
//! UI code should only use the `popmax_core::ports` traits through `platform()`.
//! The concrete Windows implementation lives in `popmax-platform-windows`.

use popmax_platform_windows::WindowsPlatform;

pub use popmax_platform_windows::{acquire_single_instance, hotkey, show_existing_instance};

pub fn platform() -> &'static WindowsPlatform {
    static PLATFORM: WindowsPlatform = WindowsPlatform;
    &PLATFORM
}
