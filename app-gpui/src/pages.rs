//! GPUI page renderers. Views only display `AppSnapshot` values and dispatch
//! typed `ServiceCommand`s; all data and side effects live in the service host.

use gpui::{
    Context, Div, FontWeight, SharedString, StatefulInteractiveElement, div, img, prelude::*, px,
    rgb,
};

use crate::{
    Section, SenzoApp,
    backend::ServiceCommand,
    components::{
        action_button, filter_chip, panel, poster_card, section_heading, skeleton_row, state_panel,
    },
    services::snapshot::{CatalogSnapshot, CatalogState, DetailsSnapshot, MediaCard},
    theme,
};

impl SenzoApp {
    fn open_card(&mut self, card: &MediaCard, cx: &mut Context<Self>) {
        self.send(ServiceCommand::OpenDetails {
            id: card.id.clone(),
            media_type: card.media_type.clone(),
            video_id: None,
        });
        if self.section != Section::Details {
            self.previous_section = self.section;
            self.section = Section::Details;
        }
        cx.notify();
    }

    fn close_details(&mut self, cx: &mut Context<Self>) {
        if self.section == Section::Details {
            self.section = self.previous_section;
        }
        cx.notify();
    }

    pub(crate) fn render_content(&self, cx: &mut Context<Self>) -> Div {
        if let Some(error) = &self.startup_error {
            return state_panel(
                "SENZO services could not start",
                &format!(
                    "{error}. The existing SENZO database and core runtime are required to load real data. Fix the error above and relaunch the application."
                ),
                theme::DANGER,
            );
        }
        if self.section == Section::Details {
            if let Some(details) = &self.snapshot.details {
                return self.render_details(details, cx);
            }
        }
        match self.section {
            Section::Home => self.render_home(cx),
            Section::Discover
            | Section::Movies
            | Section::Shows
            | Section::Anime
            | Section::Kids => self.render_discover(cx),
            Section::Search => self.render_search(cx),
            Section::Library => self.render_library(cx),
            Section::Calendar => self.render_calendar(cx),
            Section::Details => self.render_placeholder(cx),
            _ => self.render_placeholder(cx),
        }
    }

    fn render_home(&self, cx: &mut Context<Self>) -> Div {
        let snapshot = &self.snapshot;
        let mut content = div().w_full().flex().flex_col().gap_6();

        if let Some(hero) = snapshot.hero() {
            content = content.child(self.render_hero(hero, cx));
        }

        if !snapshot.continue_watching.is_empty() {
            let mut row = div()
                .id("continue-watching-row")
                .w_full()
                .flex()
                .gap_3()
                .overflow_x_scroll()
                .pb(px(6.0));
            for (index, item) in snapshot.continue_watching.iter().enumerate() {
                let card = poster_card(format!("continue-watching-{index}"), item);
                let to_open = item.clone();
                row = row.child(card.on_click(cx.listener(move |this, _, _, cx| {
                    this.open_card(&to_open, cx);
                })));
            }
            content = content.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(section_heading("Continue watching", ""))
                    .child(row),
            );
        }

