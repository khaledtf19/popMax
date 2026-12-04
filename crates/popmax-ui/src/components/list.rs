use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use crate::components::search::SearchEngine;
use crate::consts::LIST_ROW_HEIGHT;
use gpui_kit::component::{
    ActiveTheme, Icon, IconName, ThemeMode, ThemeRegistry, VirtualListScrollHandle, h_flex, v_flex,
    v_virtual_list,
};
use gpui_kit::img;
use gpui_kit::prelude::*;
use gpui_kit::*;
use popmax_core::bangs::{BANGS, Bang};
use popmax_core::{Item, Kind};

pub struct ToggleFavoriteEvent(pub usize);
pub struct ActivateItemEvent(pub usize);
pub struct FallbackWebSearchEvent(pub String);

#[derive(Clone, Copy)]
pub struct ThemeSwatch {
    pub bg: Hsla,
    pub primary: Hsla,
    pub fg: Hsla,
    pub is_dark: bool,
}

pub struct LauncherList {
    pub items: Arc<Vec<Item>>,
    pub filtered: Vec<usize>,
    pub selected_index: Option<usize>,
    item_sizes: Rc<Vec<Size<Pixels>>>,
    scroll_handle: VirtualListScrollHandle,
    pub favorite_ids: HashSet<String>,
    pub search: SearchEngine,
    pub query: String,
    pub is_theme_mode: bool,
    pub is_scanning: bool,
    pub active_theme_name: String,
    theme_swatches: HashMap<String, ThemeSwatch>,
    is_bang: bool,
    active_bang: Option<&'static Bang>,
    bang_item: Option<Item>,
    bang_hints: Vec<&'static Bang>,
}

impl EventEmitter<ToggleFavoriteEvent> for LauncherList {}
impl EventEmitter<ActivateItemEvent> for LauncherList {}
impl EventEmitter<FallbackWebSearchEvent> for LauncherList {}

impl LauncherList {
    pub fn new(items: Arc<Vec<Item>>) -> Self {
        let filtered = (0..items.len()).collect::<Vec<usize>>();
        let selected_index = if filtered.is_empty() { None } else { Some(0) };
        let item_sizes = Self::build_sizes(filtered.len());
        let mut search = SearchEngine::new();
        search.add(&items);
        Self {
            items,
            filtered,
            item_sizes,
            selected_index,
            scroll_handle: VirtualListScrollHandle::new(),
            favorite_ids: HashSet::new(),
            search,
            query: String::new(),
            is_theme_mode: false,
            is_scanning: false,
            active_theme_name: String::new(),
            theme_swatches: HashMap::new(),
            is_bang: false,
            active_bang: None,
            bang_item: None,
            bang_hints: Vec::new(),
        }
    }

    fn build_sizes(len: usize) -> Rc<Vec<Size<Pixels>>> {
        Rc::new(vec![size(px(200.), px(LIST_ROW_HEIGHT)); len])
    }

    fn ensure_sizes(&mut self, len: usize) {
        if self.item_sizes.len() != len {
            self.item_sizes = Self::build_sizes(len);
        }
    }

    pub fn set_items(&mut self, items: Arc<Vec<Item>>, query: &str, cx: &mut Context<Self>) {
        self.items = items;
        self.search.clear();
        self.search.add(&self.items);
        self.update_filtered(query, cx);
    }

    pub fn reset_selection(&mut self, cx: &mut Context<Self>) {
        let next = if self.visible_len() == 0 {
            None
        } else {
            Some(0)
        };
        if self.selected_index != next {
            self.selected_index = next;
            self.scroll_to_selected();
            cx.notify();
        }
    }

    pub fn ensure_theme_swatches(&mut self, cx: &App) {
        if !self.theme_swatches.is_empty() {
            return;
        }
        let fallback = ThemeSwatch {
            bg: cx.theme().background,
            primary: cx.theme().primary,
            fg: cx.theme().foreground,
            is_dark: cx.theme().mode == ThemeMode::Dark,
        };
        let registry = ThemeRegistry::global(cx).themes();
        self.theme_swatches.reserve(registry.len());
        for (name, cfg) in registry {
            let swatch = ThemeSwatch {
                bg: cfg
                    .colors
                    .background
                    .as_deref()
                    .and_then(parse_hex_color)
                    .unwrap_or(fallback.bg),
                primary: cfg
                    .colors
                    .primary
                    .as_deref()
                    .and_then(parse_hex_color)
                    .unwrap_or(fallback.primary),
                fg: cfg
                    .colors
                    .foreground
                    .as_deref()
                    .and_then(parse_hex_color)
                    .unwrap_or(fallback.fg),
                is_dark: cfg.mode == ThemeMode::Dark,
            };
            self.theme_swatches.insert(name.to_string(), swatch);
        }
    }

