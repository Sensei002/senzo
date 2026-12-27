//! Library page: type/sort filters, paged poster grid, watched/remove actions.

use gpui::{Context, Div, FontWeight, div, prelude::*, px, rgb};

use crate::{
    app::SenzoApp,
    backend::ServiceCommand,
    components::{ghost_button, panel, poster_card, primary_button, secondary_button, state_panel},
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
            return content.child(
                state_panel(
                    "Your library is empty",
                    "Add movies or series from Board, Discover, or a details page. Your SENZO library is stored in the shared local database.",
                    theme::TEXT_MUTED,
                )
                .child(
                    primary_button("library-open-discover", "Browse Discover").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.select_tab(crate::Tab::Discover, cx);
                        }),
                    ),
                ),
            );
        }

        content = content.child(
            div()
                .text_size(px(11.0))
                .text_color(rgb(theme::TEXT_MUTED))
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
                            "Watched ✓"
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
            content = content.child(secondary_button("library-load-more", "Load more").on_click(
                cx.listener(|this, _, _, cx| {
                    this.send(ServiceCommand::LibraryNextPage);
                    cx.notify();
                }),
            ));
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
                .text_color(rgb(theme::TEXT_MUTED))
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
