//! Windows implementation of the PopMax platform ports.

pub mod autostart;
pub mod config_io;
pub mod consts;
pub mod hotkey;
pub mod scanner;
pub mod tray;
pub mod utils;
pub mod windows_icons;

use std::path::PathBuf;

use popmax_core::{
    Item, RunCommand, ScanEntry,
    config::AppConfig,
    ports::{AppLauncher, AppSource, AssetLocator, SettingsStore, StartupService, TrayService},
};
use widestring::u16cstr;
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{FindWindowW, SW_HIDE, SW_SHOW, SetForegroundWindow, ShowWindow},
    },
    core::PCWSTR,
};

#[derive(Debug, Default)]
pub struct WindowsPlatform;

impl AppSource for WindowsPlatform {
    fn scan(&self) -> Vec<ScanEntry> {
        scanner::scan_apps_fast()
    }

    fn extract_icons(&self, entries: &[ScanEntry]) -> Vec<(String, Option<PathBuf>)> {
        scanner::extract_icons_batch(entries)
    }
}

impl AppLauncher for WindowsPlatform {
    fn launch(&self, command: &RunCommand) -> Result<(), String> {
        std::process::Command::new(&command.command)
            .args(&command.args)
            .spawn()
            .map(|_| ())
            .map_err(|err| err.to_string())
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        webbrowser::open(url).map_err(|err| err.to_string())
    }

    fn show_window(&self) {
        if let Ok(hwnd) = find_window() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }

    fn hide_window(&self) {
        if let Ok(hwnd) = find_window() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

impl SettingsStore for WindowsPlatform {
    fn load_config(&self) -> AppConfig {
        config_io::load_config()
    }

    fn save_config(&self, config: &AppConfig) {
        config_io::save_config(config);
    }

    fn load_favorites(&self) -> Vec<Item> {
        config_io::load_favorites()
    }

    fn save_favorites(&self, favorites: &[Item]) {
        config_io::save_favorites(favorites);
    }
}

impl AssetLocator for WindowsPlatform {
    fn asset_path(&self, relative: &str) -> Option<PathBuf> {
        utils::asset_path(relative)
    }
}

impl TrayService for WindowsPlatform {
    fn start(&self) {
        tray::start();
    }
}

impl StartupService for WindowsPlatform {
    fn apply(&self) {
        autostart::apply_startup_setting();
    }

    fn is_enabled(&self) -> bool {
        autostart::is_enabled()
    }

    fn toggle(&self) -> Option<bool> {
        autostart::toggle_startup()
    }
}

fn find_window() -> windows::core::Result<windows::Win32::Foundation::HWND> {
    unsafe { FindWindowW(None, PCWSTR(u16cstr!(consts::APP_NAME).as_ptr())) }
}

/// Named mutex guard for the single-instance check.
pub struct SingleInstance(HANDLE);

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn acquire_single_instance() -> Option<SingleInstance> {
    let mutex = unsafe {
        CreateMutexW(
            None,
            false,
            PCWSTR(u16cstr!("Local\\PopMax.SingleInstance").as_ptr()),
        )
        .expect("Failed to create PopMax single-instance mutex")
    };

    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(mutex);
        }
        None
    } else {
        Some(SingleInstance(mutex))
    }
}

pub fn show_existing_instance() {
    if let Ok(hwnd) = find_window() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}