    pub fn is_favorite(&self, item: &Item) -> bool {
        self.favorite_ids.contains(&item.id)
    }

    pub fn active_bang(&self) -> Option<&'static Bang> {
        self.active_bang
    }

    pub fn visible_bang_hint(&self, ix: usize) -> Option<&'static Bang> {
        self.bang_hints.get(ix).copied()
    }

    pub fn update_filtered(&mut self, input: &str, cx: &mut Context<Self>) {
        self.query = input.trim().to_string();
        self.bang_hints.clear();
        self.active_bang = None;

        if !self.is_theme_mode {
            if let Some((bang, bang_query)) = popmax_core::bangs::parse_bang(input) {
                let url = popmax_core::bangs::search_url(bang, bang_query);
                self.is_bang = true;
                self.active_bang = Some(bang);
                self.bang_item = Some(Item {
                    id: url,
                    name: format!("Search {} for \"{}\"", bang.name, bang_query),
                    kind: Kind::Search,
                    icon_path: None,
                    running_command: None,
                });
                self.filtered.clear();
                self.selected_index = Some(0);
                self.ensure_sizes(1);
                cx.notify();
                return;
            }

            if self.query.starts_with('!') {
                let hints = matching_bang_hints(&self.query);
                if !hints.is_empty() {
                    self.is_bang = false;
                    self.bang_item = None;
                    self.filtered.clear();
                    self.bang_hints = hints;
                    self.selected_index = Some(0);
                    self.ensure_sizes(self.bang_hints.len());
                    self.scroll_to_selected();
                    cx.notify();
                    return;
                }
            }
        }

        self.filtered.clear();
        if self.query.is_empty() {
            self.filtered.extend(0..self.items.len());
        } else {
            self.search.search(input);
            self.filtered.extend_from_slice(self.search.results_slice());
        }

        self.is_bang = false;
        self.bang_item = None;

        self.selected_index = if self.filtered.is_empty() {
            None
        } else {
            Some(0)
        };

        self.ensure_sizes(self.filtered.len());
        self.scroll_to_selected();
        cx.notify();
    }

    pub fn select_next(&mut self) {
        self.selected_index =
            popmax_core::selection::next_index(self.selected_index, self.visible_len());
        self.scroll_to_selected();
    }

    pub fn select_prev(&mut self) {
        self.selected_index =
            popmax_core::selection::previous_index(self.selected_index, self.visible_len());
        self.scroll_to_selected();
    }

    pub fn select_by_id(&mut self, id: &str) {
        if let Some(pos) = self
            .filtered
            .iter()
            .position(|idx| self.items.get(*idx).is_some_and(|item| item.id == id))
        {
            self.selected_index = Some(pos);
            self.scroll_to_selected();
        }
    }

    fn scroll_to_selected(&self) {
        if let Some(ix) = self.selected_index {
            self.scroll_handle
                .scroll_to_item(ix, ScrollStrategy::Center);
        }
    }

    pub fn visible_len(&self) -> usize {
        if self.is_bang {
            usize::from(self.bang_item.is_some())
        } else if !self.bang_hints.is_empty() {
            self.bang_hints.len()
        } else {
            self.filtered.len()
        }
    }

    pub fn visible_item(&self, ix: usize) -> Option<&Item> {
        if self.is_bang {
            return if ix == 0 {
                self.bang_item.as_ref()
            } else {
                None
            };
        }

        if !self.bang_hints.is_empty() {
            return None;
        }

        let idx = self.filtered.get(ix)?;
        self.items.get(*idx)
    }

    pub fn visible_item_index(&self, ix: usize) -> Option<usize> {
        if self.is_bang || !self.bang_hints.is_empty() {
            None
        } else {
            self.filtered.get(ix).copied()
        }
    }

    fn section_title(&self) -> &'static str {
        if self.is_theme_mode {
            "THEMES"
        } else if self.is_bang {
            "WEB SEARCH"
        } else if !self.bang_hints.is_empty() {
            "BANG SHORTCUTS"
        } else if self.query.is_empty() {
            "APPLICATIONS"
        } else {
            "RESULTS"
        }
    }
}

