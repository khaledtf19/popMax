use crate::platform;
use gpui_kit::component::{ActiveTheme, Icon, IconName, h_flex};
use gpui_kit::*;
use popmax_core::{Item, Kind};

pub struct Fav {
    pub favorites: Vec<Item>,
}

impl Default for Fav {
    fn default() -> Self {
        Self::new()
    }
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

fn item_monogram(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string())
}

impl Render for Fav {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let muted_fg = theme.muted_foreground;
        let fg = theme.foreground;
        let secondary = theme.secondary;
        let secondary_hover = theme.secondary_hover;
        let primary = theme.primary;
        let bg = theme.background;
        let mono_font = theme.mono_font_family.clone();

        h_flex()
            .w_full()
            .px(px(14.))
            .py(px(7.))
            .gap(px(6.))
            .items_center()
            .flex_shrink_0()
            .border_b_1()
            .border_color(border.opacity(0.65))
            .children(
                self.favorites
                    .iter()
                    .enumerate()
                    .map(|(ix, item)| {
                        let group_name = SharedString::from(format!("fav-tile-{ix}"));
                        let icon = item
                            .icon_path
                            .as_ref()
                            .filter(|path| path.exists())
                            .map(|path| {
                                img(path.clone())
                                    .size(px(16.))
                                    .rounded(px(4.))
                                    .flex_shrink_0()
                                    .into_any_element()
                            })
                            .unwrap_or_else(|| {
                                div()
                                    .size(px(17.))
                                    .rounded(px(4.))
                                    .bg(secondary.opacity(0.9))
                                    .border_1()
                                    .border_color(border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink_0()
                                    .text_size(px(9.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(item_monogram(&item.name))
                                    .into_any_element()
                            });

                        let item_clone = item.clone();
                        let remove_id = item_clone.id.clone();

                        h_flex()
                            .id(SharedString::from(format!("fav-item-{ix}")))
                            .group(group_name.clone())
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .max_w(px(148.))
                            .h(px(30.))
                            .px(px(7.))
                            .gap(px(6.))
                            .items_center()
                            .rounded(px(7.))
                            .bg(secondary.opacity(0.35))
                            .border_1()
                            .border_color(border.opacity(0.75))
                            .hover(move |s| {
                                s.bg(secondary_hover.opacity(0.75))
                                    .border_color(primary.opacity(0.45))
                            })
                            .cursor_pointer()
                            .overflow_hidden()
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
                            .child(icon)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(item.name.clone()),
                            )
                            .child(
                                div()
                                    .px(px(4.))
                                    .py(px(1.))
                                    .rounded(px(4.))
                                    .bg(bg.opacity(0.7))
                                    .border_1()
                                    .border_color(border.opacity(0.7))
                                    .flex_shrink_0()
                                    .text_size(px(9.5))
                                    .font_family(mono_font.clone())
                                    .text_color(muted_fg)
                                    .group_hover(group_name.clone(), |s| s.opacity(0.0))
                                    .child(format!("^{}", ix + 1)),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("remove-fav-{ix}")))
                                    .absolute()
                                    .right(px(5.))
                                    .size(px(18.))
                                    .rounded(px(4.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(muted_fg)
                                    .opacity(0.0)
                                    .group_hover(group_name, |s| s.opacity(1.0))
                                    .hover(move |s| s.bg(bg.opacity(0.85)).text_color(fg))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.remove_favorite(&remove_id, cx);
                                    }))
                                    .child(Icon::new(IconName::Close).size(px(10.))),
                            )
                    })
                    .collect::<Vec<_>>(),
            )
    }
}
