use std::sync::Arc;
use std::time::Duration;

use crate::components::list::ToggleFavoriteEvent;
use crate::components::{fav::Fav, list::LauncherList};
use crate::platform;
use gpui_kit::component::{
    ActiveTheme, Icon, IconName,
    input::{Input, InputEvent, InputState},
    kbd,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use popmax_core::HotkeyEvent;
use popmax_core::{Item, Kind};

pub struct LauncherState {
    input: Entity<InputState>,
    list: Entity<LauncherList>,
    fav: Entity<Fav>,
    is_visible: bool,
    apps: Vec<Item>,
    themes: Vec<Item>,
    mode: LauncherMode,
}

#[derive(PartialEq)]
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
        FocusSearch
    ]
);

impl LauncherState {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        hotkey_rx: crossbeam_channel::Receiver<HotkeyEvent>,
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
        hotkey_rx: Option<crossbeam_channel::Receiver<HotkeyEvent>>,
    ) -> Self {
        let input = cx.new(|cx| {
            let input = InputState::new(window, cx).placeholder("Search...");

            input.focus(window, cx);

            input
        });

        let is_visible = true;

        // Phase 1 — fast: scan app names only, show list immediately with placeholder icons.
        let scan_entries = Arc::new(platform().scan());
        let mut apps: Vec<Item> = scan_entries
            .iter()
            .map(|e| Item {
                icon_path: None,
                ..e.item.clone()
            })
            .collect();

        apps.push(Item {
            id: "command:theme_switcher".to_string(),
            name: "Theme Switcher".to_string(),
            kind: Kind::Command,
            icon_path: None,
            running_command: None,
        });

        let themes: Vec<Item> = gpui_kit::component::ThemeRegistry::global(cx)
            .themes()
            .keys()
            .map(|k| Item {
                id: format!("theme:{}", k.to_string()),
                name: format!("Theme: {}", k.to_string()),
                kind: Kind::Command,
                icon_path: None,
                running_command: None,
            })
            .collect();

        let list = cx.new(|_cx| LauncherList::new(apps.clone()));

        // Phase 2 — background: extract all icons in parallel, then batch-update the list.
        let bg_entries = scan_entries.clone();
        cx.spawn_in(window, async move |this, cx| {
            let icons = cx
                .background_executor()
                .spawn(async move { platform().extract_icons(&bg_entries) })
                .await;
            this.update_in(cx, |this, _window, cx| {
                for (id, icon_path) in &icons {
                    if let Some(item) = this.apps.iter_mut().find(|i| i.id == *id) {
                        item.icon_path = icon_path.clone();
                    }
                }
                if this.mode == LauncherMode::Apps {
                    this.list.update(cx, |list, cx| {
                        list.apply_icons(&icons);
                        cx.notify();
                    });
                }

                let fresh_items: Vec<Item> = this.apps.clone();
                this.fav.update(cx, |fav, cx| {
                    let mut changed = false;
                    for f in &mut fav.favorites {
                        if let Some(matched) = fresh_items.iter().find(|i| i.id == f.id) {
                            if f.icon_path != matched.icon_path {
                                f.icon_path = matched.icon_path.clone();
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
            let input = state.read(cx).value();
            view.list.update(cx, |list, cx| {
                list.update_filtered(&input, cx);
            });
        })
        .detach();

        let fav = cx.new(|_cx| Fav::new());
        cx.observe(&fav, |this, _fav, cx| {
            let ids: Vec<String> = this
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
        })
        .detach();

        // Subscribe to ToggleFavoriteEvent and update favorite status accordingly
        cx.subscribe_in::<LauncherList, ToggleFavoriteEvent>(&list, window, toggle_fav)
            .detach();

        if let Some(hotkey_rx) = hotkey_rx {
            handle_hotkey(window, cx, hotkey_rx);
        }

        handle_focuse_loss(window, cx, &input);

        Self {
            input,
            list,
            fav,
            is_visible,
            apps,
            themes,
            mode: LauncherMode::Apps,
        }
    }

    fn get_item(&self, ix: usize, cx: &Context<Self>) -> Option<Item> {
        self.list.read(cx).items.get(ix).cloned()
    }

    fn select_next(&mut self, _: &SelectNext, _window: &mut Window, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| {
            list.select_next();
            cx.notify();
        });
    }

    fn select_prev(&mut self, _: &SelectPrev, _window: &mut Window, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| {
            list.select_prev();
            cx.notify();
        });
    }

    fn launch_item(&self, item: &Item) -> bool {
        let Some(command) = &item.running_command else {
            return false;
        };
        match platform().launch(command) {
            Ok(()) => true,
            Err(err) => {
                eprintln!("Failed to spawn command: {}", err);
                false
            }
        }
    }

    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.list.read(cx);
        let Some(ix) = list.selected_index else {
            // No item selected — check if the input is a bang shortcut
            let input = self.input.read(cx).value();
            if let Some((bang, query)) = popmax_core::bangs::parse_bang(&input) {
                let url = popmax_core::bangs::search_url(bang, query);
                if let Err(err) = platform().open_url(&url) {
                    eprintln!("Failed to open URL: {}", err);
                }
                hide_app(self, window, cx);
            }
            return;
        };
        let Some(item) = list.visible_item(ix) else {
            return;
        };

        if item.kind == Kind::Search {
            if let Err(err) = platform().open_url(&item.id) {
                eprintln!("Failed to open URL: {}", err);
            }
            hide_app(self, window, cx);
            return;
        }

        if self.launch_item(item) {
            hide_app(self, window, cx);
        }
    }

    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        hide_app(self, window, cx);
    }

    fn toggle_favorite(
        &mut self,
        _: &ToggleFavorite,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(selected_index) = self.list.read(cx).selected_index else {
            return;
        };

        let Some(item) = self.list.read(cx).visible_item(selected_index) else {
            return;
        };
        if item.kind == Kind::Search {
            return;
        };

        let id = item.id.clone();

        if !self.fav.read(cx).is_favorite(&id) {
            self.add_to_favorite_by_index(selected_index, cx);
        } else {
            self.remove_from_favorite_by_id(&id, cx);
        }
    }

    fn add_to_favorite_by_index(&self, ix: usize, cx: &mut Context<Self>) {
        let Some(item) = self.list.read(cx).visible_item(ix).cloned() else {
            return;
        };
        if item.kind == Kind::Search {
            return;
        }

        self.fav.update(cx, |fav, cx| {
            fav.add_favorite(item, cx);
        });
    }

    fn remove_from_favorite_by_id(&mut self, id: &str, cx: &mut Context<Self>) {
        self.fav.update(cx, |fav, cx| {
            fav.remove_favorite(id, cx);
        });
    }

    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
        });
    }
}

