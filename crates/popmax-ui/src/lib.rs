//! GPUI views for PopMax.
//!
//! This crate depends only on `popmax-core` and `gpui-kit`. Platform
//! capabilities are injected through `popmax_core::ports::Platform`.

pub mod components;
pub mod launcher;
pub mod load_themes;

mod consts;

use std::cell::Cell;

use crossbeam_channel::Receiver;
use gpui_kit::component::Root;
use gpui_kit::*;
use popmax_core::{HotkeyEvent, ports::Platform};

use launcher::{
    Cancel, Confirm, FocusSearch, LauncherState, SelectNext, SelectPrev, ToggleFavorite,
};

thread_local! {
    static PLATFORM: Cell<Option<&'static dyn Platform>> = const { Cell::new(None) };
}

/// Install the platform implementation. Called once by the application shell.
pub fn init_platform(platform: &'static dyn Platform) {
    PLATFORM.set(Some(platform));
}

pub fn platform() -> &'static dyn Platform {
    PLATFORM
        .get()
        .expect("popmax-ui: platform has not been initialised")
}

/// Initialise GPUI component state and themes.
pub fn init(cx: &mut App) {
    gpui_kit::component::init(cx);
    load_themes::init(cx);
}

/// Build and run the GPUI application with the launcher window.
pub fn run(hotkey_rx: Receiver<HotkeyEvent>) {
    #[cfg(not(target_family = "wasm"))]
    let app = gpui_kit::platform::application().with_assets(gpui_kit::assets::Assets);
    #[cfg(target_family = "wasm")]
    let app = gpui_kit::platform::application().with_assets(gpui_kit::assets::Assets::new(""));

    app.run(move |cx| {
        init(cx);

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
                    title: Some(consts::APP_NAME.into()),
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
}
