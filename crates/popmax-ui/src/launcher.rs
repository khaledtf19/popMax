use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use crate::components::list::{ActivateItemEvent, FallbackWebSearchEvent, ToggleFavoriteEvent};
use crate::components::{fav::Fav, list::LauncherList};
use crate::load_themes::InitialConfig;
use crate::platform;
use gpui_kit::component::{
    ActiveTheme, Icon, IconName, Theme, ThemeRegistry, h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use popmax_core::{HotkeyEvent, Item, Kind, RunCommand, ScanEntry};

pub struct LauncherState {
    input: Entity<InputState>,
    list: Entity<LauncherList>,
    fav: Entity<Fav>,
    is_visible: bool,
    apps: Arc<Vec<Item>>,
    themes: Arc<Vec<Item>>,
    mode: LauncherMode,
    active_theme_name: String,
    preview_rollback_theme: Option<String>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum LauncherMode {
    Apps,
    Themes,
}

actions!(
    launcher,
    [
        SelectNext,
        SelectPrev,
        Confirm,
        Cancel,
        ToggleFavorite,
        FocusSearch,
        ToggleThemes
    ]
);

impl LauncherState {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        hotkey_rx: async_channel::Receiver<HotkeyEvent>,
    ) -> Self {
        Self::build(window, cx, Some(hotkey_rx))
    }

    /// Web entry point: the browser has no global hotkey to listen for.
    #[cfg(target_family = "wasm")]
    pub fn new_web(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(window, cx, None)
    }

    fn build(
        window: &mut Window,
        cx: &mut Context<Self>,
        hotkey_rx: Option<async_channel::Receiver<HotkeyEvent>>,
    ) -> Self {
        let input = cx.new(|cx| {
            let input =
                InputState::new(window, cx).placeholder("Search apps, commands, or !bangs…");
            input.focus(window, cx);
            input
        });

        let is_visible = true;
        let active_theme_name = cx
            .try_global::<InitialConfig>()
            .map(|cfg| cfg.0.theme.clone())
            .unwrap_or_else(|| platform().load_config().theme);

        // Phase 1 — instant: paint immediately from the cached scan (with any
        // already-cached icon paths pre-populated), never blocking frame 1 on
        // Start Menu / registry traversal.
        let cached_entries = platform().load_cached_scan();
        let has_cache = cached_entries.is_some();
        let apps = Arc::new(build_apps_list(cached_entries.as_deref().unwrap_or(&[])));

        let mut theme_names: Vec<SharedString> =
            ThemeRegistry::global(cx).themes().keys().cloned().collect();
        theme_names.sort();

        let themes = Arc::new(
            theme_names
                .into_iter()
                .map(|name| Item {
                    id: format!("theme:{name}"),
                    name: name.to_string(),
                    kind: Kind::Command,
                    icon_path: None,
                    running_command: None,
                })
                .collect::<Vec<_>>(),
        );

        let fav = cx.new(|_cx| Fav::new());
        let initial_fav_ids: HashSet<String> = fav
            .read(cx)
            .favorites
            .iter()
            .map(|f| f.id.clone())
            .collect();

        let list = cx.new(|_cx| {
            let mut list = LauncherList::new(Arc::clone(&apps));
            list.favorite_ids = initial_fav_ids;
            list.active_theme_name = active_theme_name.clone();
            list.is_scanning = !has_cache;
            list
        });

        // Phase 2 — background: validate/refresh app discovery, then extract any
        // missing icons in parallel and apply changes in O(N).
        #[cfg(not(target_family = "wasm"))]
        cx.spawn_in(window, async move |this, cx| {
            let scan_entries = cx
                .background_executor()
                .spawn(async move { platform().scan() })
                .await;

            let entries_for_icons = scan_entries.clone();
            this.update_in(cx, |this, _window, cx| {
                let mut refreshed = build_apps_list(&scan_entries);

                let list_changed = this.apps.len() != refreshed.len()
                    || this.apps.iter().zip(refreshed.iter()).any(|(a, b)| {
                        a.id != b.id || a.name != b.name || a.running_command != b.running_command
                    });

                if list_changed {
                    // Carry forward any already-resolved icon paths so cached
                    // icons don't briefly flicker back to monograms.
                    let existing_icons: HashMap<&str, &PathBuf> = this
                        .apps
                        .iter()
                        .filter_map(|item| {
                            item.icon_path.as_ref().map(|path| (item.id.as_str(), path))
                        })
                        .collect();
                    for item in &mut refreshed {
                        if item.icon_path.is_none()
                            && let Some(path) = existing_icons.get(item.id.as_str())
                        {
                            item.icon_path = Some((*path).clone());
                        }
                    }

                    this.apps = Arc::new(refreshed);
                    let current_query = this.input.read(cx).value();
                    let apps = Arc::clone(&this.apps);
                    let in_apps_mode = this.mode == LauncherMode::Apps;
                    this.list.update(cx, |list, cx| {
                        list.is_scanning = false;
                        if in_apps_mode {
                            list.set_items(apps, &current_query, cx);
                        } else {
                            cx.notify();
                        }
                    });
                } else {
                    this.list.update(cx, |list, cx| {
                        if list.is_scanning {
                            list.is_scanning = false;
                            cx.notify();
                        }
                    });
                }
            })
            .ok();

            let icons = cx
                .background_executor()
                .spawn(async move { platform().extract_icons(&entries_for_icons) })
                .await;

            this.update_in(cx, |this, _window, cx| {
                let icon_map: HashMap<&str, Option<&PathBuf>> = icons
                    .iter()
                    .map(|(id, path)| (id.as_str(), path.as_ref()))
                    .collect();

                let any_app_changed = this.apps.iter().any(|item| {
                    icon_map
                        .get(item.id.as_str())
                        .is_some_and(|next| item.icon_path.as_ref() != *next)
                });

                if any_app_changed {
                    let apps_mut = Arc::make_mut(&mut this.apps);
                    for item in apps_mut.iter_mut() {
                        if let Some(next) = icon_map.get(item.id.as_str()) {
                            let next_owned = next.cloned();
                            if item.icon_path != next_owned {
                                item.icon_path = next_owned;
                            }
                        }
                    }
                    if this.mode == LauncherMode::Apps {
                        let apps = Arc::clone(&this.apps);
                        this.list.update(cx, |list, cx| {
                            list.items = apps;
                            cx.notify();
                        });
                    }
                }

                this.fav.update(cx, |fav, cx| {
                    let mut changed = false;
                    for f in &mut fav.favorites {
                        if let Some(next) = icon_map.get(f.id.as_str()) {
                            let next_owned = next.cloned();
                            if f.icon_path != next_owned {
                                f.icon_path = next_owned;
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        fav.save_favorites_to_disk();
                        cx.notify();
                    }
                });
            })
            .ok();
        })
        .detach();

        cx.subscribe_in::<_, InputEvent>(&input, window, |view, state, _event, _window, cx| {
            let value = state.read(cx).value();
            view.list.update(cx, |list, cx| {
                list.update_filtered(&value, cx);
            });
            if view.mode == LauncherMode::Themes {
                view.preview_selected_theme(cx);
            }
            cx.notify();
        })
        .detach();

        cx.observe(&fav, |this, _fav, cx| {
            let ids: HashSet<String> = this
                .fav
                .read(cx)
                .favorites
                .iter()
                .map(|f| f.id.clone())
                .collect();
            this.list.update(cx, |list, cx| {
                list.favorite_ids = ids;
                cx.notify();
            });
            cx.notify();
        })
        .detach();

        cx.subscribe_in::<LauncherList, ToggleFavoriteEvent>(&list, window, toggle_fav)
            .detach();
        cx.subscribe_in::<LauncherList, ActivateItemEvent>(
            &list,
            window,
            |view, _list, event, window, cx| {
                view.activate_index(event.0, window, cx);
            },
        )
        .detach();
        cx.subscribe_in::<LauncherList, FallbackWebSearchEvent>(
            &list,
            window,
            |view, _list, event, window, cx| {
                if let Some(google) = popmax_core::bangs::BANGS.first() {
                    let url = popmax_core::bangs::search_url(google, &event.0);
                    hide_app(view, window, cx);
                    spawn_open_url(url, cx);
                }
            },
        )
        .detach();

        if let Some(hotkey_rx) = hotkey_rx {
            handle_hotkey(window, cx, hotkey_rx);
        }

        handle_focus_loss(window, cx, &input);

        Self {
            input,
            list,
            fav,
            is_visible,
            apps,
            themes,
            mode: LauncherMode::Apps,
            active_theme_name,
            preview_rollback_theme: None,
        }
    }

    fn get_item(&self, ix: usize, cx: &Context<Self>) -> Option<Item> {
        self.list.read(cx).items.get(ix).cloned()
    }

    fn apply_theme_by_name(theme_name: &str, cx: &mut Context<Self>) -> bool {
        let key = SharedString::from(theme_name.to_string());
        if let Some(theme_config) = ThemeRegistry::global(cx).themes().get(&key).cloned() {
            Theme::global_mut(cx).apply_config(&theme_config);
            cx.refresh_windows();
            true
        } else {
            false
        }
    }

    fn preview_selected_theme(&mut self, cx: &mut Context<Self>) {
        let selected_name = {
            let list = self.list.read(cx);
            list.selected_index
                .and_then(|ix| list.visible_item(ix))
                .filter(|item| item.id.starts_with("theme:"))
                .map(|item| item.name.clone())
        };
        if let Some(name) = selected_name {
            Self::apply_theme_by_name(&name, cx);
        }
    }

    fn enter_themes_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == LauncherMode::Themes {
            return;
        }
        self.mode = LauncherMode::Themes;
        self.preview_rollback_theme = Some(self.active_theme_name.clone());

        self.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });

        let active_id = format!("theme:{}", self.active_theme_name);
        let active_name = self.active_theme_name.clone();
        let themes = Arc::clone(&self.themes);
        self.list.update(cx, |list, cx| {
            list.ensure_theme_swatches(cx);
            list.is_theme_mode = true;
            list.active_theme_name = active_name;
            list.set_items(themes, "", cx);
            list.select_by_id(&active_id);
            cx.notify();
        });
        cx.notify();
    }

    fn exit_themes_mode(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != LauncherMode::Themes {
            return;
        }
        if !commit {
            if let Some(previous) = self.preview_rollback_theme.take() {
                Self::apply_theme_by_name(&previous, cx);
            }
        } else {
            self.preview_rollback_theme = None;
        }

        self.mode = LauncherMode::Apps;
        if !self.input.read(cx).value().is_empty() {
            self.input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
        } else {
            self.input.update(cx, |input, cx| {
                input.focus(window, cx);
            });
        }

        let active_name = self.active_theme_name.clone();
        let apps = Arc::clone(&self.apps);
        self.list.update(cx, |list, cx| {
            list.is_theme_mode = false;
            list.active_theme_name = active_name;
            list.set_items(apps, "", cx);
        });
        cx.notify();
    }

    fn commit_theme(&mut self, theme_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if Self::apply_theme_by_name(theme_name, cx) {
            self.active_theme_name = theme_name.to_string();
            let mut config = platform().load_config();
            config.theme = theme_name.to_string();
            platform().save_config(&config);
        }
        self.exit_themes_mode(true, window, cx);
    }

    fn toggle_themes(&mut self, _: &ToggleThemes, window: &mut Window, cx: &mut Context<Self>) {
        match self.mode {
            LauncherMode::Apps => self.enter_themes_mode(window, cx),
            LauncherMode::Themes => self.exit_themes_mode(false, window, cx),
        }
    }

    fn select_next(&mut self, _: &SelectNext, _window: &mut Window, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| {
            list.select_next();
            cx.notify();
        });
        if self.mode == LauncherMode::Themes {
            self.preview_selected_theme(cx);
        }
    }

    fn select_prev(&mut self, _: &SelectPrev, _window: &mut Window, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| {
            list.select_prev();
            cx.notify();
        });
        if self.mode == LauncherMode::Themes {
            self.preview_selected_theme(cx);
        }
    }

    fn launch_and_hide(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        let Some(command) = item.running_command.clone() else {
            return;
        };
        hide_app(self, window, cx);
        spawn_launch(command, cx);
    }

    fn activate_index(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bang) = self.list.read(cx).visible_bang_hint(ix) {
            let prefix_with_space = format!("{} ", bang.prefix);
            self.input.update(cx, |input, cx| {
                input.set_value(prefix_with_space, window, cx);
                input.focus(window, cx);
            });
            cx.notify();
            return;
        }

        let Some(item) = self.list.read(cx).visible_item(ix).cloned() else {
            return;
        };

        if item.id == "command:theme_switcher" {
            self.enter_themes_mode(window, cx);
            return;
        }

        if item.id.starts_with("theme:") {
            self.commit_theme(&item.name, window, cx);
            return;
        }

        if item.kind == Kind::Search {
            hide_app(self, window, cx);
            spawn_open_url(item.id, cx);
            return;
        }

        self.launch_and_hide(&item, window, cx);
    }

    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.list.read(cx).selected_index;
        let Some(ix) = selected else {
            if self.mode == LauncherMode::Apps {
                let input = self.input.read(cx).value();
                if let Some((bang, query)) = popmax_core::bangs::parse_bang(&input) {
                    let url = popmax_core::bangs::search_url(bang, query);
                    hide_app(self, window, cx);
                    spawn_open_url(url, cx);
                }
            }
            return;
        };
        self.activate_index(ix, window, cx);
    }

    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == LauncherMode::Themes {
            self.exit_themes_mode(false, window, cx);
            return;
        }
        hide_app(self, window, cx);
    }

    fn toggle_favorite(
        &mut self,
        _: &ToggleFavorite,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != LauncherMode::Apps {
            return;
        }

        let Some(selected_index) = self.list.read(cx).selected_index else {
            return;
        };

        let Some(item) = self.list.read(cx).visible_item(selected_index).cloned() else {
            return;
        };
        if item.kind != Kind::App {
            return;
        }

        let id = item.id.clone();

        if !self.fav.read(cx).is_favorite(&id) {
            self.fav.update(cx, |fav, cx| {
                fav.add_favorite(item, cx);
            });
        } else {
            self.fav.update(cx, |fav, cx| {
                fav.remove_favorite(&id, cx);
            });
        }
    }

    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
        });
    }
}