fn matching_bang_hints(query: &str) -> Vec<&'static Bang> {
    let needle = query.trim().to_ascii_lowercase();
    if !needle.starts_with('!') {
        return Vec::new();
    }
    BANGS
        .iter()
        .filter(|bang| {
            bang.prefix.starts_with(&needle)
                || bang.name.to_ascii_lowercase().contains(&needle[1..])
        })
        .collect()
}

fn item_monogram(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string())
}

fn parse_hex_color(raw: &str) -> Option<Hsla> {
    let hex = raw.trim().strip_prefix('#')?;
    let (r, g, b, a) = match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            (r, g, b, 255u8)
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            (r, g, b, a)
        }
        _ => return None,
    };
    let packed = ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | (a as u32);
    Some(rgba(packed).into())
}

fn theme_swatch_for(list: &LauncherList, theme_name: &str, cx: &App) -> ThemeSwatch {
    if let Some(swatch) = list.theme_swatches.get(theme_name) {
        return *swatch;
    }
    ThemeSwatch {
        bg: cx.theme().background,
        primary: cx.theme().primary,
        fg: cx.theme().foreground,
        is_dark: cx.theme().mode == ThemeMode::Dark,
    }
}

fn bang_icon_name(prefix: &str) -> IconName {
    match prefix {
        "!gh" => IconName::Github,
        _ => IconName::Globe,
    }
}