fn handle_hotkey(
    window: &mut Window,
    cx: &mut Context<'_, LauncherState>,
    hotkey_rx: crossbeam_channel::Receiver<HotkeyEvent>,
) {
    cx.spawn_in(window, async move |this, cx: &mut AsyncWindowContext| {
        loop {
            while let Ok(_event) = hotkey_rx.try_recv() {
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
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
        }
    })
    .detach();
}

fn handle_focuse_loss(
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
    platform().hide_window();
    this.is_visible = false;
    this.input.update(cx, |input, cx| {
        input.set_value("", window, cx);
    });
    this.mode = LauncherMode::Apps;
    this.list.update(cx, |list, cx| {
        list.items = this.apps.clone();
        list.search.clear();
        list.search.add(&list.items);
        list.update_filtered("", cx);
    });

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

    let is_fav = view.fav.read(cx).is_favorite(&item.id);
    if is_fav {
        view.fav
            .update(cx, |fav, cx| fav.remove_favorite(&item.id, cx));
    } else {
        view.fav.update(cx, |fav, cx| fav.add_favorite(item, cx));
    }

    let ids: Vec<String> = view
        .fav
        .read(cx)
        .favorites
        .iter()
        .map(|f| f.id.clone())
        .collect();
    view.list.update(cx, |list, cx| {
        list.favorite_ids = ids;
        cx.notify();
    })
}
impl Render for LauncherState {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_favorites = !self.fav.read(cx).favorites.is_empty();

        div()
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::toggle_favorite))
            .on_action(cx.listener(Self::focus_search))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.modifiers.control {
                    if let Some(digit) = e.keystroke.key.chars().next().and_then(|c| c.to_digit(10))
                    {
                        if digit >= 1 && digit <= 6 {
                            let ix = digit.saturating_sub(1) as usize;
                            let item = this.fav.read(cx).favorites.get(ix).cloned();
                            if let Some(item) = item {
                                if this.launch_item(&item) {
                                    hide_app(this, window, cx);
                                }
                            }
                        }
                    }
                }
            }))
            .bg(cx.theme().background)
            .rounded_xl()
            .p_2()
            .shadow_lg()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .h_full()
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .h_full()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .w_full()
                            .gap_2()
                            .items_center()
                            .w_full()
                            .gap_2()
                            .child(
                                Input::new(&self.input)
                                    .prefix(Icon::new(IconName::Search))
                                    .suffix(kbd::Kbd::new(Keystroke::parse("ctrl-k").unwrap()))
                                    .cleanable(true),
                            )
                            .child(
                                gpui_kit::component::button::Button::new("theme_btn")
                                    .icon(IconName::Settings)
                                    .on_click(|_event, _window, cx| {
                                        crate::components::theme_switcher::open(cx);
                                    }),
                            ),
                    )
                    .when(has_favorites, |this| this.child(self.fav.clone()))
                    .child(self.list.clone()),
            )
    }
}
