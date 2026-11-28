//! Browser entry point for the PopMax UI.
//!
//! Build for `wasm32-unknown-unknown` and load the generated bindings from an
//! HTML page that provides a canvas and a mount point.

use std::{borrow::Cow, cell::RefCell, rc::Rc, sync::Arc};

use gpui_kit::component::Root;
use gpui_kit::component::theme::Theme;
use gpui_kit::{App, Application, ApplicationHandle, WindowOptions, prelude::*, *};
use popmax_platform_web::WebPlatform as AppPlatform;
use popmax_ui::launcher::LauncherState;
use wasm_bindgen::prelude::*;

thread_local! {
    static APPLICATION: RefCell<Option<ApplicationHandle>> = const { RefCell::new(None) };
}

#[cfg(target_family = "wasm")]
fn web_application() -> Application {
    use gpui_kit::web::{CanvasFontFallback, WebBackendPreference, WebPlatform};

    let platform = Rc::new(WebPlatform::new_with_backend_and_font_fallback(
        false,
        WebBackendPreference::Auto,
        CanvasFontFallback::EmojiAndCjk,
    ));
    let http_client = Arc::new(platform.fetch_http_client());
    Application::with_platform(platform).with_http_client(http_client)
}

/// Start the launcher inside the browser page.
#[wasm_bindgen]
pub fn run(asset_endpoint: Option<String>) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let asset_endpoint = asset_endpoint.unwrap_or_default();

    #[cfg(target_family = "wasm")]
    {
        gpui_kit::platform::web_init();
        let app = web_application().with_assets(gpui_kit::assets::Assets::new(asset_endpoint));

        let platform: &'static AppPlatform = Box::leak(Box::new(AppPlatform::new()));
        popmax_ui::init_platform(platform);

        let launch = move |cx: &mut App| {
            popmax_ui::init(cx);

            // WASM has no installed font database: bundle the faces the UI uses.
            cx.text_system()
                .add_fonts(vec![
                    Cow::Borrowed(include_bytes!("../fonts/Inter-Regular.ttf").as_slice()),
                    Cow::Borrowed(include_bytes!("../fonts/JetBrainsMono-Regular.ttf").as_slice()),
                    Cow::Borrowed(include_bytes!("../fonts/IBMPlexSans-Regular.ttf").as_slice()),
                ])
                .expect("Failed to load bundled fonts");

            // Themes can name desktop-only font families; restore bundled ones.
            Theme::update(cx, |theme| {
                theme.font_family = "Inter".into();
                theme.mono_font_family = "JetBrains Mono".into();
            });

            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                let view = cx.new(|cx| LauncherState::new_web(window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            })
            .expect("Failed to open window");
            cx.activate(true);
        };

        APPLICATION.with(|application| {
            *application.borrow_mut() = Some(app.run_embedded(launch));
        });
    }

    Ok(())
}