impl Render for LauncherList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.visible_len();
        let section_title = self.section_title();
        let count_label = if count == 1 {
            "1 item".to_string()
        } else {
            format!("{count} items")
        };

        let border = cx.theme().border;
        let muted_fg = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let primary = cx.theme().primary;
        let secondary = cx.theme().secondary;
        let secondary_hover = cx.theme().secondary_hover;
        let mono_font = cx.theme().mono_font_family.clone();

        if count == 0 {
            let query = self.query.clone();
            let is_theme_mode = self.is_theme_mode;
            let is_scanning = self.is_scanning;

            return v_flex()
                .flex_1()
                .w_full()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .px(px(24.))
                .child(
                    div()
                        .size(px(40.))
                        .rounded_full()
                        .bg(secondary.opacity(0.45))
                        .border_1()
                        .border_color(border.opacity(0.7))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(muted_fg)
                        .child(Icon::new(IconName::Search).size(px(18.))),
                )
                .child(
                    v_flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(fg)
                                .child(if query.is_empty() {
                                    if is_scanning {
                                        "Scanning applications…".to_string()
                                    } else {
                                        "Nothing here yet".to_string()
                                    }
                                } else {
                                    format!("No results for \"{query}\"")
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted_fg)
                                .child(if is_theme_mode {
                                    "Try another theme name"
                                } else {
                                    "Try a different query or use !g, !gh, !y to search the web"
                                }),
                        ),
                )
                .when(!is_theme_mode && !query.is_empty(), |this| {
                    let search_query = query.clone();
                    this.child(
                        h_flex()
                            .id("fallback-google-search")
                            .mt(px(4.))
                            .gap(px(8.))
                            .px(px(12.))
                            .py(px(7.))
                            .rounded(px(8.))
                            .bg(primary.opacity(0.14))
                            .border_1()
                            .border_color(primary.opacity(0.35))
                            .hover(move |s| s.bg(primary.opacity(0.22)))
                            .cursor_pointer()
                            .on_click(cx.listener(move |_list, _, _, cx| {
                                cx.emit(FallbackWebSearchEvent(search_query.clone()));
                            }))
                            .child(Icon::new(IconName::Globe).size(px(14.)).text_color(primary))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(format!("Search Google for \"{query}\"")),
                            )
                            .child(
                                Icon::new(IconName::ExternalLink)
                                    .size(px(12.))
                                    .text_color(muted_fg),
                            ),
                    )
                })
                .into_any_element();
        }

        v_flex()
            .flex_1()
            .w_full()
            .min_h_0()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .px(px(16.))
                    .pt(px(8.))
                    .pb(px(4.))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(muted_fg)
                            .child(section_title),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_family(mono_font)
                            .text_color(muted_fg.opacity(0.8))
                            .child(count_label),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .px(px(8.))
                    .pb(px(6.))
                    .child(
                        v_virtual_list(
                            cx.entity().clone(),
                            "List",
                            self.item_sizes.clone(),
                            move |view, visible_range, _, cx| {
                                let list_active = cx.theme().list_active;
                                let primary = cx.theme().primary;
                                let fg = cx.theme().foreground;
                                let muted_fg = cx.theme().muted_foreground;
                                let border = cx.theme().border;
                                let secondary = cx.theme().secondary;
                                let yellow = cx.theme().yellow;
                                let mono_font = cx.theme().mono_font_family.clone();

                                visible_range
                                    .filter_map(|ix| {
                                        let is_selected = view.selected_index == Some(ix);
                                        let group_name = SharedString::from(format!("row-{ix}"));

                                        if let Some(bang) = view.visible_bang_hint(ix) {
                                            return Some(
                                                h_flex()
                                                    .id(("bang-hint", ix))
                                                    .group(group_name)
                                                    .relative()
                                                    .w_full()
                                                    .h(px(LIST_ROW_HEIGHT))
                                                    .px(px(10.))
                                                    .gap(px(10.))
                                                    .items_center()
                                                    .justify_between()
                                                    .rounded(px(8.))
                                                    .when(is_selected, |this| {
                                                        this.bg(list_active)
                                                    })
                                                    .when(!is_selected, |this| {
                                                        this.hover(move |s| {
                                                            s.bg(secondary_hover.opacity(0.45))
                                                        })
                                                    })
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(
                                                        move |list, _, _, cx| {
                                                            list.selected_index = Some(ix);
                                                            cx.emit(ActivateItemEvent(ix));
                                                        },
                                                    ))
                                                    .when(is_selected, |this| {
                                                        this.child(
                                                            div()
                                                                .absolute()
                                                                .left(px(0.))
                                                                .top(px(11.))
                                                                .w(px(3.))
                                                                .h(px(22.))
                                                                .rounded_full()
                                                                .bg(primary),
                                                        )
                                                    })
                                                    .child(
                                                        h_flex()
                                                            .items_center()
                                                            .gap(px(10.))
                                                            .flex_1()
                                                            .min_w_0()
                                                            .child(
                                                                div()
                                                                    .size(px(28.))
                                                                    .rounded(px(7.))
                                                                    .bg(primary.opacity(0.14))
                                                                    .border_1()
                                                                    .border_color(
                                                                        primary.opacity(0.28),
                                                                    )
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .flex_shrink_0()
                                                                    .child(
                                                                        Icon::new(bang_icon_name(
                                                                            bang.prefix,
                                                                        ))
                                                                        .size(px(15.))
                                                                        .text_color(primary),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .px(px(6.))
                                                                    .py(px(2.))
                                                                    .rounded(px(5.))
                                                                    .bg(primary.opacity(0.14))
                                                                    .text_xs()
                                                                    .font_family(mono_font.clone())
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(primary)
                                                                    .child(bang.prefix),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_sm()
                                                                    .font_weight(FontWeight::MEDIUM)
                                                                    .text_color(fg)
                                                                    .child(bang.name),
                                                            ),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .items_center()
                                                            .gap(px(8.))
                                                            .flex_shrink_0()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(muted_fg)
                                                                    .child(format!(
                                                                        "Type {} <query>",
                                                                        bang.prefix
                                                                    )),
                                                            )
                                                            .when(is_selected, |this| {
                                                                this.child(return_keycap(
                                                                    secondary,
                                                                    border,
                                                                    muted_fg,
                                                                    mono_font.clone(),
                                                                ))
                                                            }),
                                                    ),
                                            );
                                        }

                                        let item = view.visible_item(ix)?;
                                        let item_index = view.visible_item_index(ix);
                                        let is_theme_item = item.id.starts_with("theme:");
                                        let is_active_theme = is_theme_item
                                            && item.name == view.active_theme_name;
                                        let is_fav = view.is_favorite(item);
                                        let can_pin =
                                            !view.is_theme_mode && item.kind == Kind::App;

                                        let (icon_el, kind_badge) = if is_theme_item {
                                            let swatch_info =
                                                theme_swatch_for(view, &item.name, cx);
                                            let swatch = h_flex()
                                                .w(px(28.))
                                                .h(px(22.))
                                                .rounded(px(6.))
                                                .bg(swatch_info.bg)
                                                .border_1()
                                                .border_color(border)
                                                .items_center()
                                                .justify_center()
                                                .gap(px(3.))
                                                .flex_shrink_0()
                                                .child(
                                                    div()
                                                        .size(px(7.))
                                                        .rounded_full()
                                                        .bg(swatch_info.primary),
                                                )
                                                .child(
                                                    div()
                                                        .size(px(7.))
                                                        .rounded_full()
                                                        .bg(swatch_info.fg),
                                                )
                                                .into_any_element();
                                            (swatch, if swatch_info.is_dark { "Dark" } else { "Light" })
                                        } else if item.kind == Kind::Search {
                                            let prefix = view
                                                .active_bang
                                                .map(|b| b.prefix)
                                                .unwrap_or("!g");
                                            let globe = div()
                                                .size(px(28.))
                                                .rounded(px(7.))
                                                .bg(primary.opacity(0.14))
                                                .border_1()
                                                .border_color(primary.opacity(0.28))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .flex_shrink_0()
                                                .child(
                                                    Icon::new(bang_icon_name(prefix))
                                                        .size(px(15.))
                                                        .text_color(primary),
                                                )
                                                .into_any_element();
                                            (globe, "Web Search")
                                        } else if item.kind == Kind::Command {
                                            let cmd_icon = if item.id == "command:theme_switcher" {
                                                IconName::Palette
                                            } else {
                                                IconName::SquareTerminal
                                            };
                                            let badge_box = div()
                                                .size(px(28.))
                                                .rounded(px(7.))
                                                .bg(primary.opacity(0.14))
                                                .border_1()
                                                .border_color(primary.opacity(0.28))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .flex_shrink_0()
                                                .child(
                                                    Icon::new(cmd_icon)
                                                        .size(px(15.))
                                                        .text_color(primary),
                                                )
                                                .into_any_element();
                                            (badge_box, "Command")
                                        } else {
                                            let app_icon = item
                                                .icon_path
                                                .as_ref()
                                                .map(|path| {
                                                    div()
                                                        .size(px(28.))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .flex_shrink_0()
                                                        .child(
                                                            img(path.clone())
                                                                .size(px(22.))
                                                                .rounded(px(5.)),
                                                        )
                                                        .into_any_element()
                                                })
                                                .unwrap_or_else(|| {
                                                    div()
                                                        .size(px(28.))
                                                        .rounded(px(7.))
                                                        .bg(secondary.opacity(0.65))
                                                        .border_1()
                                                        .border_color(border.opacity(0.8))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .flex_shrink_0()
                                                        .text_size(px(11.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(fg)
                                                        .child(item_monogram(&item.name))
                                                        .into_any_element()
                                                });
                                            (app_icon, "App")
                                        };

                                        Some(
                                            h_flex()
                                                .id(("item", ix))
                                                .group(group_name.clone())
                                                .relative()
                                                .w_full()
                                                .h(px(LIST_ROW_HEIGHT))
                                                .px(px(10.))
                                                .gap(px(10.))
                                                .items_center()
                                                .justify_between()
                                                .rounded(px(8.))
                                                .when(is_selected, |this| this.bg(list_active))
                                                .when(!is_selected, |this| {
                                                    this.hover(move |s| {
                                                        s.bg(secondary_hover.opacity(0.45))
                                                    })
                                                })
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |list, _, _, cx| {
                                                    list.selected_index = Some(ix);
                                                    cx.emit(ActivateItemEvent(ix));
                                                }))
                                                .when(is_selected, |this| {
                                                    this.child(
                                                        div()
                                                            .absolute()
                                                            .left(px(0.))
                                                            .top(px(11.))
                                                            .w(px(3.))
                                                            .h(px(22.))
                                                            .rounded_full()
                                                            .bg(primary),
                                                    )
                                                })
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap(px(10.))
                                                        .flex_1()
                                                        .min_w_0()
                                                        .child(icon_el)
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .text_sm()
                                                                .font_weight(if is_selected {
                                                                    FontWeight::MEDIUM
                                                                } else {
                                                                    FontWeight::NORMAL
                                                                })
                                                                .text_color(fg)
                                                                .overflow_hidden()
                                                                .text_ellipsis()
                                                                .whitespace_nowrap()
                                                                .child(item.name.clone()),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap(px(8.))
                                                        .flex_shrink_0()
                                                        .when(is_active_theme, |this| {
                                                            this.child(
                                                                h_flex()
                                                                    .gap(px(4.))
                                                                    .px(px(6.))
                                                                    .py(px(2.))
                                                                    .rounded(px(5.))
                                                                    .bg(primary.opacity(0.15))
                                                                    .border_1()
                                                                    .border_color(
                                                                        primary.opacity(0.35),
                                                                    )
                                                                    .text_size(px(10.5))
                                                                    .font_weight(FontWeight::MEDIUM)
                                                                    .text_color(primary)
                                                                    .child(
                                                                        Icon::new(IconName::Check)
                                                                            .size(px(11.))
                                                                            .text_color(primary),
                                                                    )
                                                                    .child("Active"),
                                                            )
                                                        })
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(muted_fg)
                                                                .child(kind_badge),
                                                        )
                                                        .when(can_pin, |this| {
                                                            this.when_some(
                                                                item_index,
                                                                |this, item_index| {
                                                                    let pin_visible =
                                                                        is_fav || is_selected;
                                                                    this.child(
                                                                        div()
                                                                            .id(("pin", ix))
                                                                            .size(px(24.))
                                                                            .rounded(px(6.))
                                                                            .flex()
                                                                            .items_center()
                                                                            .justify_center()
                                                                            .cursor_pointer()
                                                                            .when(
                                                                                !pin_visible,
                                                                                |s| {
                                                                                    s.opacity(0.0)
                                                                                        .group_hover(
                                                                                            group_name
                                                                                                .clone(),
                                                                                            |s| {
                                                                                                s.opacity(
                                                                                                    1.0,
                                                                                                )
                                                                                            },
                                                                                        )
                                                                                },
                                                                            )
                                                                            .hover(move |s| {
                                                                                s.bg(secondary
                                                                                    .opacity(0.8))
                                                                            })
                                                                            .on_click(cx.listener(
                                                                                move |_list,
                                                                                      _,
                                                                                      _,
                                                                                      cx| {
                                                                                    cx.stop_propagation();
                                                                                    cx.emit(
                                                                                        ToggleFavoriteEvent(
                                                                                            item_index,
                                                                                        ),
                                                                                    );
                                                                                },
                                                                            ))
                                                                            .child(
                                                                                Icon::new(
                                                                                    if is_fav {
                                                                                        IconName::StarFill
                                                                                    } else {
                                                                                        IconName::Star
                                                                                    },
                                                                                )
                                                                                .size(px(13.))
                                                                                .text_color(
                                                                                    if is_fav {
                                                                                        yellow
                                                                                    } else {
                                                                                        muted_fg
                                                                                    },
                                                                                ),
                                                                            ),
                                                                    )
                                                                },
                                                            )
                                                        })
                                                        .when(is_selected, |this| {
                                                            this.child(return_keycap(
                                                                secondary,
                                                                border,
                                                                muted_fg,
                                                                mono_font.clone(),
                                                            ))
                                                        }),
                                                ),
                                        )
                                    })
                                    .collect()
                            },
                        )
                        .h_full()
                        .w_full()
                        .track_scroll(&self.scroll_handle),
                    ),
            )
            .into_any_element()
    }
}

