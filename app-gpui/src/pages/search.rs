//! Global catalog search page with local suggestions, per-catalog shelves and
//! independent next-page loading.

use gpui::{Context, Div, KeyDownEvent, SharedString, div, prelude::*, px, rgb};

use crate::{
    app::SenzoApp,
    backend::ServiceCommand,
    components::{
        chip, ghost_button, poster_card, primary_button, secondary_button, skeleton_row,
        state_panel, text_input_shell,
    },
    services::snapshot::{CatalogSnapshot, CatalogState},
    theme,
};

impl SenzoApp {
    pub(super) fn render_search(&mut self, cx: &mut Context<Self>) -> Div {
        let search = self.snapshot.search.clone();
        let mut content = div().w_full().flex().flex_col().gap(px(18.0));

        let field = text_input_shell(
            "page-search-input",
            &self.search_input,
            "Type a title and press Enter to search connected catalogsâ€¦",
            self.search_focused,
            &self.search_focus,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.search_focused = true;
            window.focus(&this.search_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            this.handle_search_key(event, window, cx);
        }));

        let mut input_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().flex_1().min_w(px(0.0)).child(field));
        input_row = input_row.child(primary_button("search-submit", "Search").on_click(
            cx.listener(|this, _, window, cx| {
                this.submit_search(window, cx);
            }),
        ));
        input_row = input_row.child(ghost_button("search-clear", "Clear").on_click(cx.listener(
            |this, _, _, cx| {
                this.search_input.clear();
                this.send(ServiceCommand::ClearSearch);
                cx.notify();
            },
        )));
        content = content.child(input_row);

        if !search.suggestions.is_empty() {
            let mut row = div().w_full().flex().flex_col().gap(px(8.0)).child(
                div()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(theme::text_muted()))
                    .child("LOCAL SUGGESTIONS"),
            );
            let mut chips = div().w_full().flex().flex_wrap().gap(px(8.0));
            for (index, suggestion) in search.suggestions.iter().enumerate() {
                let title = suggestion.name.clone();
                chips = chips.child(
                    chip(
                        format!("search-suggestion-{index}"),
                        format!("{} Â· {}", suggestion.name, suggestion.media_type),
                        false,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.search_input = title.clone();
                        this.submit_search(window, cx);
                    })),
                );
            }
            row = row.child(chips);
            content = content.child(row);
        }

        if search.query.is_empty() && search.catalogs.is_empty() {
            let mut hint = state_panel(
                "Search across your connected catalogs",
                "Type a title in the box above and press Enter, or pick a local suggestion. Results come from your installed Stremio add-ons.",
                theme::accent(),
            );
            if !search.has_addons {
                hint = hint.child(
                    primary_button("search-open-addons", "Open Add-ons").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.select_tab(crate::Tab::Addons, cx);
                        },
                    )),
                );
            }
            return content.child(hint);
        }

        if search.loading && !search.has_results {
            return content.child(skeleton_row(
                "search-loading",
                6,
                theme::POSTER_WIDTH,
                theme::POSTER_HEIGHT,
            ));
        }

        if search.catalogs.is_empty() {
            let message = if search.has_addons {
                "No connected catalog returned a match. Try a different query or check the add-on catalogs in Discover."
            } else {
                "You do not have any catalog add-ons installed yet. Open Add-ons to install one."
            };
            let mut panel = state_panel("No search results", message, theme::text_muted());
            if !search.has_addons {
                panel = panel.child(
                    primary_button("search-empty-addons", "Open Add-ons").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.select_tab(crate::Tab::Addons, cx);
                        },
                    )),
                );
            }
            return content.child(panel);
        }

        if let Some(error) = &search.error {
            content = content.child(state_panel(
                "Some search catalogs failed",
                error,
                theme::danger(),
            ));
        }

        content = content.child(
            div()
                .text_size(px(11.0))
                .text_color(rgb(theme::text_muted()))
                .child(format!(
                    "{} catalog result set(s) for â€œ{}â€",
                    search.catalog_count, search.query
                )),
        );

        for catalog in &search.catalogs {
            content = content.child(self.render_search_shelf(catalog, cx));
        }
        content
    }

    fn render_search_shelf(&self, catalog: &CatalogSnapshot, cx: &mut Context<Self>) -> Div {
        let status = match &catalog.state {
            CatalogState::Loading => "Loadingâ€¦".to_owned(),
            CatalogState::Ready(items) => format!("{} titles", items.len()),
            CatalogState::Empty => "No matches".to_owned(),
            CatalogState::Failed(_) => "Unavailable".to_owned(),
        };
        let mut section = div().w_full().flex().flex_col().gap(px(10.0)).child(
            crate::components::section_heading(catalog.title.clone(), status),
        );

        match &catalog.state {
            CatalogState::Loading => {
                section = section.child(skeleton_row(
                    &format!("search-shelf-{}", catalog.index),
                    5,
                    theme::POSTER_WIDTH,
                    theme::POSTER_HEIGHT,
                ));
            }
            CatalogState::Failed(error) => {
                section =
                    section.child(state_panel("Catalog search failed", error, theme::danger()));
            }
            CatalogState::Empty => {
                section = section.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(theme::text_muted()))
                        .child("No matches in this catalog."),
                );
            }
            CatalogState::Ready(items) => {
                let mut row = div()
                    .id(SharedString::from(format!("search-row-{}", catalog.index)))
                    .w_full()
                    .flex()
                    .gap(px(14.0))
                    .overflow_x_scroll()
                    .pb(px(6.0));
                for (item_index, item) in items.iter().enumerate() {
                    let to_open = item.clone();
                    let card = poster_card(
                        format!("search-{}-card-{item_index}", catalog.index),
                        item,
                        theme::POSTER_WIDTH,
                        theme::POSTER_HEIGHT,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_details(to_open.id.clone(), to_open.media_type.clone(), None, cx);
                    }));
                    row = row.child(card);
                }
                section = section.child(row);
                if catalog.has_next_page {
                    let index = catalog.index;
                    section = section.child(
                        secondary_button(
                            format!("search-more-{index}"),
                            "Load more from this catalog",
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::SearchNextPage { index });
                            cx.notify();
                        })),
                    );
                }
            }
        }
        section
    }
}
