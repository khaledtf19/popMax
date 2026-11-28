use std::path::PathBuf;
use std::rc::Rc;

use crate::components::search::SearchEngine;
use crate::platform::platform;
use crate::types::{Item, Kind};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, IconName, VirtualListScrollHandle, h_flex, v_virtual_list};
use gpui_kit::img;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use popmax_core::ports::{AppLauncher, AssetLocator};

pub struct ToggleFavoriteEvent(pub usize);

pub struct LauncherList {
    pub items: Vec<Item>,
    pub filtered: Vec<usize>,
    pub selected_index: Option<usize>,
    item_sizes: Rc<Vec<Size<Pixels>>>,
    scroll_handle: VirtualListScrollHandle,
    pub favorite_ids: Vec<String>,
    pub search: SearchEngine,
    is_bang: bool,
    bang_item: Option<Item>,
}

impl EventEmitter<ToggleFavoriteEvent> for LauncherList {}

impl LauncherList {
    pub fn new(items: Vec<Item>) -> Self {
        let filtered = items
            .iter()
            .enumerate()
            .map(|(idx, _)| idx)
            .collect::<Vec<usize>>();
        let item_sizes = Rc::new(items.iter().map(|_| size(px(200.), px(56.))).collect());
        let mut search = SearchEngine::new();
        search.add(&items);
        Self {
            items,
            filtered,
            item_sizes,
            selected_index: None,
            scroll_handle: VirtualListScrollHandle::new(),
            favorite_ids: Vec::new(),
            search,
            is_bang: false,
            bang_item: None,
        }
    }

    pub fn is_favorite(&self, item: &Item) -> bool {
        self.favorite_ids.iter().any(|id| id == &item.id)
    }

    pub fn update_filtered(&mut self, input: &str, cx: &mut Context<Self>) {
        if let Some((bang, bang_query)) = crate::bangs::parse_bang(input) {
            let url = crate::bangs::search_url(bang, bang_query);
            self.is_bang = true;
            self.bang_item = Some(Item {
                id: url,
                name: format!("Search {} for: {}", bang.name, bang_query),
                kind: Kind::Search,
                icon_path: None,
                running_command: None,
            });
            self.filtered.clear();
            self.selected_index = Some(0);
            self.item_sizes = Rc::new(vec![size(px(200.), px(56.))]);
            cx.notify();

            return;
        }

        self.search.search(input);

        self.filtered = if input.trim().is_empty() {
            self.items.iter().enumerate().map(|(idx, _)| idx).collect()
        } else {
            self.search.results()
        };

        self.is_bang = false;
        self.bang_item = None;

        self.selected_index = if self.filtered.is_empty() {
            None
        } else {
            Some(0)
        };

        self.item_sizes = Rc::new(
            self.filtered
                .iter()
                .map(|_| size(px(200.), px(56.)))
                .collect(),
        );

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

    fn scroll_to_selected(&self) {
        if let Some(ix) = self.selected_index {
            self.scroll_handle
                .scroll_to_item(ix, ScrollStrategy::Center);
        }
    }

    pub fn visible_len(&self) -> usize {
        if self.is_bang {
            usize::from(self.bang_item.is_some())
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

        let idx = self.filtered.get(ix)?;
        self.items.get(*idx)
    }

    pub fn visible_item_index(&self, ix: usize) -> Option<usize> {
        if self.is_bang {
            None
        } else {
            self.filtered.get(ix).copied()
        }
    }

    /// Batch-update icon paths after background icon extraction completes.
    pub fn apply_icons(&mut self, icons: &[(String, Option<PathBuf>)]) {
        for (id, icon_path) in icons {
            if let Some(item) = self.items.iter_mut().find(|i| i.id == *id) {
                item.icon_path = icon_path.clone();
            }
        }
    }
}

impl Render for LauncherList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_virtual_list(
            cx.entity().clone(),
            "List",
            self.item_sizes.clone(),
            |view, visible_range, _, cx| {
                visible_range
                    .filter_map(|ix| {
                        let item = view.visible_item(ix)?;
                        let item_index = view.visible_item_index(ix);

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

                        Some(
                            h_flex()
                                .id(format!("item-{}", ix))
                                .gap_1()
                                .items_center()
                                .justify_between()
                                .w_full()
                                .h(px(56.))
                                .px_2()
                                .py_2()
                                .rounded_lg()
                                .when(view.selected_index == Some(ix), |this| {
                                    this.bg(cx.theme().background)
                                })
                                .hover(|this| this.bg(cx.theme().background.opacity(0.5)))
                                .cursor_pointer()
                                .on_click(cx.listener(move |list, _, _window, _cx| {
                                    list.selected_index = Some(ix);
                                    let Some(item) = list.visible_item(ix).cloned() else {
                                        return;
                                    };
                                    let launched = if item.kind == Kind::Search {
                                        platform().open_url(&item.id).map_err(|err| {
                                            eprintln!("Failed to open URL: {}", err);
                                        })
                                    } else if let Some(command) = item.running_command.as_ref() {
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
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_3()
                                        .child(icon)
                                        .child(Label::new(item.name.clone())),
                                )
                                .when_some(item_index, |this, item_index| {
                                    this.child(
                                        Button::new(format!("pin-{ix}"))
                                            .ghost()
                                            .icon(if view.is_favorite(item) {
                                                IconName::StarFill
                                            } else {
                                                IconName::Star
                                            })
                                            .on_click(cx.listener(move |_list, _, _, cx| {
                                                cx.stop_propagation();
                                                cx.emit(ToggleFavoriteEvent(item_index));
                                            })),
                                    )
                                }),
                        )
                    })
                    .collect()
            },
        )
        .bg(cx.theme().secondary)
        .p_1()
        .rounded_md()
        .track_scroll(&self.scroll_handle)
    }
}
