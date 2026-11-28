use std::path::PathBuf;

use crate::{
    platform::platform,
    types::{Item, Kind},
};
use gpui_kit::component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    kbd::Kbd,
    label::Label,
};
use gpui_kit::*;
use popmax_core::ports::{AppLauncher, AssetLocator, SettingsStore};

pub struct Fav {
    pub favorites: Vec<Item>,
}

impl Fav {
    pub fn new() -> Self {
        let favorites = Self::load_favorites();
        Self { favorites }
    }

    fn load_favorites() -> Vec<Item> {
        platform().load_favorites()
    }

    pub fn save_favorites_to_disk(&self) {
        platform().save_favorites(&self.favorites);
    }

    pub fn add_favorite(&mut self, item: Item, cx: &mut Context<Self>) {
        if self.favorites.len() >= 6 {
            return;
        }
        if self.is_favorite(&item.id) {
            return;
        }
        self.favorites.push(item);
        self.save_favorites_to_disk();
        cx.notify();
    }

    pub fn is_favorite(&self, id: &str) -> bool {
        self.favorites.iter().any(|fav| fav.id == id)
    }

    pub fn remove_favorite(&mut self, id: &str, cx: &mut Context<Self>) {
        self.favorites.retain(|fav| fav.id != id);
        self.save_favorites_to_disk();
        cx.notify();
    }
}

impl Render for Fav {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().grid().grid_cols(6).gap_2().children(
            self.favorites
                .iter()
                .enumerate()
                .map(|(ix, item)| {
                    let icon = if let Some(path) = &item.icon_path {
                        img(path.clone())
                    } else {
                        let placeholder = platform()
                            .asset_path("icons/placeHolderIcon.svg")
                            .filter(|p| p.exists())
                            .unwrap_or_else(|| {
                                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                                    .join("src/icons/placeHolderIcon.svg")
                            });
                        img(placeholder)
                    };

                    let item_clone = item.clone();
                    let remove_id = item_clone.id.clone();

                    div()
                        .id(format!("fav-item-{}", ix))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py_2()
                        .rounded_lg()
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(cx.theme().border)
                        .hover(|this| this.bg(cx.theme().secondary_hover))
                        .cursor_pointer()
                        .on_click(cx.listener(move |_this, _, _window, _cx| {
                            let launched = if item_clone.kind == Kind::Search {
                                platform().open_url(&item_clone.id).map_err(|err| {
                                    eprintln!("Failed to open URL: {}", err);
                                })
                            } else if let Some(command) = &item_clone.running_command {
                                platform().launch(command).map_err(|err| {
                                    eprintln!("Failed to spawn command: {}", err);
                                })
                            } else {
                                return;
                            };
                            if launched.is_ok() {
                                platform().hide_window();
                            }
                        }))
                        .child(icon.size_8())
                        .child(
                            h_flex().absolute().top_0().right_0().child(
                                Button::new(format!("remove-fav-{}", ix))
                                    .ghost()
                                    .icon(IconName::Close)
                                    .compact()
                                    .with_size(gpui_kit::component::Size::XSmall)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.remove_favorite(&remove_id, cx);
                                    })),
                            ),
                        )
                        .child(
                            Label::new(item.name.clone())
                                .text_sm()
                                .text_ellipsis()
                                .whitespace_nowrap(),
                        )
                        .child(Kbd::new(
                            Keystroke::parse(format!("ctrl-{}", ix + 1).as_str()).unwrap(),
                        ))
                })
                .collect::<Vec<_>>(),
        )
    }
}