fn return_keycap(
    secondary: Hsla,
    border: Hsla,
    muted_fg: Hsla,
    mono_font: SharedString,
) -> impl IntoElement {
    div()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(secondary.opacity(0.65))
        .border_1()
        .border_color(border)
        .text_size(px(10.5))
        .font_family(mono_font)
        .text_color(muted_fg)
        .child("↵")
}

#[cfg(test)]
mod tests {
    use super::{BANGS, matching_bang_hints, parse_hex_color};

    #[test]
    fn bare_bang_lists_all_bang_hints() {
        let hints = matching_bang_hints("!");
        assert_eq!(hints.len(), BANGS.len());
    }

    #[test]
    fn partial_bang_filters_matching_prefixes() {
        let hints = matching_bang_hints("!g");
        let prefixes: Vec<&str> = hints.iter().map(|b| b.prefix).collect();
        assert!(prefixes.contains(&"!g"));
        assert!(prefixes.contains(&"!gh"));
        assert!(!prefixes.contains(&"!y"));
    }

    #[test]
    fn non_bang_query_returns_no_hints() {
        assert!(matching_bang_hints("chrome").is_empty());
    }

    #[test]
    fn parse_hex_color_handles_6_and_8_digit_hex() {
        assert!(parse_hex_color("#7aa2f7").is_some());
        assert!(parse_hex_color("#7aa2f722").is_some());
        assert!(parse_hex_color("invalid").is_none());
    }
}
