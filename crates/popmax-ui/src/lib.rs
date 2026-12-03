//! GPUI views for PopMax.
//!
//! This crate depends only on `popmax-core` and `gpui-kit`. Platform
//! capabilities are injected through `popmax_core::ports::Platform`.

pub mod components;
pub mod launcher;
pub mod load_themes;

mod consts;

use crossbeam_channel::Receiver;
use gpui_kit::component::Root;
use gpui_kit::*;
use popmax_core::HotkeyEvent;

use launcher::{
    Cancel, Confirm, FocusSearch, LauncherState, SelectNext, SelectPrev, ToggleFavorite,
    ToggleThemes,
};

/// Where the injected platform lives.
///
/// Native GPUI runs views on several threads, so the platform must be in a
/// process-wide store. The browser platform is single-threaded and is not
/// `Sync`, so WASM keeps it in thread-local storage instead.
#[cfg(not(target_family = "wasm"))]
mod platform_store {
    use std::sync::OnceLock;

    use popmax_core::ports::Platform;

    static PLATFORM: OnceLock<&'static (dyn Platform + Send + Sync)> = OnceLock::new();

    pub fn init(platform: &'static (dyn Platform + Send + Sync)) {
        let _ = PLATFORM.set(platform);
    }

    pub fn get() -> &'static dyn Platform {
        *PLATFORM
            .get()
            .expect("popmax-ui: platform has not been initialised")
    }
}

#[cfg(target_family = "wasm")]
mod platform_store {
    use std::cell::Cell;

    use popmax_core::ports::Platform;

    thread_local! {
        static PLATFORM: Cell<Option<&'static dyn Platform>> = const { Cell::new(None) };
    }

    pub fn init(platform: &'static dyn Platform) {
        PLATFORM.set(Some(platform));
    }

    pub fn get() -> &'static dyn Platform {
        PLATFORM
            .get()
            .expect("popmax-ui: platform has not been initialised")
    }
}

pub use platform_store::{get as platform, init as init_platform};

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
            KeyBinding::new("ctrl-t", ToggleThemes, None),
        ]);

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(consts::WINDOW_WIDTH), px(consts::WINDOW_HEIGHT)),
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