fn build_apps_list(entries: &[ScanEntry]) -> Vec<Item> {
    let mut apps = Vec::with_capacity(entries.len() + 1);
    apps.extend(entries.iter().map(|e| e.item.clone()));
    apps.push(Item {
        id: "command:theme_switcher".to_string(),
        name: "Theme Switcher".to_string(),
        kind: Kind::Command,
        icon_path: None,
        running_command: None,
    });
    apps
}

fn spawn_launch(command: RunCommand, cx: &mut Context<LauncherState>) {
    #[cfg(not(target_family = "wasm"))]
    cx.background_executor()
        .spawn(async move {
            if let Err(err) = platform().launch(&command) {
                eprintln!("Failed to spawn command: {}", err);
            }
        })
        .detach();
    #[cfg(target_family = "wasm")]
    {
        let _ = cx;
        if let Err(err) = platform().launch(&command) {
            eprintln!("Failed to spawn command: {}", err);
        }
    }
}

fn spawn_open_url(url: String, cx: &mut Context<LauncherState>) {
    #[cfg(not(target_family = "wasm"))]
    cx.background_executor()
        .spawn(async move {
            if let Err(err) = platform().open_url(&url) {
                eprintln!("Failed to open URL: {}", err);
            }
        })
        .detach();
    #[cfg(target_family = "wasm")]
    {
        let _ = cx;
        if let Err(err) = platform().open_url(&url) {
            eprintln!("Failed to open URL: {}", err);
        }
    }
}

