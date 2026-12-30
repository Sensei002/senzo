//! Metadata details page: artwork, actions, seasons/episodes, and the real
//! stream list reported by connected add-ons.

use gpui::{
    ClipboardItem, Context, Div, FontWeight, KeyDownEvent, ObjectFit, div, img, linear_color_stop,
    linear_gradient, prelude::*, px, rgb, rgba,
};

use crate::{
    app::SenzoApp,
    backend::ServiceCommand,
    components::{
        badge, chip, ghost_button, panel, pill_button, primary_button, secondary_button,
        skeleton_row, state_panel, text_input_shell,
    },
    services::snapshot::{DetailsSnapshot, DirectStreamView, PluginStreamView, StreamView},
    theme,
};

fn supports_direct_download(url: &str, format: Option<&str>) -> bool {
    let normalized_format = format.unwrap_or_default().trim().to_ascii_lowercase();
    if matches!(
        normalized_format.as_str(),
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" | "ts" | "flv" | "wmv"
    ) {
        return true;
    }
    let path = url::Url::parse(url)
        .ok()
        .map(|url| url.path().to_ascii_lowercase())
        .unwrap_or_default();
    [
        ".mp4", ".mkv", ".webm", ".avi", ".mov", ".m4v", ".ts", ".flv", ".wmv",
    ]
    .iter()
    .any(|extension| path.ends_with(*extension))
}

fn infer_quality_label(name: &str, description: &str) -> Option<&'static str> {
    let hay = format!(
        "{} {}",
        name.to_ascii_lowercase(),
        description.to_ascii_lowercase()
    );
    if hay.contains("2160") || hay.contains("4k") || hay.contains("uhd") {
        Some("4K")
    } else if hay.contains("1080") {
        Some("1080p")
    } else if hay.contains("720") {
        Some("720p")
    } else if hay.contains("480")
        || hay.contains("576")
        || hay.contains("cam")
        || hay.contains("telesync")
    {
        Some("SD")
    } else {
        None
    }
}

fn quality_rank(name: &str, description: &str) -> i32 {
    match infer_quality_label(name, description) {
        Some("4K") => 0,
        Some("1080p") => 1,
        Some("720p") => 2,
        Some("SD") => 4,
        _ => 3,
    }
}

impl SenzoApp {
    pub(super) fn render_details(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(details) = self.snapshot.details.clone() else {
            return state_panel(
                "Loading details",
                "Waiting for metadata from your connected add-ons...",
                theme::accent(),
            );
        };

        if self.details_sources_open {
            let mut content = div().w_full().flex().flex_col().gap(px(18.0));
            content = content.child(self.render_sources_page(&details, cx));
            return content;
        }

        let mut content = div().w_full().flex().flex_col().gap(px(22.0));
        content = content.child(self.render_details_hero(&details, cx));

        if details.loading && details.name == details.id {
            content = content.child(skeleton_row(
                "details-loading",
                5,
                theme::POSTER_WIDTH,
                theme::POSTER_HEIGHT,
            ));
            return content;
        }
        if let Some(error) = &details.error {
            content = content.child(state_panel(
                "Metadata unavailable",
                &format!(
                    "{error}. Check the add-on that provides this title or try another title."
                ),
                theme::danger(),
            ));
        }

        if !details.seasons.is_empty() {
            content = content.child(self.render_episodes(&details, cx));
        }

        content = content.child(self.render_sources_entry(&details, cx));
        content
    }

    fn render_details_hero(&self, details: &DetailsSnapshot, cx: &mut Context<Self>) -> Div {
        let backdrop_url = details
            .background
            .clone()
            .or_else(|| details.poster.clone());
        let mut hero = div()
            .relative()
            .w_full()
            .min_h(px(320.0))
            .rounded(px(16.0))
            .overflow_hidden()
            .bg(rgb(theme::card_background()))
            .border_1()
            .border_color(rgb(theme::card_border()));
        if let Some(url) = backdrop_url {
            hero = hero.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .child(img(url).size_full().object_fit(ObjectFit::Cover)),
            );
            hero = hero.child(div().absolute().top(px(0.0)).left(px(0.0)).size_full().bg(
                linear_gradient(
                    90.0,
                    linear_color_stop(rgba(0x05070BFA), 0.0),
                    linear_color_stop(rgba(0x05070BB0), 0.65),
                ),
            ));
            hero = hero.child(div().absolute().top(px(0.0)).left(px(0.0)).size_full().bg(
                linear_gradient(
                    0.0,
                    linear_color_stop(rgba(0x05070BFA), 0.0),
                    linear_color_stop(rgba(0x05070B00), 1.0),
                ),
            ));
        }

