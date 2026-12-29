//! Home / Board page: hero carousel, streaming-server warning, Continue
//! Watching shelf, and lazily loaded catalog shelves.

use gpui::{
    Animation, AnimationExt, Context, Div, FontWeight, ObjectFit, SharedString, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba,
};
use std::time::Duration;

use crate::{
    app::SenzoApp,
    backend::{STREAMING_SERVER_DOWNLOAD_URL, ServiceCommand},
    components::{
        badge, ghost_button, panel, pill_button, poster_card, section_heading, skeleton_row,
        state_panel,
    },
    services::snapshot::{CatalogSnapshot, CatalogState, MediaCard},
    theme,
};

impl SenzoApp {
    pub(super) fn render_board(&mut self, cx: &mut Context<Self>) -> Div {
        let mut content = div().w_full().flex().flex_col().gap(px(26.0));

        if self.snapshot.show_server_warning {
            content = content.child(self.render_server_warning(cx));
        }

        let slides = self.snapshot.hero_slides.clone();
        if !slides.is_empty() {
            let index = self.hero_index.min(slides.len() - 1);
            content = content.child(self.render_hero(&slides, index, cx));
        }

        let continue_watching = self.snapshot.continue_watching.clone();
        if !continue_watching.is_empty() {
            content = content.child(self.render_continue_watching(&continue_watching, cx));
        }

        let catalogs: Vec<CatalogSnapshot> = self.snapshot.catalogs.clone();
        if catalogs.is_empty() {
            if self.snapshot.board_loading {
                content = content.child(skeleton_row(
                    "board-loading",
                    6,
                    theme::POSTER_WIDTH,
                    theme::POSTER_HEIGHT,
                ));
            } else {
                content = content.child(state_panel(
                    "No catalogs are available yet",
                    "Install or enable an add-on with catalogs, then refresh. Your local database was opened successfully.",
                    theme::accent(),
                ));
            }
        } else {
            let mut refresh_row = div().w_full().flex().items_center().justify_between();
            refresh_row = refresh_row.child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::text_muted()))
                    .child(format!(
                        "{} catalog shelves Ã‚Â· {} add-ons connected",
                        catalogs.len(),
                        self.snapshot.addon_count
                    )),
            );
            refresh_row =
                refresh_row.child(ghost_button("board-refresh", "Refresh catalogs").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.send(ServiceCommand::ReloadBoard);
                        cx.notify();
                    }),
                ));
            content = content.child(refresh_row);

            for catalog in &catalogs {
                if catalog.is_unloaded {
                    let index = catalog.index;
                    if self.board_range_inflight != Some(index) {
                        self.board_range_inflight = Some(index);
                        self.send(ServiceCommand::LoadBoardRange {
                            start: index,
                            end: index + 3,
                        });
                    }
                }
                content = content.child(self.render_catalog_shelf(catalog, cx));
            }
        }
        content
    }

    fn render_server_warning(&self, cx: &mut Context<Self>) -> Div {
        let message = self
            .snapshot
            .streaming_server_error
            .clone()
            .unwrap_or_else(|| {
                "SENZO could not reach a streaming server for torrent playback.".to_owned()
            });
        panel()
            .p(px(16.0))
            .border_color(rgb(theme::warning()))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::warning()))
                            .child("Streaming server unavailable"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::text_secondary()))
                            .child(message),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_none()
                    .child(
                        ghost_button("server-warning-reload", "Retry").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.send(ServiceCommand::ReloadStreamingServer);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        ghost_button("server-warning-postpone", "Remind me later").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.send(ServiceCommand::PostponeServerWarning);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        ghost_button("server-warning-never", "Don't show again").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.send(ServiceCommand::NeverShowServerWarning);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        ghost_button("server-warning-download", "Download server").on_click(
                            cx.listener(|_this, _, _, cx| {
                                cx.open_url(STREAMING_SERVER_DOWNLOAD_URL);
                            }),
                        ),
                    ),
            )
    }

    fn render_hero(
        &self,
        slides: &[MediaCard],
        index: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let item = &slides[index];
        let art = item.background.clone().or_else(|| item.poster.clone());
        let mut layer = div().absolute().top(px(0.0)).left(px(0.0)).size_full();
        if let Some(url) = art {
            layer = layer.child(img(url).size_full().object_fit(ObjectFit::Cover));
        }
        let shade_horizontal =
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(rgba(0x05070BF7), 0.0),
                    linear_color_stop(rgba(0x05070B00), 0.72),
                ));
        let shade_vertical =
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .bg(linear_gradient(
                    0.0,
                    linear_color_stop(rgba(0x05070BE6), 0.0),
                    linear_color_stop(rgba(0x05070B00), 0.45),
                ));

        let mut info = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .max_w(px(580.0))
            .min_w(px(0.0));
        if let Some(logo) = &item.logo {
            info = info.child(
                img(logo.clone())
                    .h(px(56.0))
                    .max_w(px(280.0))
                    .object_fit(ObjectFit::Contain),
            );
        }
        info = info.child(
            div()
                .text_size(px(34.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::text_primary()))
                .truncate()
                .child(item.name.clone()),
        );
        let mut meta = div().flex().items_center().gap(px(10.0));
        if let Some(release) = &item.release_info {
            meta = meta.child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(theme::text_secondary()))
                    .child(release.clone()),
            );
        }
        if let Some(rating) = &item.imdb_rating {
            meta = meta.child(
                div()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .bg(rgba(theme::overlay()))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::warning()))
                    .child(format!("IMDb {rating}")),
            );
        }
        meta = meta.child(badge(
            item.media_type.to_uppercase(),
            theme::text_secondary(),
        ));
        info = info.child(meta);
        if let Some(description) = &item.description {
            info = info.child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(theme::text_secondary()))
                    .line_clamp(3)
                    .child(description.clone()),
            );
        }
        let to_open = item.clone();
        let to_play = item.clone();
        info =
            info.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .mt(px(4.0))
                    .child(pill_button("hero-open-streams", "â–¶ Play", true).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.open_details(
                                to_play.id.clone(),
                                to_play.media_type.clone(),
                                to_play.video_id.clone(),
                                cx,
                            );
                        }),
                    ))
                    .child(
                        pill_button("hero-open-details", "More info", false).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.open_details(
                                    to_open.id.clone(),
                                    to_open.media_type.clone(),
                                    to_open.video_id.clone(),
                                    cx,
                                );
                            },
                        )),
                    ),
            );

        let mut dots = div().flex().items_center().gap(px(6.0));
        for slide_index in 0..slides.len() {
            let selected = slide_index == index;
            dots = dots.child(
                div()
                    .id(SharedString::from(format!("hero-dot-{slide_index}")))
                    .tab_index(0)
                    .aria_label(format!("Show featured title {}", slide_index + 1))
                    .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
                    .w(px(22.0))
                    .h(px(4.0))
                    .rounded_full()
                    .bg(rgb(if selected {
                        theme::accent()
                    } else {
                        theme::text_muted()
                    }))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.hero_index = slide_index;
                        cx.notify();
                    })),
            );
        }
        let last = slides.len() - 1;
        let prev_index = if index == 0 { last } else { index - 1 };
        let next_index = if index == last { 0 } else { index + 1 };
        let arrows = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                ghost_button("hero-prev", "<").on_click(cx.listener(move |this, _, _, cx| {
                    this.hero_index = prev_index;
                    cx.notify();
                })),
            )
            .child(
                ghost_button("hero-next", ">").on_click(cx.listener(move |this, _, _, cx| {
                    this.hero_index = next_index;
                    cx.notify();
                })),
            );

        div()
            .id("hero-panel")
            .relative()
            .w_full()
            .h(px(380.0))
            .flex_none()
            .rounded(px(16.0))
            .overflow_hidden()
            .border_1()
            .border_color(rgb(theme::card_border()))
            .bg(rgb(theme::card_background()))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.hero_hovered != *hovered {
                    this.hero_hovered = *hovered;
                    cx.notify();
                }
            }))
            .child(layer)
            .child(shade_horizontal)
            .child(shade_vertical)
            .child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .p(px(32.0))
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(20.0))
                    .child(
                        div().child(info).with_animation(
                            SharedString::from(format!("hero-slide-{index}")),
                            Animation::new(Duration::from_millis(theme::MOTION_FADE_IN_MS))
                                .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                            |el, delta| el.opacity(delta),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(10.0))
                            .flex_none()
                            .child(dots)
                            .child(arrows),
                    ),
            )
    }

    fn render_continue_watching(&self, items: &[MediaCard], cx: &mut Context<Self>) -> Div {
        let mut row = div()
            .id("continue-watching-row")
            .w_full()
            .flex()
            .gap(px(14.0))
            .overflow_x_scroll()
            .pb(px(6.0));
        for (index, item) in items.iter().enumerate() {
            let to_open = item.clone();
            let card = poster_card(
                format!("cw-card-{index}"),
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
            let remove_id = item.id.clone();
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .flex_none()
                    .child(card)
                    .child(
                        ghost_button(format!("cw-remove-{index}"), "Remove").on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.send(ServiceCommand::RemoveContinueWatching {
                                    id: remove_id.clone(),
                                });
                                cx.notify();
                            },
                        )),
                    ),
            );
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_heading("Continue watching", ""))
                    .child(ghost_button("cw-see-all", "See all").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.select_tab(crate::Tab::Library, cx);
                        },
                    ))),
            )
            .child(row)
    }

    fn render_catalog_shelf(&self, catalog: &CatalogSnapshot, cx: &mut Context<Self>) -> Div {
        let status = match &catalog.state {
            CatalogState::Loading => "LoadingÃ¢â‚¬Â¦".to_owned(),
            CatalogState::Ready(items) => format!("{} titles", items.len()),
            CatalogState::Empty => "Empty".to_owned(),
            CatalogState::Failed(_) => "Unavailable".to_owned(),
        };
        let mut section = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(section_heading(catalog.title.clone(), status));

        match &catalog.state {
            CatalogState::Loading => {
                section = section.child(skeleton_row(
                    &format!("shelf-{}", catalog.index),
                    6,
                    theme::POSTER_WIDTH,
                    theme::POSTER_HEIGHT,
                ));
            }
            CatalogState::Failed(error) => {
                section = section.child(state_panel(
                    "Catalog failed to load",
                    &format!("{error}. Check your connection or add-on, then refresh catalogs."),
                    theme::danger(),
                ));
            }
            CatalogState::Empty => {
                section = section.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(theme::text_muted()))
                        .child("No titles in this catalog."),
                );
            }
            CatalogState::Ready(items) => {
                let (width, height) = match catalog.poster_shape {
                    crate::services::snapshot::PosterShapeView::Landscape => {
                        (theme::LANDSCAPE_WIDTH, theme::LANDSCAPE_HEIGHT)
                    }
                    _ => (theme::POSTER_WIDTH, theme::POSTER_HEIGHT),
                };
                let mut row = div()
                    .id(SharedString::from(format!("catalog-row-{}", catalog.index)))
                    .w_full()
                    .flex()
                    .gap(px(14.0))
                    .overflow_x_scroll()
                    .pb(px(6.0));
                for (item_index, item) in items.iter().enumerate() {
                    let to_open = item.clone();
                    let card = poster_card(
                        format!("catalog-{}-card-{item_index}", catalog.index),
                        item,
                        width,
                        height,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_details(to_open.id.clone(), to_open.media_type.clone(), None, cx);
                    }));
                    row = row.child(card);
                }
                section = section.child(row);
            }
        }
        section
    }
}