fn handle_hotkey(
    window: &mut Window,
    cx: &mut Context<'_, LauncherState>,
    hotkey_rx: async_channel::Receiver<HotkeyEvent>,
) {
    cx.spawn_in(window, async move |this, cx: &mut AsyncWindowContext| {
        while hotkey_rx.recv().await.is_ok() {
            this.update_in(cx, |this, window, cx| {
                if this.is_visible {
                    hide_app(this, window, cx);
                } else {
                    platform().show_window();
                    window.activate_window();
                    this.is_visible = true;
                    this.input.update(cx, |input, cx| {
                        input.focus(window, cx);
                    });
                }
            })
            .ok();
        }
    })
    .detach();
}

fn handle_focus_loss(
    window: &mut Window,
    cx: &mut Context<'_, LauncherState>,
    input: &Entity<InputState>,
) {
    let input_handle = input.focus_handle(cx);
    cx.on_focus_out(&input_handle, window, |this, _event, window, cx| {
        hide_app(this, window, cx);
    })
    .detach();
}

fn hide_app(this: &mut LauncherState, window: &mut Window, cx: &mut Context<'_, LauncherState>) {
    let was_theme_mode = this.mode == LauncherMode::Themes;
    if was_theme_mode && let Some(previous) = this.preview_rollback_theme.take() {
        LauncherState::apply_theme_by_name(&previous, cx);
    }

    platform().hide_window();
    this.is_visible = false;
    this.mode = LauncherMode::Apps;

    let had_query = !this.input.read(cx).value().is_empty();
    if had_query {
        this.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
    }

    if was_theme_mode {
        let active_name = this.active_theme_name.clone();
        let apps = Arc::clone(&this.apps);
        this.list.update(cx, |list, cx| {
            list.is_theme_mode = false;
            list.active_theme_name = active_name;
            list.set_items(apps, "", cx);
        });
    } else if !had_query {
        this.list.update(cx, |list, cx| {
            list.reset_selection(cx);
        });
    }

    cx.notify();
}

