#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use crate::platform::{acquire_single_instance, platform, show_existing_instance};
use popmax_core::ports::{StartupService, TrayService};

mod platform;

fn main() {
    let Some(_single_instance) = acquire_single_instance() else {
        show_existing_instance();
        return;
    };

    let (hotkey_thread, hotkey_rx) = crate::platform::hotkey::start();
    platform().apply();
    platform().start();

    popmax_ui::init_platform(platform());
    popmax_ui::run(hotkey_rx);

    hotkey_thread.join().ok();
}