        let poster = if let Some(url) = &details.poster {
            div()
                .w(px(170.0))
                .h(px(250.0))
                .flex_none()
                .rounded(px(theme::RADIUS_CARD))
                .overflow_hidden()
                .bg(rgb(theme::surface_raised()))
                .border_1()
                .border_color(rgb(theme::card_border()))
                .child(img(url.clone()).size_full().object_fit(ObjectFit::Cover))
        } else {
            div()
                .w(px(170.0))
                .h(px(250.0))
                .flex_none()
                .rounded(px(theme::RADIUS_CARD))
                .bg(rgb(theme::surface_raised()))
                .border_1()
                .border_color(rgb(theme::card_border()))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .text_color(rgb(theme::text_muted()))
                .child("No artwork")
        };

        let mut meta = div().flex().items_center().gap(px(8.0)).flex_wrap();
        meta = meta.child(badge(details.media_type.to_uppercase(), theme::accent()));
        if let Some(release) = &details.release_info {
            meta = meta.child(badge(release.clone(), theme::text_secondary()));
        }
        if let Some(runtime) = &details.runtime {
            meta = meta.child(badge(runtime.clone(), theme::text_secondary()));
        }
        if let Some(rating) = &details.imdb_rating {
            meta = meta.child(badge(format!("IMDb {rating}"), theme::warning()));
        }