fn toggle_fav(
    view: &mut LauncherState,
    _: &Entity<LauncherList>,
    event: &ToggleFavoriteEvent,
    _window: &mut Window,
    cx: &mut Context<'_, LauncherState>,
) {
    let ix = event.0;
    let Some(item) = view.get_item(ix, cx) else {
        return;
    };
    if item.kind != Kind::App {
        return;
    }

    let is_fav = view.fav.read(cx).is_favorite(&item.id);
    if is_fav {
        view.fav
            .update(cx, |fav, cx| fav.remove_favorite(&item.id, cx));
    } else {
        view.fav.update(cx, |fav, cx| fav.add_favorite(item, cx));
    }
}

fn footer_hint(
    key: &'static str,
    label: &'static str,
    secondary: Hsla,
    border: Hsla,
    muted_fg: Hsla,
    mono_font: SharedString,
) -> impl IntoElement {
    h_flex()
        .items_center()
        .gap(px(5.))
        .child(
            div()
                .px(px(5.))
                .py(px(1.))
                .rounded(px(4.))
                .bg(secondary.opacity(0.6))
                .border_1()
                .border_color(border.opacity(0.85))
                .text_size(px(10.))
                .font_family(mono_font)
                .text_color(muted_fg)
                .child(key),
        )
        .child(div().text_size(px(11.)).text_color(muted_fg).child(label))
}

