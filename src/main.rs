#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui_kit::component::Root;
use gpui_kit::*;

use crate::launcher::{
    Cancel, Confirm, FocusSearch, LauncherState, SelectNext, SelectPrev, ToggleFavorite,
};
use crate::platform::{acquire_single_instance, platform, show_existing_instance};
use popmax_core::ports::{StartupService, TrayService};

mod bangs;
pub mod components;
pub mod consts;
mod launcher;
mod load_themes;
mod platform;
pub mod types;

const APP_TITLE: &str = consts::APP_NAME;

fn main() {
    let Some(_single_instance) = acquire_single_instance() else {
        show_existing_instance();
        return;
    };

    let (hotkey_thread, hotkey_rx) = crate::platform::hotkey::start();
    platform().apply();
    platform().start();

    let app = gpui_kit::platform::application().with_assets(gpui_kit::assets::Assets);

    app.run(move |cx| {
        // This must be called before using any GPUI Component features.
        gpui_kit::component::init(cx);
        load_themes::init(cx);

        cx.bind_keys([
            KeyBinding::new("down", SelectNext, None),
            KeyBinding::new("up", SelectPrev, None),
            KeyBinding::new("enter", Confirm, None),
            KeyBinding::new("escape", Cancel, None),
            KeyBinding::new("ctrl-d", ToggleFavorite, None),
            KeyBinding::new("ctrl-k", FocusSearch, None),
        ]);

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(600.0), px(500.0)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_TITLE.into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                focus: true,
                show: true,
                kind: WindowKind::Normal,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                display_id: None,
                window_background: WindowBackgroundAppearance::Transparent,
                app_id: None,
                window_min_size: None,
                window_decorations: Some(WindowDecorations::Client),
                icon: None,
                tabbing_identifier: None,
                app_owns_titlebar_drag: false,
                inactive_frame_interval: None,
            },
            |window, cx| {
                let view = cx.new(|cx| LauncherState::new(window, cx, hotkey_rx));

                cx.new(|cx| Root::new(view, window, cx))
            },
        )
        .expect("Failed to open window");
    });
    hotkey_thread.join().ok();
}