        let mut info = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(meta);
        if let Some(logo) = &details.logo {
            info = info.child(
                img(logo.clone())
                    .h(px(54.0))
                    .max_w(px(260.0))
                    .object_fit(ObjectFit::Contain),
            );
        }
        info = info.child(
            div()
                .text_size(px(32.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::text_primary()))
                .child(details.name.clone()),
        );
        if !details.genres.is_empty() {
            info = info.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::violet()))
                    .child(details.genres.join(" Ã‚Â· ")),
            );
        }
        if !self.snapshot.settings.core.hide_spoilers || details.is_watched || details.is_in_library
        {
            if let Some(description) = &details.description {
                info = info.child(
                    div()
                        .text_size(px(13.0))
                        .text_color(rgb(theme::text_secondary()))
                        .line_clamp(4)
                        .child(description.clone()),
                );
            }
        } else {
            info = info.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_muted()))
                    .child("Spoilers are hidden. Add this title to your library or mark it watched to reveal the description."),
            );
        }
        if !details.cast.is_empty() {
            info = info.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_secondary()))
                    .line_clamp(2)
                    .child(format!("Cast: {}", details.cast.join(", "))),
            );
        }
        if !details.directors.is_empty() {
            info = info.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_secondary()))
                    .child(format!("Directed by {}", details.directors.join(", "))),
            );
        }

        let mut actions = div().flex().items_center().gap(px(8.0)).flex_wrap();
        let total_sources =
            details.streams.len() + details.plugin_streams.len() + details.direct_streams.len();
        let play_label = if total_sources > 0 {
            format!("Play ({total_sources})")
        } else if details.streams_loading || details.external_sources_loading {
            "Play (loading...)".to_owned()
        } else {
            "Play".to_owned()
        };
        actions = actions.child(
            pill_button("details-open-sources", &play_label, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.details_sources_open = true;
                    cx.notify();
                },
            )),
        );
        actions = actions.child(
            secondary_button("details-open-sources-secondary", "Sources").on_click(cx.listener(
                |this, _, _, cx| {
                    this.details_sources_open = true;
                    cx.notify();
                },
            )),
        );
        let library = details.clone();
        actions = actions.child(
            secondary_button(
                "details-library",
                if details.is_in_library {
                    "Remove from Library"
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
        if details.is_in_library {
            let watched = details.clone();
            actions = actions.child(
                secondary_button(
                    "details-watched",
                    if details.is_watched {
                        "Mark unwatched"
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
        }
        if let Some(trailer) = details.trailer_url.clone() {
            actions = actions.child(
                secondary_button("details-trailer", "Watch trailer").on_click(cx.listener(
                    move |_this, _, _, cx| {
                        cx.open_url(&trailer);
                    },
                )),
            );
        }
        info = info.child(actions);

        hero.child(
            div()
                .relative()
                .p(px(24.0))
                .flex()
                .flex_wrap()
                .items_end()
                .gap(px(24.0))
                .child(poster)
                .child(info),
        )
    }

    fn render_episodes(&self, details: &DetailsSnapshot, cx: &mut Context<Self>) -> Div {
        let active_season = if details.seasons.contains(&self.active_season) {
            self.active_season
        } else {
            details.seasons[0]
        };

        let mut season_row = div().w_full().flex().flex_wrap().gap(px(6.0));
        for season in &details.seasons {
            let value = *season;
            season_row = season_row.child(
                chip(
                    format!("details-season-{value}"),
                    format!("Season {value}"),
                    active_season == value,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_season = value;
                    cx.notify();
                })),
            );
        }

        let search_field = text_input_shell(
            "episode-search",
            &self.episode_query,
            "Search episodesÃ¢â‚¬Â¦",
            self.episode_query_focused,
            &self.episode_focus,
        )
        .w(px(280.0))
        .on_click(cx.listener(|this, _, window, cx| {
            this.episode_query_focused = true;
            window.focus(&this.episode_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            let key = event.keystroke.key.as_str();
            match key {
                "backspace" => {
                    cx.stop_propagation();
                    this.episode_query.pop();
                    cx.notify();
                }
                "escape" => {
                    cx.stop_propagation();
                    this.episode_query.clear();
                    this.episode_query_focused = false;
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
                        this.episode_query.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }));

        let query = self.episode_query.trim().to_lowercase();
        let season_count = details
            .episodes
            .iter()
            .filter(|episode| episode.season == active_season)
            .count();

        let mut episodes = div().w_full().flex().flex_col().gap(px(6.0));
        let mut shown = 0usize;
        for (index, episode) in details
            .episodes
            .iter()
            .filter(|episode| episode.season == active_season)
            .enumerate()
        {
            if !query.is_empty() {
                let haystack = format!(
                    "{} {} {}",
                    episode.episode,
                    episode.title,
                    episode.overview.as_deref().unwrap_or_default()
                )
                .to_lowercase();
                if !haystack.contains(&query) {
                    continue;
                }
            }
            shown += 1;
            let selected = details.selected_video_id.as_deref() == Some(episode.id.as_str());
            let mut row = div()
                .id(gpui::SharedString::from(format!("episode-row-{index}")))
                .tab_index(0)
                .aria_label(format!("Play episode {}", episode.episode))
                .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
                .active(|style| style.bg(rgb(theme::surface_raised())))
                .w_full()
                .p(px(10.0))
                .rounded(px(theme::RADIUS_CONTROL))
                .bg(rgb(if selected {
                    theme::surface_raised()
                } else {
                    theme::card_background()
                }))
                .border_1()
                .border_color(rgb(if selected {
                    theme::accent()
                } else {
                    theme::card_border()
                }))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme::surface_raised())))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(34.0))
                        .flex_none()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme::accent()))
                        .child(format!("{:02}", episode.episode)),
                )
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
                                .text_color(rgb(theme::text_primary()))
                                .truncate()
                                .child(if episode.title.is_empty() {
                                    format!("Episode {}", episode.episode)
                                } else {
                                    episode.title.clone()
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(theme::text_muted()))
                                .line_clamp(2)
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
                        .w(px(112.0))
                        .h(px(63.0))
                        .flex_none()
                        .rounded(px(6.0))
                        .overflow_hidden()
                        .bg(rgb(theme::surface_raised()))
                        .child(
                            img(thumbnail.clone())
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        ),
                );
            }
            let id = details.id.clone();
            let media_type = details.media_type.clone();
            let video_id = episode.id.clone();
            episodes = episodes.child(row.on_click(cx.listener(move |this, _, _, cx| {
                this.send(ServiceCommand::OpenDetails {
                    id: id.clone(),
                    media_type: media_type.clone(),
                    video_id: Some(video_id.clone()),
                });
                cx.notify();
            })));
        }

        if shown == 0 {
            episodes = episodes.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_muted()))
                    .child("No episodes match this search."),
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
                    .gap(px(12.0))
                    .child(crate::components::section_heading(
                        "Episodes",
                        format!(
                            "{} season(s) Ã‚Â· {} episode(s)",
                            details.seasons.len(),
                            season_count
                        ),
                    ))
                    .child(search_field),
            )
            .child(season_row)
            .child(episodes)
    }

    fn render_sources_entry(&self, details: &DetailsSnapshot, cx: &mut Context<Self>) -> Div {
        let total =
            details.streams.len() + details.plugin_streams.len() + details.direct_streams.len();
        let loading = details.streams_loading || details.external_sources_loading;
        let status = if loading {
            format!("Loading sources... {total} found so far")
        } else {
            format!("{total} source(s) available")
        };
        let mut body = div().w_full().flex().flex_col().gap(px(10.0));
        body = body.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(crate::components::section_heading("Sources", status))
                .child(
                    primary_button("details-sources-open", "Open sources").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.details_sources_open = true;
                            cx.notify();
                        },
                    )),
                ),
        );
        if loading {
            body = body.child(state_panel(
                "Searching sources",
                "Checking connected add-ons, enabled plugins, and Direct Sources for this title.",
                theme::accent(),
            ));
        } else if total == 0 {
            if let Some(error) = details.external_sources_error.as_deref() {
                body = body.child(state_panel(
                    "No sources yet",
                    &format!("Plugin/direct lookup failed: {error}"),
                    theme::warning(),
                ));
            } else {
                body = body.child(state_panel(
                    "No sources yet",
                    "Open Sources to reload, or check Add-ons, Plugins, and Direct Sources in Settings.",
                    theme::text_muted(),
                ));
            }
        }
        body
    }

    fn render_sources_page(&self, details: &DetailsSnapshot, cx: &mut Context<Self>) -> Div {
        let total =
            details.streams.len() + details.plugin_streams.len() + details.direct_streams.len();
        let loading = details.streams_loading || details.external_sources_loading;
        let status = if loading {
            let mut parts = Vec::new();
            if details.streams_loading {
                parts.push("add-ons still answering".to_owned());
            }
            if details.external_sources_loading {
                parts.push("plugins/direct sources searching".to_owned());
            }
            if parts.is_empty() {
                format!("Loading sources... {total} found")
            } else {
                format!("Loading sources... {} ({total} found)", parts.join(" + "))
            }
        } else if total == 0 {
            "No sources found for this title.".to_owned()
        } else {
            format!("{total} source(s) ready")
        };

        let mut header = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(ghost_button("sources-back", "< Back").on_click(cx.listener(
                |this, _, _, cx| {
                    this.details_sources_open = false;
                    cx.notify();
                },
            )))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(theme::text_primary()))
                                    .child("SENZO SOURCES"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::text_muted()))
                                    .child(format!("{total} FILES")),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(28.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::text_primary()))
                            .child(details.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::text_secondary()))
                            .child(if loading {
                                status.clone()
                            } else {
                                "Every source for this title, ranked and ready to play.".to_owned()
                            }),
                    ),
            );

        let mut header_actions = div().flex().items_center().gap(px(8.0)).flex_none();
        // Play Best: first visible source (respect filter/ranking/not-web-ready toggle).
        let filter = self.stream_filter.clone();
        let smart = self.sources_ranking_mode != "Original";
        let show_filtered = self.sources_show_filtered;
        let mut addon_rows: Vec<(usize, &crate::services::snapshot::StreamView)> = details
            .streams
            .iter()
            .enumerate()
            .filter(|(_, stream)| {
                if let Some(filter) = &filter {
                    if &stream.addon != filter {
                        return false;
                    }
                }
                if !show_filtered && stream.not_web_ready {
                    return false;
                }
                true
            })
            .collect();
        if smart {
            addon_rows.sort_by_key(|(_, s)| quality_rank(&s.name, &s.description));
        }
        let mut plugin_rows: Vec<(usize, &crate::services::snapshot::PluginStreamView)> = details
            .plugin_streams
            .iter()
            .enumerate()
            .filter(|(_, stream)| {
                if let Some(filter) = &filter {
                    let provider_label = format!("Plugin: {}", stream.provider_name);
                    if filter != &provider_label && filter != &stream.provider_name {
                        return false;
                    }
                }
                true
            })
            .collect();
        if smart {
            plugin_rows.sort_by_key(|(_, s)| {
                (
                    quality_rank(&s.name, &s.description),
                    std::cmp::Reverse(s.seeders.unwrap_or(0)),
                )
            });
        }
        let mut direct_rows: Vec<(usize, &crate::services::snapshot::DirectStreamView)> = details
            .direct_streams
            .iter()
            .enumerate()
            .filter(|(_, stream)| {
                if let Some(filter) = &filter {
                    let provider_label = format!("Direct: {}", stream.provider_name);
                    if filter != &provider_label && filter != &stream.provider_name {
                        return false;
                    }
                }
                true
            })
            .collect();
        if smart {
            direct_rows.sort_by_key(|(_, s)| quality_rank(&s.name, &s.url));
        }

        if let Some((index, s)) = addon_rows.first().copied() {
            let quality = infer_quality_label(&s.name, &s.description);
            let label = quality
                .map(|q| format!("Play best · {q}"))
                .unwrap_or_else(|| "Play best".to_owned());
            header_actions =
                header_actions.child(primary_button("sources-play-best", &label).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::PlayStream {
                            stream_index: index,
                        });
                        this.navigate(crate::app::Route::Player, cx);
                        cx.notify();
                    }),
                ));
        } else if let Some((_, stream)) = plugin_rows.first().copied() {
            let quality = infer_quality_label(&stream.name, &stream.description);
            let label = quality
                .map(|q| format!("Play best · {q}"))
                .unwrap_or_else(|| "Play best".to_owned());
            if let Some(url) = stream.url.clone() {
                let headers = stream.headers.clone();
                let play_title = if stream.name.is_empty() {
                    details.name.clone()
                } else {
                    stream.name.clone()
                };
                let label = label.clone();
                header_actions = header_actions.child(
                    primary_button("sources-play-best-plugin", &label).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.send(ServiceCommand::PlayExternalStream {
                                url: url.clone(),
                                headers: headers.clone(),
                                title: play_title.clone(),
                                subtitle: String::new(),
                            });
                            this.navigate(crate::app::Route::Player, cx);
                            cx.notify();
                        },
                    )),
                );
            } else if let Some(info_hash) = stream.info_hash.clone() {
                let play_title = if stream.name.is_empty() {
                    details.name.clone()
                } else {
                    stream.name.clone()
                };
                let subtitle = stream.description.clone();
                let label = label.clone();
                header_actions = header_actions.child(
                    primary_button("sources-play-best-plugin-torrent", &label).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::PlayTorrentStream {
                                info_hash: info_hash.clone(),
                                file_idx: None,
                                title: play_title.clone(),
                                subtitle: subtitle.clone(),
                            });
                            this.navigate(crate::app::Route::Player, cx);
                            cx.notify();
                        }),
                    ),
                );
            }
        } else if let Some((_, stream)) = direct_rows.first().copied() {
            let url = stream.url.clone();
            let headers = stream.headers.clone();
            let title = if stream.name.is_empty() {
                details.name.clone()
            } else {
                stream.name.clone()
            };
            let quality = infer_quality_label(&stream.name, &stream.url);
            let label = quality
                .map(|q| format!("Play best · {q}"))
                .unwrap_or_else(|| "Play best".to_owned());
            header_actions =
                header_actions.child(primary_button("sources-play-best-direct", &label).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::PlayExternalStream {
                            url: url.clone(),
                            headers: headers.clone(),
                            title: title.clone(),
                            subtitle: String::new(),
                        });
                        this.navigate(crate::app::Route::Player, cx);
                        cx.notify();
                    }),
                ));
        }
        let reload_id = details.id.clone();
        let reload_type = details.media_type.clone();
        let reload_video = details.selected_video_id.clone();
        header_actions =
            header_actions.child(secondary_button("sources-reload", "Reload").on_click(
                cx.listener(move |this, _, _, cx| {
                    this.send(ServiceCommand::OpenDetails {
                        id: reload_id.clone(),
                        media_type: reload_type.clone(),
                        video_id: reload_video.clone(),
                    });
                    cx.notify();
                }),
            ));
        header = header.child(header_actions);

        let mut page = div().w_full().flex().flex_col().gap(px(14.0));
        page = page.child(header);
        page = page.child(self.render_sources_controls(&details, cx));
        page = page.child(self.render_streams(&details, cx));
        page
    }

    fn render_sources_controls(&self, details: &DetailsSnapshot, cx: &mut Context<Self>) -> Div {
        let mut controls = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0));

        // Provider filter chips.
        let mut addons: Vec<String> = Vec::new();
        for stream in &details.streams {
            if !addons.contains(&stream.addon) {
                addons.push(stream.addon.clone());
            }
        }
        for stream in &details.plugin_streams {
            let label = format!("Plugin: {}", stream.provider_name);
            if !addons.contains(&label) {
                addons.push(label);
            }
        }
        for stream in &details.direct_streams {
            let label = format!("Direct: {}", stream.provider_name);
            if !addons.contains(&label) {
                addons.push(label);
            }
        }
        if addons.len() > 1 {
            controls = controls.child(
                chip(
                    "sources-filter-all",
                    "All providers",
                    self.stream_filter.is_none(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stream_filter = None;
                    cx.notify();
                })),
            );
            for (index, addon) in addons.iter().enumerate() {
                let selected = self.stream_filter.as_deref() == Some(addon.as_str());
                let value = addon.clone();
                controls = controls.child(
                    chip(format!("sources-filter-{index}"), addon.clone(), selected).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.stream_filter = Some(value.clone());
                            cx.notify();
                        }),
                    ),
                );
            }
        }

        // Ranking mode toggle (local UX parity control).
        let smart = self.sources_ranking_mode != "Original";
        controls = controls.child(
            chip("sources-ranking-smart", "Smart ranking", smart).on_click(cx.listener(
                |this, _, _, cx| {
                    this.sources_ranking_mode = "Smart".to_owned();
                    cx.notify();
                },
            )),
        );
        controls = controls.child(
            chip("sources-ranking-original", "Original order", !smart).on_click(cx.listener(
                |this, _, _, cx| {
                    this.sources_ranking_mode = "Original".to_owned();
                    cx.notify();
                },
            )),
        );

        controls = controls.child(
            chip(
                "sources-show-filtered",
                "Show suspicious/filtered",
                self.sources_show_filtered,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.sources_show_filtered = !this.sources_show_filtered;
                cx.notify();
            })),
        );

        if details.streams_loading || details.external_sources_loading {
            controls = controls.child(badge("Loading sources...", theme::accent()));
        }
        controls
    }

    fn render_streams(&self, details: &DetailsSnapshot, cx: &mut Context<Self>) -> Div {
        let mut section = div().w_full().flex().flex_col().gap(px(8.0));

        if details.streams.is_empty()
            && details.plugin_streams.is_empty()
            && details.direct_streams.is_empty()
        {
            if details.streams_loading || details.external_sources_loading {
                return section.child(state_panel(
                    "Loading sources...",
                    "Searching connected add-ons, enabled plugin providers, and Direct Sources for this title.",
                    theme::accent(),
                ));
            }
            if let Some(error) = details.external_sources_error.as_deref() {
                return section.child(state_panel(
                    "No sources available",
                    &format!(
                        "Plugin/direct source lookup failed: {error}. Check Plugins, Direct Sources, and network, then reload."
                    ),
                    theme::warning(),
                ));
            }
            return section.child(state_panel(
                "No sources available",
                "No connected add-on or enabled external provider returned a source for this selection. Check Add-ons, Plugins, and Direct Sources in Settings.",
                theme::text_muted(),
            ));
        }

        let filter = self.stream_filter.clone();
        let smart = self.sources_ranking_mode != "Original";
        let show_filtered = self.sources_show_filtered;
        let mut shown = 0usize;
        let mut list = div().w_full().flex().flex_col().gap(px(8.0));

        let mut addon_rows: Vec<(usize, &crate::services::snapshot::StreamView)> = details
            .streams
            .iter()
            .enumerate()
            .filter(|(_, stream)| {
                if let Some(filter) = &filter {
                    if &stream.addon != filter {
                        return false;
                    }
                }
                if !show_filtered && stream.not_web_ready {
                    return false;
                }
                true
            })
            .collect();
        if smart {
            addon_rows.sort_by_key(|(_, s)| quality_rank(&s.name, &s.description));
        }
        for (index, stream) in addon_rows {
            list = list.child(self.render_stream_row(index, stream, cx));
            shown += 1;
        }

        let mut plugin_rows: Vec<(usize, &crate::services::snapshot::PluginStreamView)> = details
            .plugin_streams
            .iter()
            .enumerate()
            .filter(|(_, stream)| {
                if let Some(filter) = &filter {
                    let provider_label = format!("Plugin: {}", stream.provider_name);
                    if filter != &provider_label && filter != &stream.provider_name {
                        return false;
                    }
                }
                true
            })
            .collect();
        if smart {
            plugin_rows.sort_by_key(|(_, s)| {
                (
                    quality_rank(&s.name, &s.description),
                    std::cmp::Reverse(s.seeders.unwrap_or(0)),
                )
            });
        }
        for (index, stream) in plugin_rows {
            list = list.child(self.render_plugin_stream_row(index, stream, &details.name, cx));
            shown += 1;
        }

        let mut direct_rows: Vec<(usize, &crate::services::snapshot::DirectStreamView)> = details
            .direct_streams
            .iter()
            .enumerate()
            .filter(|(_, stream)| {
                if let Some(filter) = &filter {
                    let provider_label = format!("Direct: {}", stream.provider_name);
                    if filter != &provider_label && filter != &stream.provider_name {
                        return false;
                    }
                }
                true
            })
            .collect();
        if smart {
            direct_rows.sort_by_key(|(_, s)| quality_rank(&s.name, &s.url));
        }
        for (index, stream) in direct_rows {
            list = list.child(self.render_direct_stream_row(index, stream, &details.name, cx));
            shown += 1;
        }

        if shown == 0 {
            section = section.child(state_panel(
                "No sources match this filter",
                "Clear the provider filter to see all sources.",
                theme::text_muted(),
            ));
        } else {
            section = section.child(list);
        }

        if details.streams_loading || details.external_sources_loading {
            section = section.child(state_panel(
                "Still searching sources...",
                "Add-ons, plugins, and Direct Sources may still be responding.",
                theme::accent(),
            ));
        }
        if let Some(error) = details.external_sources_error.as_deref() {
            section = section.child(state_panel(
                "Source lookup warning",
                error,
                theme::warning(),
            ));
        }

        section
    }

    fn render_plugin_stream_row(
        &self,
        index: usize,
        stream: &PluginStreamView,
        title: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut info = div().flex().flex_col().gap(px(4.0)).flex_1().min_w(px(0.0));
        info = info.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .flex_wrap()
                .child(badge(stream.provider_name.clone(), theme::violet()))
                .child(badge(
                    stream
                        .format
                        .clone()
                        .unwrap_or_else(|| "PLUGIN".to_owned())
                        .to_uppercase(),
                    theme::success(),
                )),
        );
        info = info.child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::text_primary()))
                .child(if stream.name.is_empty() {
                    "Plugin stream".to_owned()
                } else {
                    stream.name.clone()
                }),
        );
        if !stream.description.is_empty() {
            info = info.child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::text_secondary()))
                    .line_clamp(2)
                    .child(stream.description.clone()),
            );
        }
        if let Some(seeders) = stream.seeders {
            info = info.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(theme::text_muted()))
                    .child(format!("{seeders} seeders")),
            );
        }
        let mut actions = div().flex().items_center().gap(px(6.0)).flex_none();
        let link = stream.url.clone().or_else(|| {
            stream
                .info_hash
                .as_ref()
                .map(|hash| format!("magnet:?xt=urn:btih:{hash}"))
        });
        if let Some(link) = link {
            actions = actions.child(
                ghost_button(format!("plugin-stream-copy-{index}"), "Copy").on_click(cx.listener(
                    move |_this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                    },
                )),
            );
        }
        if let Some(url) = stream.url.clone() {
            let play_url = url.clone();
            let headers = stream.headers.clone();
            let play_title = if stream.name.is_empty() {
                title.to_owned()
            } else {
                stream.name.clone()
            };
            let download_title = play_title.clone();
            actions = actions.child(
                primary_button(format!("plugin-stream-play-{index}"), "Play").on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::PlayExternalStream {
                            url: play_url.clone(),
                            headers: headers.clone(),
                            title: play_title.clone(),
                            subtitle: String::new(),
                        });
                        this.navigate(crate::app::Route::Player, cx);
                        cx.notify();
                    }),
                ),
            );
            if supports_direct_download(&url, stream.format.as_deref()) {
                let download_url = url.clone();
                let download_headers = stream.headers.clone();
                actions = actions.child(
                    secondary_button(format!("plugin-stream-download-{index}"), "Download")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::DownloadEnqueue {
                                url: download_url.clone(),
                                title: download_title.clone(),
                                headers: download_headers.clone(),
                            });
                            this.navigate(crate::app::Route::Tab(crate::app::Tab::Downloads), cx);
                            cx.notify();
                        })),
                );
            }
        } else if let Some(info_hash) = stream.info_hash.clone() {
            let play_title = if stream.name.is_empty() {
                title.to_owned()
            } else {
                stream.name.clone()
            };
            let subtitle = if stream.description.is_empty() {
                String::new()
            } else {
                stream.description.clone()
            };
            actions = actions.child(
                primary_button(format!("plugin-stream-play-torrent-{index}"), "Play").on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::PlayTorrentStream {
                            info_hash: info_hash.clone(),
                            file_idx: None,
                            title: play_title.clone(),
                            subtitle: subtitle.clone(),
                        });
                        this.navigate(crate::app::Route::Player, cx);
                        cx.notify();
                    }),
                ),
            );
            actions = actions.child(badge(
                "Torrent Ã‚Â· needs streaming server",
                theme::warning(),
            ));
        }
        panel()
            .p(px(12.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(info)
            .child(actions)
    }

    fn render_direct_stream_row(
        &self,
        index: usize,
        stream: &DirectStreamView,
        title: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut info = div().flex().flex_col().gap(px(4.0)).flex_1().min_w(px(0.0));
        info = info.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .flex_wrap()
                .child(badge(stream.provider_name.clone(), theme::violet()))
                .child(badge(stream.quality.clone(), theme::success()))
                .child(badge(
                    stream.video_format.clone().to_uppercase(),
                    theme::text_secondary(),
                )),
        );
        info = info.child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::text_primary()))
                .child(if stream.name.is_empty() {
                    title.to_owned()
                } else {
                    stream.name.clone()
                }),
        );
        if !stream.language.is_empty() {
            info = info.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(theme::text_muted()))
                    .child(stream.language.clone()),
            );
        }
        let url = stream.url.clone();
        let headers = stream.headers.clone();
        let play_title = if stream.name.is_empty() {
            title.to_owned()
        } else {
            stream.name.clone()
        };
        let copy_url = url.clone();
        let mut actions = div().flex().items_center().gap(px(6.0)).flex_none().child(
            ghost_button(format!("direct-stream-copy-{index}"), "Copy").on_click(cx.listener(
                move |_this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy_url.clone()));
                },
            )),
        );
        let play_url = url.clone();
        let play_headers = headers.clone();
        let action_title = play_title.clone();
        actions = actions.child(
            primary_button(format!("direct-stream-play-{index}"), "Play").on_click(cx.listener(
                move |this, _, _, cx| {
                    this.send(ServiceCommand::PlayExternalStream {
                        url: play_url.clone(),
                        headers: play_headers.clone(),
                        title: action_title.clone(),
                        subtitle: String::new(),
                    });
                    this.navigate(crate::app::Route::Player, cx);
                    cx.notify();
                },
            )),
        );
        if supports_direct_download(&url, Some(stream.video_format.as_str())) {
            let download_url = url;
            actions = actions.child(
                secondary_button(format!("direct-stream-download-{index}"), "Download").on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::DownloadEnqueue {
                            url: download_url.clone(),
                            title: play_title.clone(),
                            headers: headers.clone(),
                        });
                        this.navigate(crate::app::Route::Tab(crate::app::Tab::Downloads), cx);
                        cx.notify();
                    }),
                ),
            );
        }
        panel()
            .p(px(12.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(info)
            .child(actions)
    }

    fn render_stream_row(&self, index: usize, stream: &StreamView, cx: &mut Context<Self>) -> Div {
        let mut info = div().flex().flex_col().gap(px(4.0)).flex_1().min_w(px(0.0));
        let mut badges = div().flex().items_center().gap(px(6.0)).flex_wrap();
        badges = badges.child(badge(stream.addon.clone(), theme::accent()));
        if stream.is_torrent {
            badges = badges.child(badge("TORRENT", theme::warning()));
        } else {
            badges = badges.child(badge("DIRECT", theme::success()));
        }
        if stream.not_web_ready {
            badges = badges.child(badge("NOT WEB READY", theme::text_muted()));
        }
        info = info.child(badges);
        if !stream.name.is_empty() {
            info = info.child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::text_primary()))
                    .child(stream.name.clone()),
            );
        }
        if !stream.description.is_empty() {
            info = info.child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::text_secondary()))
                    .line_clamp(2)
                    .child(stream.description.clone()),
            );
        }

        let mut actions = div().flex().items_center().gap(px(6.0)).flex_none();
        let link = stream.url.clone().or_else(|| {
            stream
                .info_hash
                .as_ref()
                .map(|hash| format!("magnet:?xt=urn:btih:{hash}"))
        });
        if let Some(link) = link {
            actions = actions.child(
                ghost_button(format!("stream-copy-{index}"), "Copy").on_click(cx.listener(
                    move |_this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                    },
                )),
            );
        }
        let label = "Play";
        let direct = stream.url.is_some() && !stream.is_torrent;
        actions = actions.child(
            primary_button(format!("stream-play-{index}"), label).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.send(ServiceCommand::PlayStream {
                        stream_index: index,
                    });
                    this.navigate(crate::app::Route::Player, cx);
                    cx.notify();
                },
            )),
        );
        if direct && !stream.is_youtube {
            if let Some(download_url) = stream
                .url
                .clone()
                .filter(|url| supports_direct_download(url, None))
            {
                let download_title = if stream.name.is_empty() {
                    "SENZO download".to_owned()
                } else {
                    stream.name.clone()
                };
                actions = actions.child(
                    secondary_button(format!("stream-download-{index}"), "Download").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::DownloadEnqueue {
                                url: download_url.clone(),
                                title: download_title.clone(),
                                headers: Vec::new(),
                            });
                            this.navigate(crate::app::Route::Tab(crate::app::Tab::Downloads), cx);
                            cx.notify();
                        }),
                    ),
                );
            }
        }

        panel()
            .p(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(info)
            .child(actions)
    }
}

#[cfg(test)]
mod external_download_tests {
    use super::supports_direct_download;

    #[test]
    fn direct_downloads_only_accept_known_media_files() {
        assert!(supports_direct_download(
            "https://cdn.example/video.mkv?token=secret",
            None
        ));
        assert!(supports_direct_download(
            "https://cdn.example/media",
            Some("mp4")
        ));
        assert!(!supports_direct_download(
            "https://cdn.example/master.m3u8",
            None
        ));
        assert!(!supports_direct_download(
            "https://www.youtube.com/watch?v=abc",
            None
        ));
    }
}