impl Render for LauncherState {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_theme_mode = self.mode == LauncherMode::Themes;
        let has_favorites = !self.fav.read(cx).favorites.is_empty();
        let query_empty = self.input.read(cx).value().trim().is_empty();
        let show_favorites = !is_theme_mode && has_favorites && query_empty;
        let active_bang = self.list.read(cx).active_bang();
        let active_theme_name = self.active_theme_name.clone();

        let bg = cx.theme().background;
        let border = cx.theme().border;
        let fg = cx.theme().foreground;
        let muted_fg = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let secondary = cx.theme().secondary;
        let secondary_hover = cx.theme().secondary_hover;
        let title_bar = cx.theme().title_bar;
        let mono_font = cx.theme().mono_font_family.clone();

        v_flex()
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::toggle_favorite))
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(Self::toggle_themes))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if this.mode == LauncherMode::Apps
                    && e.keystroke.modifiers.control
                    && let Some(digit) = e.keystroke.key.chars().next().and_then(|c| c.to_digit(10))
                    && (1..=6).contains(&digit)
                {
                    let ix = digit.saturating_sub(1) as usize;
                    let item = this.fav.read(cx).favorites.get(ix).cloned();
                    if let Some(item) = item {
                        this.launch_and_hide(&item, window, cx);
                    }
                }
            }))
            .size_full()
            .bg(bg)
            .text_color(fg)
            .rounded(px(14.))
            .border_1()
            .border_color(border)
            .shadow_lg()
            .overflow_hidden()
            // ── Command Header ───────────────────────────────────────────────
            .child(
                h_flex()
                    .w_full()
                    .h(px(54.))
                    .px(px(16.))
                    .gap(px(10.))
                    .items_center()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(border.opacity(0.75))
                    .when(is_theme_mode, |this| {
                        this.child(
                            h_flex()
                                .id("back-to-apps")
                                .gap(px(5.))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded(px(6.))
                                .bg(secondary.opacity(0.55))
                                .border_1()
                                .border_color(border)
                                .hover(move |s| s.bg(secondary_hover))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.exit_themes_mode(false, window, cx);
                                }))
                                .child(
                                    Icon::new(IconName::ArrowLeft)
                                        .size(px(12.))
                                        .text_color(muted_fg),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child("Apps"),
                                ),
                        )
                        .child(
                            Icon::new(IconName::Palette)
                                .size(px(17.))
                                .text_color(primary),
                        )
                    })
                    .when(!is_theme_mode, |this| {
                        this.child(
                            Icon::new(IconName::Search)
                                .size(px(17.))
                                .text_color(if query_empty { muted_fg } else { primary }),
                        )
                        .when_some(active_bang, |this, bang| {
                            this.child(
                                h_flex()
                                    .gap(px(5.))
                                    .px(px(7.))
                                    .py(px(2.))
                                    .rounded(px(6.))
                                    .bg(primary.opacity(0.15))
                                    .border_1()
                                    .border_color(primary.opacity(0.35))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family(mono_font.clone())
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(primary)
                                            .child(bang.prefix),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(bang.name),
                                    ),
                            )
                        })
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.input).appearance(false).cleanable(true)),
                    )
                    .child(
                        h_flex()
                            .id("header-theme-toggle")
                            .gap(px(6.))
                            .px(px(9.))
                            .py(px(5.))
                            .rounded(px(7.))
                            .bg(if is_theme_mode {
                                primary.opacity(0.16)
                            } else {
                                secondary.opacity(0.4)
                            })
                            .border_1()
                            .border_color(if is_theme_mode {
                                primary.opacity(0.45)
                            } else {
                                border.opacity(0.8)
                            })
                            .hover(move |s| {
                                s.bg(secondary_hover.opacity(0.85))
                                    .border_color(primary.opacity(0.45))
                            })
                            .cursor_pointer()
                            .flex_shrink_0()
                            .on_click(cx.listener(|this, _, window, cx| match this.mode {
                                LauncherMode::Apps => this.enter_themes_mode(window, cx),
                                LauncherMode::Themes => this.exit_themes_mode(false, window, cx),
                            }))
                            .child(
                                Icon::new(IconName::Palette)
                                    .size(px(13.))
                                    .text_color(if is_theme_mode { primary } else { muted_fg }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if is_theme_mode { primary } else { fg })
                                    .child(if is_theme_mode { "Cancel" } else { "Themes" }),
                            ),
                    ),
            )
            // ── Pinned Favorites Strip ───────────────────────────────────────
            .when(show_favorites, |this| this.child(self.fav.clone()))
            // ── Results List ─────────────────────────────────────────────────
            .child(self.list.clone())
            // ── Footer Action Bar ────────────────────────────────────────────
            .child(
                h_flex()
                    .w_full()
                    .h(px(34.))
                    .px(px(14.))
                    .justify_between()
                    .items_center()
                    .flex_shrink_0()
                    .bg(title_bar)
                    .border_t_1()
                    .border_color(border.opacity(0.75))
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(7.))
                            .child(div().size(px(6.)).rounded_full().bg(primary))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(crate::consts::APP_NAME),
                            )
                            .child(div().text_xs().text_color(muted_fg.opacity(0.6)).child("·"))
                            .child(
                                h_flex()
                                    .id("footer-theme-pill")
                                    .gap(px(4.))
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(5.))
                                    .hover(move |s| s.bg(secondary.opacity(0.6)))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| match this.mode {
                                        LauncherMode::Apps => this.enter_themes_mode(window, cx),
                                        LauncherMode::Themes => {
                                            this.exit_themes_mode(false, window, cx)
                                        }
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(muted_fg)
                                            .child(active_theme_name),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(12.))
                            .when(!is_theme_mode, |this| {
                                this.child(footer_hint(
                                    "↵",
                                    "Open",
                                    secondary,
                                    border,
                                    muted_fg,
                                    mono_font.clone(),
                                ))
                                .child(footer_hint(
                                    "Ctrl+D",
                                    "Pin",
                                    secondary,
                                    border,
                                    muted_fg,
                                    mono_font.clone(),
                                ))
                                .child(footer_hint(
                                    "Ctrl+T",
                                    "Themes",
                                    secondary,
                                    border,
                                    muted_fg,
                                    mono_font.clone(),
                                ))
                                .child(footer_hint(
                                    "Esc",
                                    "Hide",
                                    secondary,
                                    border,
                                    muted_fg,
                                    mono_font.clone(),
                                ))
                            })
                            .when(is_theme_mode, |this| {
                                this.child(footer_hint(
                                    "↑↓",
                                    "Preview",
                                    secondary,
                                    border,
                                    muted_fg,
                                    mono_font.clone(),
                                ))
                                .child(footer_hint(
                                    "↵",
                                    "Apply",
                                    secondary,
                                    border,
                                    muted_fg,
                                    mono_font.clone(),
                                ))
                                .child(footer_hint(
                                    "Esc",
                                    "Cancel",
                                    secondary,
                                    border,
                                    muted_fg,
                                    mono_font.clone(),
                                ))
                            }),
                    ),
            )
    }
}
