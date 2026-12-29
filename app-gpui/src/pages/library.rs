//! Library page: type/sort filters, paged poster grid, watched/remove actions,
//! and the local media library (folders, scans, indexed files).

use gpui::{Context, Div, FontWeight, KeyDownEvent, div, prelude::*, px, rgb};

use crate::{
    app::SenzoApp,
    backend::ServiceCommand,
    components::{
        danger_button, ghost_button, panel, poster_card, primary_button, secondary_button,
        section_heading, state_panel, text_input_shell,
    },
    services::snapshot::SelectableOption,
    theme,
};

impl SenzoApp {
    pub(super) fn render_library(&mut self, cx: &mut Context<Self>) -> Div {
        let library = self.snapshot.library.clone();
        let mut content = div().w_full().flex().flex_col().gap(px(18.0));

        let mut filters = div().w_full().flex().flex_col().gap(px(10.0));
        if !library.types.is_empty() {
            filters = filters.child(self.library_filter_row(
                "library-type",
                "TYPE",
                &library.types,
                |index| ServiceCommand::SelectLibraryType(index),
                cx,
            ));
        }
        if !library.sorts.is_empty() {
            filters = filters.child(self.library_filter_row(
                "library-sort",
                "SORT",
                &library.sorts,
                |index| ServiceCommand::SelectLibrarySort(index),
                cx,
            ));
        }
        content = content.child(panel().p(px(14.0)).child(filters));

        if library.items.is_empty() {
            content = content.child(
                state_panel(
                    "Your library is empty",
                    "Add movies or series from Board, Discover, or a details page. Your SENZO library is stored in the shared local database.",
                    theme::text_muted(),
                )
                .child(
                    primary_button("library-open-discover", "Browse Discover").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.select_tab(crate::Tab::Discover, cx);
                        }),
                    ),
                ),
            );
        } else {
            content = content.child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::text_muted()))
                    .child(format!("{} item(s) in this view", library.items.len())),
            );

            let mut grid = div().w_full().flex().flex_wrap().gap(px(16.0));
            for (index, item) in library.items.iter().enumerate() {
                let to_open = item.clone();
                let card = poster_card(
                    format!("library-card-{index}"),
                    item,
                    theme::POSTER_WIDTH,
                    theme::POSTER_HEIGHT,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_details(
                        to_open.id.clone(),
                        to_open.media_type.clone(),
                        to_open.video_id.clone(),
                        cx,
                    );
                }));

                let toggle_id = item.id.clone();
                let watched = item.is_watched;
                let remove_id = item.id.clone();
                let actions = div()
                    .w(px(theme::POSTER_WIDTH))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        ghost_button(
                            format!("library-watched-{index}"),
                            if watched {
                                "Watched âœ“"
                            } else {
                                "Mark watched"
                            },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::ToggleWatched {
                                id: toggle_id.clone(),
                                watched: !watched,
                            });
                            cx.notify();
                        })),
                    )
                    .child(
                        ghost_button(format!("library-remove-{index}"), "Remove").on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.send(ServiceCommand::RemoveFromLibrary {
                                    id: remove_id.clone(),
                                });
                                cx.notify();
                            }),
                        ),
                    );

                grid = grid.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .flex_none()
                        .child(card)
                        .child(actions),
                );
            }
            content = content.child(grid);

            if library.has_next_page {
                content =
                    content.child(secondary_button("library-load-more", "Load more").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.send(ServiceCommand::LibraryNextPage);
                            cx.notify();
                        }),
                    ));
            }
        }

        content = content.child(self.render_local_media_section(cx));
        content
    }

    fn render_local_media_section(&mut self, cx: &mut Context<Self>) -> Div {
        let local = self.snapshot.local_library.clone();
        let mut content = div().w_full().flex().flex_col().gap(px(14.0));

        content = content.child(div().h(px(1.0)).w_full().bg(rgb(theme::divider())));
        content = content.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(17.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(theme::text_primary()))
                                .child("Local media"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(theme::text_muted()))
                                .child(format!(
                                    "{} folder(s) Â· {} indexed item(s)",
                                    local.roots.len(),
                                    local.items.len()
                                )),
                        ),
                ),
        );

        let root_input = text_input_shell(
            "local-root-path",
            &self.local_root_input,
            "Folder path, e.g. D:\\Movies",
            self.local_root_focused,
            &self.local_root_focus,
        )
        .flex_1()
        .on_click(cx.listener(|this, _, window, cx| {
            this.local_root_focused = true;
            window.focus(&this.local_root_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            match event.keystroke.key.as_str() {
                "backspace" => {
                    cx.stop_propagation();
                    this.local_root_input.pop();
                    cx.notify();
                }
                "escape" => {
                    cx.stop_propagation();
                    this.local_root_input.clear();
                    this.local_root_focused = false;
                    cx.notify();
                }
                "enter" => {
                    cx.stop_propagation();
                    let path = this.local_root_input.trim().to_owned();
                    if !path.is_empty() {
                        this.send(ServiceCommand::LocalAddRoot(path));
                        this.local_root_input.clear();
                    }
                    cx.notify();
                }
                _ => {
                    if let Some(ch) = event.keystroke.key_char.as_deref()
                        && !ch.is_empty()
                        && !event.keystroke.modifiers.control
                        && !event.keystroke.modifiers.platform
                        && !event.keystroke.modifiers.alt
                    {
                        cx.stop_propagation();
                        this.local_root_input.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }));
        content = content.child(
            panel()
                .p(px(12.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(root_input)
                .child(
                    primary_button("local-root-add", "Add folder").on_click(cx.listener(
                        |this, _, _, cx| {
                            let path = this.local_root_input.trim().to_owned();
                            if !path.is_empty() {
                                this.send(ServiceCommand::LocalAddRoot(path));
                                this.local_root_input.clear();
                            }
                            cx.notify();
                        },
                    )),
                ),
        );

        if let Some(error) = local.error.as_deref() {
            content = content.child(state_panel("Local library error", error, theme::danger()));
        }
        if local.loading {
            content = content.child(state_panel(
                "Scanning media folder",
                &format!(
                    "Visited {} entries and indexed {} media file(s).",
                    local.scan.visited, local.scan.matched
                ),
                theme::accent(),
            ));
        }
        content = content.child(section_heading(
            "Media folders",
            format!("{} configured", local.roots.len()),
        ));
        for (index, root) in local.roots.iter().enumerate() {
            let id = root.id.clone();
            let enabled = root.enabled;
            let scan_id = id.clone();
            let remove_id = id.clone();
            let last_scan = root
                .last_scan_at
                .map(|time| {
                    chrono::DateTime::<chrono::Utc>::from_timestamp(time, 0)
                        .map(|date| date.format("%Y-%m-%d %H:%M").to_string())
                        .unwrap_or_else(|| "unknown".to_owned())
                })
                .unwrap_or_else(|| "Not scanned yet".to_owned());
            content = content.child(
                panel()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(theme::text_primary()))
                                            .child(root.path.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(rgb(if root.last_error.is_some() {
                                                theme::danger()
                                            } else {
                                                theme::text_muted()
                                            }))
                                            .child(root.last_error.clone().unwrap_or(last_scan)),
                                    ),
                            )
                            .child(
                                secondary_button(
                                    format!("local-root-enable-{index}"),
                                    if enabled { "Enabled" } else { "Disabled" },
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(ServiceCommand::LocalSetRootEnabled {
                                            id: id.clone(),
                                            enabled: !enabled,
                                        });
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                secondary_button(format!("local-root-scan-{index}"), "Scan now")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.send(ServiceCommand::LocalScanRoot(scan_id.clone()));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                danger_button(format!("local-root-remove-{index}"), "Remove")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.send(ServiceCommand::LocalRemoveRoot(
                                            remove_id.clone(),
                                        ));
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }

        content = content.child(section_heading(
            "Indexed media",
            format!("{} item(s)", local.items.len()),
        ));
        if local.items.is_empty() && local.roots.is_empty() {
            content = content.child(state_panel(
                "No local media folders",
                "Add a folder path above to scan your movies and series. The index remains on this device.",
                theme::text_secondary(),
            ));
        } else if local.items.is_empty() {
            content = content.child(state_panel(
                "No media indexed yet",
                "Scan one of your media folders to populate the local library.",
                theme::text_secondary(),
            ));
        }
        for (index, item) in local.items.iter().enumerate() {
            let id = item.id.clone();
            let episode = match (item.season, item.episode) {
                (Some(season), Some(episode)) => format!(" Â· S{season:02}E{episode:02}"),
                _ => String::new(),
            };
            content = content.child(
                panel()
                    .p(px(11.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::text_primary()))
                                    .child(format!("{}{}", item.title, episode)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(format!("{} Â· {}", item.media_type, item.path)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(crate::downloads::format_bytes(item.size_bytes)),
                            ),
                    )
                    .child(
                        primary_button(format!("local-media-play-{index}"), "Play").on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.send(ServiceCommand::LocalPlay(id.clone()));
                                this.navigate(crate::app::Route::Player, cx);
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        content
    }

    fn library_filter_row(
        &self,
        prefix: &str,
        label: &str,
        options: &[SelectableOption],
        command: impl Fn(usize) -> ServiceCommand + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut row = div().w_full().flex().items_center().gap(px(10.0));
        row = row.child(
            div()
                .w(px(84.0))
                .flex_none()
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::text_muted()))
                .child(label.to_owned()),
        );
        let mut chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .min_w(px(0.0));
        for (index, option) in options.iter().enumerate() {
            let command = command(index);
            chips = chips.child(
                crate::components::chip(
                    format!("{prefix}-{index}"),
                    option.label.clone(),
                    option.selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(command.clone());
                    cx.notify();
                })),
            );
        }
        row.child(chips)
    }
}