        if snapshot.catalogs.is_empty() {
            if snapshot.board_loading {
                content = content.child(skeleton_row("board-loading", 5));
            } else {
                content = content.child(state_panel(
                    "No catalogs are available yet",
                    "Install or enable an add-on with catalogs, then refresh. Your local database was opened successfully.",
                    theme::ACCENT,
                ));
            }
        } else {
            for (index, catalog) in snapshot.catalogs.iter().enumerate() {
                content = content.child(self.render_catalog_shelf(index, catalog, cx));
            }
        }
        content
    }

    fn render_hero(&self, item: &MediaCard, cx: &mut Context<Self>) -> Div {
        let art = if let Some(url) = item.background.clone().or_else(|| item.poster.clone()) {
            div()
                .w(px(320.0))
                .h(px(190.0))
                .flex_none()
                .rounded_lg()
                .overflow_hidden()
                .bg(rgb(theme::SURFACE_RAISED))
                .child(img(url).size_full().object_fit(gpui::ObjectFit::Cover))
        } else {
            div()
                .w(px(320.0))
                .h(px(190.0))
                .flex_none()
                .rounded_lg()
                .bg(rgb(theme::SURFACE_RAISED))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(theme::TEXT_MUTED))
                .child("No artwork")
        };

        let mut meta = div().flex().items_center().gap_3();
        if let Some(release) = &item.release_info {
            meta = meta.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(release.clone()),
            );
        }
        if let Some(rating) = &item.imdb_rating {
            meta = meta.child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(theme::SURFACE_RAISED))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::WARNING))
                    .child(format!("IMDb {rating}")),
            );
        }

        let mut info = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::ACCENT))
                    .child("FROM YOUR CONNECTED CATALOGS"),
            )
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::TEXT_PRIMARY))
                    .child(item.name.clone()),
            )
            .child(meta);
        if let Some(description) = &item.description {
            info = info.child(
                div()
                    .text_sm()
                    .truncate()
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(description.clone()),
            );
        }
        let to_open = item.clone();
        info = info.child(
            action_button("hero-open-details", "View details", true).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.open_card(&to_open, cx);
                },
            )),
        );

        panel()
            .p(px(24.0))
            .flex()
            .items_center()
            .gap_6()
            .child(info)
            .child(art)
    }

    fn render_catalog_shelf(
        &self,
        index: usize,
        catalog: &CatalogSnapshot,
        cx: &mut Context<Self>,
    ) -> Div {
        let status = match &catalog.state {
            CatalogState::Loading => "Loading…".to_owned(),
            CatalogState::Ready(items) => format!("{} titles", items.len()),
            CatalogState::Empty => "Empty".to_owned(),
            CatalogState::Failed(_) => "Unavailable".to_owned(),
        };
        let section = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(section_heading(catalog.title.clone(), status));

        match &catalog.state {
            CatalogState::Loading => section.child(skeleton_row(&format!("shelf-{index}"), 5)),
            CatalogState::Failed(error) => section.child(state_panel(
                "Catalog failed to load",
                &format!("{error}. Check your connection or add-on, then refresh catalogs."),
                theme::DANGER,
            )),
            CatalogState::Empty => section.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::TEXT_MUTED))
                    .child("No titles in this catalog."),
            ),
            CatalogState::Ready(items) => {
                let mut row = div()
                    .id(SharedString::from(format!("catalog-row-{index}")))
                    .w_full()
                    .flex()
                    .gap_3()
                    .overflow_x_scroll()
                    .pb(px(6.0));
                for (item_index, item) in items.iter().enumerate() {
                    let card = poster_card(format!("catalog-{index}-card-{item_index}"), item);
                    let to_open = item.clone();
                    row = row.child(card.on_click(cx.listener(move |this, _, _, cx| {
                        this.open_card(&to_open, cx);
                    })));
                }
                section.child(row)
            }
        }
    }

    fn render_chip_row(
        &self,
        prefix: &str,
        options: &[crate::services::snapshot::SelectableOption],
        command: impl Fn(usize) -> ServiceCommand + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut row = div().w_full().flex().flex_wrap().gap_2();
        for (index, option) in options.iter().enumerate() {
            let chip = filter_chip(
                format!("{prefix}-{index}"),
                option.label.clone(),
                option.selected,
            );
            let command = command(index);
            row = row.child(chip.on_click(cx.listener(move |this, _, _, cx| {
                this.send(command.clone());
                cx.notify();
            })));
        }
        row
    }

    fn render_discover(&self, cx: &mut Context<Self>) -> Div {
        let discover = &self.snapshot.discover;
        let mut content = div().w_full().flex().flex_col().gap_5();

        let mut filters = div().w_full().flex().flex_col().gap_2();
        if !discover.types.is_empty() {
            filters = filters.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("TYPE"),
                    )
                    .child(self.render_chip_row(
                        "discover-type",
                        &discover.types,
                        ServiceCommand::SelectDiscoverType,
                        cx,
                    )),
            );
        }
        if !discover.catalogs.is_empty() {
            filters = filters.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("CATALOG"),
                    )
                    .child(self.render_chip_row(
                        "discover-catalog",
                        &discover.catalogs,
                        ServiceCommand::SelectDiscoverCatalog,
                        cx,
                    )),
            );
        }
        for (extra_index, extra) in discover.extras.iter().enumerate() {
            if extra.options.is_empty() {
                continue;
            }
            let extras_for_chip = extra.options.clone();
            filters = filters.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child(extra.name.to_uppercase()),
                    )
                    .child(self.render_chip_row(
                        &format!("discover-extra-{extra_index}"),
                        &extras_for_chip,
                        move |option_index| ServiceCommand::SelectDiscoverExtra {
                            extra_index,
                            option_index,
                        },
                        cx,
                    )),
            );
        }
        content = content.child(panel().p(px(16.0)).child(filters));

        match &discover.state {
            CatalogState::Loading => content = content.child(skeleton_row("discover-loading", 6)),
            CatalogState::Empty => {
                content = content.child(state_panel(
                    "No catalog results",
                    "This catalog returned no titles. Try another type, catalog or genre filter.",
                    theme::TEXT_MUTED,
                ))
            }
            CatalogState::Failed(error) => {
                content = content.child(state_panel(
                    "Catalog request failed",
                    &format!("{error}. Use Retry catalog below."),
                    theme::DANGER,
                ));
                content = content.child(
                    action_button("discover-retry", "Retry catalog", false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.send(ServiceCommand::ReloadDiscover);
                            cx.notify();
                        },
                    )),
                );
            }
            CatalogState::Ready(items) => {
                let mut grid = div().w_full().flex().flex_wrap().gap_3();
                for (index, item) in items.iter().enumerate() {
                    let card = poster_card(format!("discover-card-{index}"), item);
                    let to_open = item.clone();
                    grid = grid.child(card.on_click(cx.listener(move |this, _, _, cx| {
                        this.open_card(&to_open, cx);
                    })));
                }
                content = content.child(grid);
                if discover.has_next_page {
                    content = content.child(
                        action_button("discover-load-more", "Load more", false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.send(ServiceCommand::DiscoverNextPage);
                                cx.notify();
                            }),
                        ),
                    );
                }
            }
        }
        content
    }

    fn render_search(&self, cx: &mut Context<Self>) -> Div {
        let search = &self.snapshot.search;
        let field = div()
            .id("search-field")
            .focusable()
            .w_full()
            .px_4()
            .py_3()
            .rounded_md()
            .bg(rgb(theme::SURFACE_RAISED))
            .border_1()
            .border_color(if self.search_focused {
                rgb(theme::ACCENT)
            } else {
                rgb(theme::CARD_BORDER)
            })
            .cursor_pointer()
            .on_click(cx.listener(|this, _, window, cx| {
                this.search_focused = true;
                window.focus(&this.focus_handle, cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                if key == "enter" {
                    let query = this.search_query.trim().to_owned();
                    if !query.is_empty() {
                        this.send(ServiceCommand::SubmitSearch(query));
                    }
                } else if key == "backspace" {
                    this.search_query.pop();
                    let query = this.search_query.clone();
                    this.send(ServiceCommand::LocalSearchChanged(query));
                    cx.notify();
                } else if key == "escape" {
                    this.search_query.clear();
                    this.search_focused = false;
                    this.send(ServiceCommand::ClearSearch);
                    cx.notify();
                } else if let Some(ch) = event.keystroke.key_char.as_deref()
                    && !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.platform
                    && this.search_query.len() < 120
                {
                    this.search_query.push_str(ch);
                    let query = this.search_query.clone();
                    this.send(ServiceCommand::LocalSearchChanged(query));
                    cx.notify();
                }
            }))
            .child(if self.search_query.is_empty() {
                "Type a title and press Enter to search connected catalogs…".to_owned()
            } else {
                self.search_query.clone()
            })
            .text_sm()
            .text_color(if self.search_query.is_empty() {
                rgb(theme::TEXT_MUTED)
            } else {
                rgb(theme::TEXT_PRIMARY)
            });

        let submit = action_button("search-submit", "Search", true).on_click(cx.listener(
            |this, _, _, cx| {
                let query = this.search_query.trim().to_owned();
                if !query.is_empty() {
                    this.send(ServiceCommand::SubmitSearch(query));
                }
                cx.notify();
            },
        ));
        let clear = action_button("search-clear", "Clear", false).on_click(cx.listener(
            |this, _, _, cx| {
                this.search_query.clear();
                this.send(ServiceCommand::ClearSearch);
                cx.notify();
            },
        ));

        let mut content = div().w_full().flex().flex_col().gap_5().child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(field)
                .child(submit)
                .child(clear),
        );

        if !search.suggestions.is_empty() {
            let mut row = div().w_full().flex().flex_wrap().gap_2();
            for (index, suggestion) in search.suggestions.iter().enumerate() {
                let label = format!("{} · {}", suggestion.name, suggestion.media_type);
                let query = suggestion.name.clone();
                row = row.child(
                    filter_chip(format!("search-suggestion-{index}"), label, false).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.search_query = query.clone();
                            this.send(ServiceCommand::SubmitSearch(query.clone()));
                            cx.notify();
                        }),
                    ),
                );
            }
            content = content.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("SUGGESTIONS"),
                    )
                    .child(row),
            );
        }

        if search.query.is_empty() && search.catalogs.is_empty() {
            return content.child(state_panel(
                "Search across your connected catalogs",
                "Type a title above, press Enter, or pick a suggestion. Results come from your installed Stremio add-ons.",
                theme::ACCENT,
            ));
        }

        if search.loading && !search.has_results {
            content = content.child(skeleton_row("search-loading", 5));
        } else if search.catalogs.is_empty() && !search.loading {
            content = content.child(state_panel(
                "No search results",
                "No connected catalog returned a match. Try a different query or install more add-ons.",
                theme::TEXT_MUTED,
            ));
        } else {
            for (index, catalog) in search.catalogs.iter().enumerate() {
                content = content.child(self.render_catalog_shelf(index, catalog, cx));
            }
            content = content.child(
                action_button("search-load-more", "Load more results", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.send(ServiceCommand::SearchNextPage);
                        cx.notify();
                    }),
                ),
            );
        }
        content
    }

    fn render_library(&self, cx: &mut Context<Self>) -> Div {
        let library = &self.snapshot.library;
        let mut content = div().w_full().flex().flex_col().gap_5();

        let mut filters = div().w_full().flex().flex_col().gap_2();
        if !library.types.is_empty() {
            filters = filters.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("TYPE"),
                    )
                    .child(self.render_chip_row(
                        "library-type",
                        &library.types,
                        ServiceCommand::SelectLibraryType,
                        cx,
                    )),
            );
        }
        if !library.sorts.is_empty() {
            filters = filters.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("SORT"),
                    )
                    .child(self.render_chip_row(
                        "library-sort",
                        &library.sorts,
                        ServiceCommand::SelectLibrarySort,
                        cx,
                    )),
            );
        }
        content = content.child(panel().p(px(16.0)).child(filters));

        if library.items.is_empty() {
            return content.child(state_panel(
                "Your library is empty",
                "Add movies or series from Home, Discover or Details. Your SENZO library is stored in the shared local database.",
                theme::TEXT_MUTED,
            ));
        }

        let mut grid = div().w_full().flex().flex_wrap().gap_3();
        for (index, item) in library.items.iter().enumerate() {
            let card = poster_card(format!("library-card-{index}"), item);
            let to_open = item.clone();
            grid = grid.child(card.on_click(cx.listener(move |this, _, _, cx| {
                this.open_card(&to_open, cx);
            })));
        }
        content = content.child(grid);
        if library.has_next_page {
            content = content.child(
                action_button("library-load-more", "Load more", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.send(ServiceCommand::LibraryNextPage);
                        cx.notify();
                    },
                )),
            );
        }
        content
    }

    fn render_calendar(&self, cx: &mut Context<Self>) -> Div {
        let calendar = &self.snapshot.calendar;
        let prev = action_button("calendar-prev", "← Previous", false).on_click(cx.listener(
            |this, _, _, cx| {
                this.send(ServiceCommand::CalendarPrev);
                cx.notify();
            },
        ));
        let next = action_button("calendar-next", "Next →", false).on_click(cx.listener(
            |this, _, _, cx| {
                this.send(ServiceCommand::CalendarNext);
                cx.notify();
            },
        ));
        let mut content = div().w_full().flex().flex_col().gap_4().child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::TEXT_PRIMARY))
                        .child(calendar.month_label.clone()),
                )
                .child(div().flex().gap_2().child(prev).child(next)),
        );

        if calendar.loading {
            return content.child(skeleton_row("calendar-loading", 4));
        }
        if calendar.days.is_empty() {
            return content.child(state_panel(
                "No upcoming episodes this month",
                "Library series with episode notifications appear here when their add-ons provide release dates.",
                theme::TEXT_MUTED,
            ));
        }

        for (day_index, day) in calendar.days.iter().enumerate() {
            let mut row = div().w_full().flex().flex_wrap().gap_3();
            for (item_index, item) in day.items.iter().enumerate() {
                let card = poster_card(format!("calendar-{day_index}-card-{item_index}"), item);
                let to_open = item.clone();
                row = row.child(card.on_click(cx.listener(move |this, _, _, cx| {
                    this.open_card(&to_open, cx);
                })));
            }
            content = content.child(
                panel()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::ACCENT))
                            .child(format!("Day {}", day.day)),
                    )
                    .child(row),
            );
        }
        content
    }

    fn render_details(&self, details: &DetailsSnapshot, cx: &mut Context<Self>) -> Div {
        let back = action_button("details-back", "← Back", false).on_click(cx.listener(
            |this, _, _, cx| {
                this.send(ServiceCommand::CloseDetails);
                this.close_details(cx);
                cx.notify();
            },
        ));

        let artwork: Div = if let Some(url) = details
            .background
            .clone()
            .or_else(|| details.poster.clone())
        {
            div()
                .w(px(240.0))
                .h(px(340.0))
                .flex_none()
                .rounded_lg()
                .overflow_hidden()
                .bg(rgb(theme::SURFACE_RAISED))
                .child(img(url).size_full().object_fit(gpui::ObjectFit::Cover))
        } else {
            div()
                .w(px(240.0))
                .h(px(340.0))
                .flex_none()
                .rounded_lg()
                .bg(rgb(theme::SURFACE_RAISED))
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(rgb(theme::TEXT_MUTED))
                .child("No artwork")
        };

        let mut meta = div().flex().items_center().gap_3();
        if let Some(release) = &details.release_info {
            meta = meta.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(release.clone()),
            );
        }
        if let Some(runtime) = &details.runtime {
            meta = meta.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(runtime.clone()),
            );
        }
        if let Some(rating) = &details.imdb_rating {
            meta = meta.child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(theme::SURFACE_RAISED))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::WARNING))
                    .child(format!("IMDb {rating}")),
            );
        }

        let mut info = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::ACCENT))
                    .child(details.media_type.to_uppercase()),
            )
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::TEXT_PRIMARY))
                    .child(details.name.clone()),
            )
            .child(meta)
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme::TEXT_MUTED))
                    .child(details.id.clone()),
            );

        if !details.genres.is_empty() {
            info = info.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme::VIOLET))
                    .truncate()
                    .child(details.genres.join(" · ")),
            );
        }
        if let Some(description) = &details.description {
            info = info.child(
                div()
                    .text_sm()
                    .truncate()
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(description.clone()),
            );
        }

        let library_label = if details.is_in_library {
            "Remove from Library"
        } else {
            "Add to Library"
        };
        let toggle_library = action_button("details-toggle-library", library_label, true).on_click(
            cx.listener(move |this, _, _, cx| {
                let details = &this.snapshot.details;
                if let Some(details) = details {
                    this.send(ServiceCommand::ToggleLibrary {
                        id: details.id.clone(),
                        media_type: details.media_type.clone(),
                        name: details.name.clone(),
                        poster: details.poster.clone(),
                    });
                }
                cx.notify();
            }),
        );
        let mut actions = div().flex().items_center().gap_3().child(toggle_library);
        if details.is_in_library {
            actions = actions.child(
                action_button("details-toggle-watched", "Mark watched", false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        if let Some(details) = &this.snapshot.details {
                            this.send(ServiceCommand::ToggleWatched {
                                id: details.id.clone(),
                                watched: true,
                            });
                        }
                        cx.notify();
                    }),
                ),
            );
        }
        info = info.child(actions);

        let mut content = div().w_full().flex().flex_col().gap_5().child(back).child(
            panel()
                .p(px(24.0))
                .flex()
                .gap_6()
                .child(artwork)
                .child(info),
        );

        if details.loading {
            content = content.child(state_panel(
                "Loading metadata",
                "Requesting metadata and streams from your connected add-ons…",
                theme::ACCENT,
            ));
        } else if let Some(error) = &details.error {
            content = content.child(state_panel(
                "Metadata unavailable",
                &format!("{error}. Try another title or refresh."),
                theme::DANGER,
            ));
        }

        if !details.seasons.is_empty() {
            let mut season_row = div().w_full().flex().flex_wrap().gap_2();
            for season in &details.seasons {
                let season_value = *season;
                season_row = season_row.child(
                    filter_chip(
                        format!("details-season-{season_value}"),
                        format!("Season {season_value}"),
                        self.active_season == season_value,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_season = season_value;
                        cx.notify();
                    })),
                );
            }
            let active_season = if details.seasons.contains(&self.active_season) {
                self.active_season
            } else {
                details.seasons[0]
            };
            let mut episodes = div().w_full().flex().flex_col().gap_2();
            for episode in details
                .episodes
                .iter()
                .filter(|episode| episode.season == active_season)
            {
                let mut row = panel()
                    .p(px(12.0))
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(34.0))
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::ACCENT))
                            .child(format!("{:02}", episode.episode)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(theme::TEXT_PRIMARY))
                                    .truncate()
                                    .child(if episode.title.is_empty() {
                                        format!("Episode {}", episode.episode)
                                    } else {
                                        episode.title.clone()
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(theme::TEXT_MUTED))
                                    .truncate()
                                    .child(
                                        episode
                                            .overview
                                            .clone()
                                            .or_else(|| episode.released.clone())
                                            .unwrap_or_default(),
                                    ),
                            ),
                    );
                if let Some(thumbnail) = &episode.thumbnail {
                    row = row.child(
                        div()
                            .w(px(96.0))
                            .h(px(54.0))
                            .flex_none()
                            .rounded_md()
                            .overflow_hidden()
                            .bg(rgb(theme::SURFACE_RAISED))
                            .child(
                                img(thumbnail.clone())
                                    .size_full()
                                    .object_fit(gpui::ObjectFit::Cover),
                            ),
                    );
                }
                episodes = episodes.child(row);
            }
            content = content.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(section_heading(
                        "Episodes",
                        format!("{} seasons", details.seasons.len()),
                    ))
                    .child(season_row)
                    .child(episodes),
            );
        }

        content.child(state_panel(
            "Stream selection and playback are not connected in GPUI yet",
            &format!(
                "{} stream(s) were reported by your add-ons. Metadata, episodes, library and watched actions use the real SENZO core runtime; playback arrives with milestone M10.",
                details.stream_count
            ),
            theme::ACCENT,
        ))
    }

    fn render_placeholder(&self, cx: &mut Context<Self>) -> Div {
        let section = self.section;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                panel().p(px(28.0)).flex().flex_col().gap_3().child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::ACCENT))
                        .child("WINDOWS · GPUI MIGRATION"),
                )
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme::TEXT_PRIMARY))
                        .child(section.label()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme::TEXT_SECONDARY))
                        .child(section.description()),
                ),
            )
            .child(
                panel().p(px(24.0)).flex().flex_col().gap_2().child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::TEXT_PRIMARY))
                        .child("This screen is still on the migration roadmap."),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme::TEXT_SECONDARY))
                        .child(format!(
                            "Planned milestone: {}. The existing Slint client remains the reference until this section is ported; no placeholder data is shown here.",
                            section.milestone()
                        )),
                )
                .child(
                    action_button("placeholder-back-home", "Back to Home", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.section = Section::Home;
                            cx.notify();
                        }),
                    ),
                ),
            )
    }
}
