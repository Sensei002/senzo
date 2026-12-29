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

impl SenzoApp {
    pub(super) fn render_details(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(details) = self.snapshot.details.clone() else {
            return state_panel(
                "Loading details",
                "Waiting for metadata from your connected add-onsâ€¦",
                theme::accent(),
            );
        };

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

        content = content.child(self.render_streams(&details, cx));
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
                    .child(details.genres.join(" Â· ")),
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
        let library = details.clone();
        actions = actions.child(
            pill_button(
                "details-library",
                if details.is_in_library {
                    "Remove from Library"
                } else {
                    "Add to Library"
                },
                true,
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
            "Search episodesâ€¦",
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
                            "{} season(s) Â· {} episode(s)",
                            details.seasons.len(),
                            season_count
                        ),
                    ))
                    .child(search_field),
            )
            .child(season_row)
            .child(episodes)
    }

    fn render_streams(&self, details: &DetailsSnapshot, cx: &mut Context<Self>) -> Div {
        let mut section = div().w_full().flex().flex_col().gap(px(12.0));
        let stream_count =
            details.streams.len() + details.plugin_streams.len() + details.direct_streams.len();
        let status = if details.streams_loading || details.external_sources_loading {
            format!("Searching Â· {stream_count} found")
        } else {
            format!("{stream_count} stream(s)")
        };
        section = section.child(crate::components::section_heading("Streams", status));

        if details.streams.is_empty()
            && details.plugin_streams.is_empty()
            && details.direct_streams.is_empty()
        {
            if details.streams_loading || details.external_sources_loading {
                return section.child(state_panel(
                    "Looking for streams",
                    "Searching connected Stremio add-ons, enabled plugin providers, and your Direct Sourcesâ€¦",
                    theme::accent(),
                ));
            }
            return section.child(state_panel(
                "No streams available",
                "No connected add-on or enabled external provider returned a stream for this selection. Check Plugins and Direct Sources in Settings.",
                theme::text_muted(),
            ));
        }

        // Provider filter chips.
        let mut addons: Vec<String> = Vec::new();
        for stream in &details.streams {
            if !addons.contains(&stream.addon) {
                addons.push(stream.addon.clone());
            }
        }
        if addons.len() > 1 {
            let mut chips = div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0));
            chips = chips.child(
                chip(
                    "stream-filter-all",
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
                chips = chips.child(
                    chip(format!("stream-filter-{index}"), addon.clone(), selected).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.stream_filter = Some(value.clone());
                            cx.notify();
                        }),
                    ),
                );
            }
            section = section.child(chips);
        }

        let mut list = div().w_full().flex().flex_col().gap(px(8.0));
        for (index, stream) in details.streams.iter().enumerate() {
            if let Some(filter) = &self.stream_filter
                && &stream.addon != filter
            {
                continue;
            }
            list = list.child(self.render_stream_row(index, stream, cx));
        }
        section = section.child(list);
        if details.external_sources_loading {
            section = section.child(state_panel(
                "Searching external providers",
                "Plugin scripts and Direct Sources are being queried in the background.",
                theme::accent(),
            ));
        }
        if let Some(error) = details.external_sources_error.as_deref() {
            section = section.child(state_panel(
                "Plugin lookup warning",
                error,
                theme::warning(),
            ));
        }
        if !details.plugin_streams.is_empty() {
            section = section.child(crate::components::section_heading(
                "Plugin providers",
                format!("{} result(s)", details.plugin_streams.len()),
            ));
            for (index, stream) in details.plugin_streams.iter().enumerate() {
                section =
                    section.child(self.render_plugin_stream_row(index, stream, &details.name, cx));
            }
        }
        if !details.direct_streams.is_empty() {
            section = section.child(crate::components::section_heading(
                "Direct Sources",
                format!("{} result(s)", details.direct_streams.len()),
            ));
            for (index, stream) in details.direct_streams.iter().enumerate() {
                section =
                    section.child(self.render_direct_stream_row(index, stream, &details.name, cx));
            }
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
            actions = actions.child(badge("Torrent Â· needs streaming server", theme::warning()));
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
        let label = if stream.is_torrent {
            "Play (torrent)"
        } else {
            "Play"
        };
        let direct = stream.url.is_some() && !stream.is_torrent;
        actions = actions.child(
            primary_button(format!("stream-play-{index}"), label).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.send(ServiceCommand::PlayStream {
                        stream_index: index,
                    });
                    if direct {
                        this.navigate(crate::app::Route::Player, cx);
                    }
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
