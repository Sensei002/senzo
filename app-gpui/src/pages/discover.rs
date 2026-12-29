//! Discover and category pages: filters, poster grid, pagination, and the
//! metadata preview panel backed by the real `MetaDetails` model.

use gpui::{Context, Div, FontWeight, ObjectFit, SharedString, div, img, prelude::*, px, rgb};

use crate::{
    app::{DiscoverCategory, SenzoApp},
    backend::ServiceCommand,
    components::{
        badge, chip, ghost_button, panel, pill_button, poster_card, primary_button,
        secondary_button, skeleton_row, state_panel,
    },
    services::snapshot::{CatalogState, DiscoverPreview, SelectableOption},
    theme,
};

impl SenzoApp {
    pub(super) fn render_discover(&mut self, cx: &mut Context<Self>) -> Div {
        let discover = self.snapshot.discover.clone();
        let mut content = div().w_full().flex().flex_col().gap(px(18.0));

        // Category shortcuts (Movies, Shows, Anime, Kids) map to real Discover
        // type/genre selections so the routes behave like the Slint client.
        let mut category_row = div()
            .w_full()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(8.0));
        for category in DiscoverCategory::ALL {
            let selected = self.discover_category == category;
            category_row = category_row.child(
                chip(
                    format!("discover-category-{}", category.label()),
                    category.label(),
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.discover_category = category;
                    match category {
                        DiscoverCategory::All => {
                            this.send(ServiceCommand::SelectDiscoverType(0));
                            this.send(ServiceCommand::SelectDiscoverGenre(String::new()));
                        }
                        DiscoverCategory::Movies => {
                            this.send(ServiceCommand::SelectDiscoverTypeByValue(
                                "movie".to_owned(),
                            ));
                            this.send(ServiceCommand::SelectDiscoverGenre(String::new()));
                        }
                        DiscoverCategory::Shows => {
                            this.send(ServiceCommand::SelectDiscoverTypeByValue(
                                "series".to_owned(),
                            ));
                            this.send(ServiceCommand::SelectDiscoverGenre(String::new()));
                        }
                        DiscoverCategory::Anime => {
                            this.send(ServiceCommand::SelectDiscoverTypeByValue(
                                "anime".to_owned(),
                            ));
                            this.send(ServiceCommand::SelectDiscoverGenre(String::new()));
                        }
                        DiscoverCategory::Kids => {
                            this.send(ServiceCommand::SelectDiscoverTypeByValue(
                                "movie".to_owned(),
                            ));
                            this.send(ServiceCommand::SelectDiscoverGenre("Family".to_owned()));
                        }
                    }
                    cx.notify();
                })),
            );
        }
        content = content.child(category_row);

        // Filter controls: type, catalog, genre, and add-on extras.
        let mut filters = div().w_full().flex().flex_col().gap(px(10.0));
        if !discover.types.is_empty() {
            filters = filters.child(self.filter_row(
                "discover-type",
                "TYPE",
                &discover.types,
                |index| ServiceCommand::SelectDiscoverType(index),
                cx,
            ));
        }
        if !discover.catalogs.is_empty() {
            filters = filters.child(self.filter_row(
                "discover-catalog",
                "CATALOG",
                &discover.catalogs,
                |index| ServiceCommand::SelectDiscoverCatalog(index),
                cx,
            ));
        }
        if !discover.genres.is_empty() {
            let genres_for_chip = discover.genres.clone();
            filters = filters.child(self.filter_row(
                "discover-genre",
                "GENRE",
                &discover.genres,
                move |index| {
                    let value = genres_for_chip
                        .get(index)
                        .map(|option| option.value.clone())
                        .unwrap_or_default();
                    ServiceCommand::SelectDiscoverGenre(value)
                },
                cx,
            ));
        }
        for extra in &discover.extras {
            if extra.options.is_empty() {
                continue;
            }
            let extra_name = extra.name.clone();
            let options = extra.options.clone();
            let mut row = div().w_full().flex().items_center().gap(px(10.0));
            row = row.child(
                div()
                    .w(px(84.0))
                    .flex_none()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::text_muted()))
                    .child(extra.label.to_uppercase()),
            );
            let mut chips = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .min_w(px(0.0));
            for (option_index, option) in options.iter().enumerate() {
                let value = option.value.clone();
                let extra_name = extra_name.clone();
                chips = chips.child(
                    chip(
                        format!("discover-extra-{}-{option_index}", extra.name),
                        option.label.clone(),
                        option.selected,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::SelectDiscoverExtra {
                            extra: extra_name.clone(),
                            value: value.clone(),
                        });
                        cx.notify();
                    })),
                );
            }
            row = row.child(chips);
            filters = filters.child(row);
        }
        content = content.child(panel().p(px(14.0)).child(filters));

        // Active filter summary with reset.
        if !discover.active_filters.is_empty() {
            let mut active = div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap();
            active = active.child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::text_muted()))
                    .child("ACTIVE"),
            );
            for filter in &discover.active_filters {
                active = active.child(badge(filter.label.clone(), theme::accent()));
            }
            active = active.child(ghost_button("discover-reset", "Reset filters").on_click(
                cx.listener(|this, _, _, cx| {
                    this.discover_category = DiscoverCategory::All;
                    this.send(ServiceCommand::ResetDiscoverFilters);
                    cx.notify();
                }),
            ));
            content = content.child(active);
        }

        if !discover.selected_addon_installed {
            let addon_name = if discover.selected_addon_name.is_empty() {
                "add-on".to_owned()
            } else {
                discover.selected_addon_name.clone()
            };
            content = content.child(
                panel()
                    .p(px(14.0))
                    .border_color(rgb(theme::accent()))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::text_secondary()))
                            .child(format!(
                                "This catalog comes from {addon_name}, which is not installed in your profile yet."
                            )),
                    )
                    .child(
                        primary_button("discover-install-addon", format!("Install {addon_name}"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(ServiceCommand::InstallSelectedDiscoverAddon);
                                cx.notify();
                            })),
                    ),
            );
        }

        // Main split: results grid + preview panel.
        let mut body = div().w_full().flex().items_start().gap(px(18.0));

        let mut results = div().w_full().flex().flex_col().gap(px(14.0));
        match &discover.state {
            CatalogState::Loading => {
                results = results.child(skeleton_row(
                    "discover-loading",
                    6,
                    theme::POSTER_WIDTH,
                    theme::POSTER_HEIGHT,
                ));
            }
            CatalogState::Empty => {
                results = results.child(state_panel(
                    "No catalog results",
                    "This catalog returned no titles. Try another type, catalog, or genre filter.",
                    theme::text_muted(),
                ));
            }
            CatalogState::Failed(error) => {
                results = results.child(state_panel(
                    "Catalog request failed",
                    &format!("{error}. Check your connection and try again."),
                    theme::danger(),
                ));
                results = results.child(
                    secondary_button("discover-retry", "Retry catalog").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.send(ServiceCommand::ReloadDiscover);
                            cx.notify();
                        },
                    )),
                );
            }
            CatalogState::Ready(items) => {
                let mut grid = div().w_full().flex().flex_wrap().gap(px(14.0));
                for (index, item) in items.iter().enumerate() {
                    let to_select = item.clone();
                    let card = poster_card(
                        format!("discover-card-{index}"),
                        item,
                        theme::POSTER_WIDTH,
                        theme::POSTER_HEIGHT,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::SelectDiscoverPreview {
                            id: to_select.id.clone(),
                            media_type: to_select.media_type.clone(),
                            video_id: None,
                        });
                        cx.notify();
                    }));
                    grid = grid.child(card);
                }
                results = results.child(grid);
                if discover.has_next_page {
                    results = results.child(
                        secondary_button("discover-load-more", "Load more").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.send(ServiceCommand::DiscoverNextPage);
                                cx.notify();
                            },
                        )),
                    );
                }
            }
        }

        body = body.child(div().flex_1().min_w(px(0.0)).child(results));
        if let Some(preview) = &discover.preview {
            body = body.child(self.render_discover_preview(preview, cx));
        }
        content.child(body)
    }

    fn filter_row(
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
                chip(
                    SharedString::from(format!("{prefix}-{index}")),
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

    fn render_discover_preview(&self, preview: &DiscoverPreview, cx: &mut Context<Self>) -> Div {
        let mut column = div()
            .w(px(340.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.0));
        let art_url = preview
            .background
            .clone()
            .or_else(|| preview.poster.clone())
            .or_else(|| preview.logo.clone());
        let art = if let Some(url) = art_url {
            div()
                .w_full()
                .h(px(170.0))
                .rounded(px(theme::RADIUS_CONTROL))
                .overflow_hidden()
                .bg(rgb(theme::surface_raised()))
                .child(img(url).size_full().object_fit(ObjectFit::Cover))
        } else {
            div()
                .w_full()
                .h(px(170.0))
                .rounded(px(theme::RADIUS_CONTROL))
                .bg(rgb(theme::surface_raised()))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .text_color(rgb(theme::text_muted()))
                .child("No artwork")
        };

        let mut meta = div().flex().items_center().gap(px(8.0)).flex_wrap();
        if let Some(runtime) = &preview.runtime {
            meta = meta.child(badge(runtime.clone(), theme::text_secondary()));
        }
        if let Some(release) = &preview.release_info {
            meta = meta.child(badge(release.clone(), theme::text_secondary()));
        }
        if let Some(rating) = &preview.imdb_rating {
            meta = meta.child(badge(format!("IMDb {rating}"), theme::warning()));
        }

        let mut details = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::accent()))
                    .child(preview.media_type.to_uppercase()),
            )
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::text_primary()))
                    .child(preview.name.clone()),
            )
            .child(meta);

        if preview.loading {
            details = details.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::accent()))
                    .child("Loading full metadataâ€¦"),
            );
        }
        if let Some(error) = &preview.error {
            details = details.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::danger()))
                    .child(format!("Metadata error: {error}")),
            );
        }
        if let Some(description) = &preview.description {
            details = details.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_secondary()))
                    .line_clamp(5)
                    .child(description.clone()),
            );
        }
        if !preview.genres.is_empty() {
            let mut chips = div().flex().flex_wrap().gap(px(6.0));
            for genre in &preview.genres {
                chips = chips.child(badge(genre.clone(), theme::text_secondary()));
            }
            details = details.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::text_muted()))
                            .child("GENRES"),
                    )
                    .child(chips),
            );
        }
        if !preview.cast.is_empty() {
            details = details.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::text_muted()))
                            .child("CAST"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::text_secondary()))
                            .line_clamp(2)
                            .child(preview.cast.join(", ")),
                    ),
            );
        }
        if !preview.directors.is_empty() {
            details = details.child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::text_muted()))
                    .child(format!("Directed by {}", preview.directors.join(", "))),
            );
        }

        let mut actions = div().flex().items_center().gap(px(8.0)).flex_wrap();
        let show = preview.clone();
        actions = actions.child(
            pill_button("preview-show", "Show", true).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.open_details(show.id.clone(), show.media_type.clone(), None, cx);
                },
            )),
        );
        let library = preview.clone();
        actions = actions.child(
            secondary_button(
                "preview-library",
                if preview.is_in_library {
                    "In Library"
                } else {
                    "Add to Library"
                },
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(ServiceCommand::ToggleLibrary {
                    id: library.id.clone(),
                    media_type: library.media_type.clone(),
                    name: library.name.clone(),
                    poster: library.poster.clone(),
                });
                cx.notify();
            })),
        );
        let watched = preview.clone();
        actions = actions.child(
            secondary_button(
                "preview-watched",
                if preview.is_watched {
                    "Watched âœ“"
                } else {
                    "Mark watched"
                },
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(ServiceCommand::ToggleWatched {
                    id: watched.id.clone(),
                    watched: !watched.is_watched,
                });
                cx.notify();
            })),
        );
        if let Some(trailer) = preview.trailer_url.clone() {
            actions = actions.child(secondary_button("preview-trailer", "Trailer").on_click(
                cx.listener(move |_this, _, _, cx| {
                    cx.open_url(&trailer);
                }),
            ));
        }
        details = details.child(actions);

        column = column.child(
            panel()
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(art)
                .child(details),
        );
        column
    }
}
