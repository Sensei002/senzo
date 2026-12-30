//! Full-window player route. The video itself is rendered by the embedded MPV
//! child HWND docked above this view's controls strip; GPUI draws the title,
//! seek bar, transport controls, track selectors and status feedback.

use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    SharedString, Window, div, img, prelude::*, px, relative, rgb, rgba,
};

use crate::{
    app::SenzoApp,
    backend::ServiceCommand,
    components::{ghost_button, primary_button, secondary_button},
    platform::win32,
    theme,
};

const CONTROLS_HEIGHT: f32 = 140.0;

impl SenzoApp {
    pub(crate) fn render_player(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.ensure_player_controls_task(cx);
        let player = self.snapshot.player.clone();
        let actual_fullscreen = window.is_fullscreen();
        if self.player_fullscreen != actual_fullscreen {
            self.player_fullscreen = actual_fullscreen;
        }
        let viewport = window.viewport_size();
        let viewport_width = viewport.width.to_f64() as f32;
        let viewport_height = viewport.height.to_f64() as f32;
        let scale = window.scale_factor();
        let narrow = viewport_width < 700.0;
        let _compact = viewport_width < 1100.0;
        let panel_open = self.player_panel != crate::app::PlayerPanelTab::None;
        let playing = player.active
            && !player.paused
            && !player.loading
            && !player.buffering
            && !player.ended
            && player.error.is_none();
        if !playing || panel_open {
            self.player_controls_visible = true;
        }
        let controls_visible = self.player_controls_visible || !playing || panel_open;
        let deck_height: f32 = 196.0;
        let controls_height = if !controls_visible {
            0.0
        } else if panel_open {
            deck_height + 170.0
        } else {
            deck_height + 24.0
        };
        let side_padding = if narrow { 12.0 } else { 20.0 };
        let strip_inner_width = (viewport_width - side_padding * 2.0).max(1.0);
        let deck_width = strip_inner_width.min(1180.0);
        let deck_left = side_padding + ((strip_inner_width - deck_width) / 2.0).max(0.0);
        let content_left = deck_left + 16.0;
        let content_width = (deck_width - 32.0).max(1.0);
        let seek_bar_left = content_left + 64.0 + 10.0;
        let seek_bar_width = (content_width - 64.0 - 10.0 - 10.0 - 64.0).max(1.0);

        // Create and position the native child surface that hosts MPV.
        if player.active && self.player_surface.is_none() {
            if let Some(parent) = win32::extract_window_handle(window)
                && let Some(child) = win32::ChildWindow::create(parent, 0, 0, 100, 100)
            {
                let hwnd = child.raw();
                self.player_parent_hwnd = Some(parent);
                self.player_surface = Some(child);
                self.player_surface_bounds = (0, 0, 100, 100);
                self.send(ServiceCommand::AttachPlayerSurface { hwnd });
            }
        }
        if self.player_parent_hwnd.is_none() {
            self.player_parent_hwnd = win32::extract_window_handle(window);
        }
        if let Some(child) = &self.player_surface {
            let bounds = win32::docked_surface_bounds(
                viewport_width,
                viewport_height,
                scale,
                controls_height,
            );
            if bounds != self.player_surface_bounds
                && child.set_bounds(bounds.0, bounds.1, bounds.2, bounds.3)
            {
                self.player_surface_bounds = bounds;
            }
        }

        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x000000))
            .text_color(rgb(theme::text_primary()))
            .track_focus(&self.root_focus)
            .on_mouse_move(cx.listener(|this, _, _, cx| {
                this.note_player_activity(cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.note_player_activity(cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.player_seek_dragging || this.player_volume_dragging {
                        this.player_seek_dragging = false;
                        this.player_volume_dragging = false;
                        cx.notify();
                    }
                }),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                this.player_last_activity = std::time::Instant::now();
                if !this.player_controls_visible {
                    this.player_controls_visible = true;
                }
                if key == "tab" {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                } else {
                    this.handle_player_key(key, window, cx);
                }
            }));

        // Video region: the child HWND paints over this area while active.
        let mut video_area = div().flex_1().min_h(px(0.0)).w_full();
        if !player.active {
            video_area = video_area
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.0))
                .child(crate::components::state_panel(
                    "No playback is active",
                    "Pick a stream from a title's details page to start playback here. Direct HTTP streams play inside the SENZO window; torrent streams require the streaming server.",
                    theme::accent(),
                ));
        }
        root = root.child(video_area);

        let status_text = if let Some(error) = &player.error {
            format!("Playback error: {error}")
        } else if player.ended {
            "Playback ended".to_owned()
        } else if player.loading {
            "Loading stream...".to_owned()
        } else if player.buffering {
            "Buffering...".to_owned()
        } else if player.paused {
            "Paused".to_owned()
        } else {
            "Playing".to_owned()
        };
        let status_tone = if player.error.is_some() {
            theme::danger()
        } else if player.ended {
            theme::warning()
        } else if player.buffering || player.loading {
            theme::accent()
        } else {
            theme::success()
        };

        let duration = player.duration_ms.max(1);
        let fraction = (player.position_ms as f32 / duration as f32).clamp(0.0, 1.0);
        let percent = (fraction * 100.0).round() as i32;
        let hover_ratio = self.player_seek_hover_ratio.unwrap_or(fraction);
        let hover_seconds = self
            .player_seek_hover_seconds
            .unwrap_or(player.position_ms / 1000);
        let preview = player.thumbnail_preview.clone();
        let show_preview = self.player_seek_hover_ratio.is_some() && player.duration_ms > 0;

        let seek_bar = div()
            .id("player-seek-bar")
            .tab_index(0)
            .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
            .w_full()
            .h(px(16.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                if !*hovered && !this.player_seek_dragging {
                    this.player_seek_hover_ratio = None;
                    this.player_seek_hover_seconds = None;
                    this.send(ServiceCommand::ClearPlayerThumbnail);
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if this.snapshot.player.duration_ms == 0 {
                    return;
                }
                let x = event.position.x.to_f64() as f32;
                let ratio = ((x - seek_bar_left) / seek_bar_width).clamp(0.0, 1.0);
                let seconds = ((ratio as f64) * (this.snapshot.player.duration_ms as f64 / 1000.0))
                    .max(0.0) as u64;
                let changed = this.player_seek_hover_seconds != Some(seconds);
                this.player_seek_hover_ratio = Some(ratio);
                this.player_seek_hover_seconds = Some(seconds);
                if changed {
                    this.send(ServiceCommand::RequestPlayerThumbnail {
                        seconds: seconds as f64,
                    });
                }
                if this.player_seek_dragging {
                    let position_ms =
                        (ratio as f64 * this.snapshot.player.duration_ms as f64) as u64;
                    this.send(ServiceCommand::SeekAbsolute { position_ms });
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if this.snapshot.player.duration_ms == 0 {
                        return;
                    }
                    this.player_seek_dragging = true;
                    this.note_player_activity(cx);
                    let x = event.position.x.to_f64() as f32;
                    let ratio = ((x - seek_bar_left) / seek_bar_width).clamp(0.0, 1.0);
                    let position_ms =
                        (ratio as f64 * this.snapshot.player.duration_ms as f64) as u64;
                    this.send(ServiceCommand::SeekAbsolute { position_ms });
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if this.player_seek_dragging {
                        this.player_seek_dragging = false;
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .w_full()
                    .h(px(6.0))
                    .rounded_full()
                    .bg(rgba(0xffffff2e))
                    .overflow_hidden()
                    .child(
                        div()
                            .w(relative(fraction))
                            .h_full()
                            .rounded_full()
                            .bg(rgb(theme::accent())),
                    ),
            );

        let mut seek_column = div().w_full().flex().flex_col().gap(px(6.0));
        if show_preview {
            let mut preview_card = div()
                .w(px(180.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .p(px(6.0))
                .rounded(px(8.0))
                .bg(rgba(theme::overlay()))
                .border_1()
                .border_color(rgb(theme::card_border()));
            if !preview.image_path.is_empty() {
                preview_card = preview_card.child(
                    img(preview.image_path.clone())
                        .w_full()
                        .h(px(96.0))
                        .rounded(px(6.0))
                        .object_fit(gpui::ObjectFit::Cover),
                );
            }
            preview_card = preview_card
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(theme::text_primary()))
                        .child(format_time(hover_seconds.saturating_mul(1000))),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(rgb(theme::text_secondary()))
                        .child(if preview.status.is_empty() {
                            "Seek preview".to_owned()
                        } else {
                            preview.status.clone()
                        }),
                );
            seek_column = seek_column.child(
                div().w_full().flex().justify_start().child(
                    div()
                        .ml(relative((hover_ratio.clamp(0.0, 1.0) * 0.8).max(0.0)))
                        .child(preview_card),
                ),
            );
        }
        seek_column = seek_column.child(seek_bar);

        let seek_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .w(px(64.0))
                    .flex_none()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded_full()
                    .bg(rgba(0x00000088))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::text_primary()))
                    .child(format_time(player.position_ms)),
            )
            .child(div().flex_1().min_w(px(0.0)).child(seek_column))
            .child(
                div()
                    .w(px(64.0))
                    .flex_none()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded_full()
                    .bg(rgba(0x00000088))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::text_secondary()))
                    .child(format_time(player.duration_ms)),
            );

        let play_label = if player.paused || player.ended {
            "Play"
        } else {
            "Pause"
        };
        let seek_step = self.snapshot.settings.core.seek_time_duration.max(1000) as i64;
        let volume = player.volume.clamp(0.0, 2.0);
        let audio_label = player
            .audio_tracks
            .iter()
            .find(|track| track.selected)
            .map(|track| track.label.clone())
            .unwrap_or_else(|| "Default".to_owned());
        let subtitle_label = player
            .subtitle_tracks
            .iter()
            .find(|track| track.selected)
            .map(|track| track.label.clone())
            .unwrap_or_else(|| "Off".to_owned());

        let volume_slider_width: f32 = if narrow { 90.0 } else { 140.0 };
        let mute_button_width: f32 = 72.0;
        let volume_slider_left = content_left + mute_button_width + 8.0;
        let volume_slider = div()
            .id("player-volume-slider")
            .w(px(volume_slider_width))
            .h(px(16.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.player_volume_dragging = true;
                    this.note_player_activity(cx);
                    let x = event.position.x.to_f64() as f32;
                    let ratio =
                        ((x - volume_slider_left) / volume_slider_width).clamp(0.0, 1.0) as f64;
                    let volume = (ratio * 2.0).clamp(0.0, 2.0);
                    this.player_volume_drag_start_x = x;
                    this.player_volume_drag_start_value = volume;
                    this.send(ServiceCommand::SetVolume { volume });
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if !this.player_volume_dragging {
                    return;
                }
                let x = event.position.x.to_f64() as f32;
                let ratio = ((x - volume_slider_left) / volume_slider_width).clamp(0.0, 1.0) as f64;
                let volume = (ratio * 2.0).clamp(0.0, 2.0);
                this.send(ServiceCommand::SetVolume { volume });
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.player_volume_dragging = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w_full()
                    .h(px(5.0))
                    .rounded_full()
                    .bg(rgba(0xffffff2e))
                    .overflow_hidden()
                    .child(
                        div()
                            .w(relative((volume / 2.0).clamp(0.0, 1.0) as f32))
                            .h_full()
                            .rounded_full()
                            .bg(rgb(theme::accent())),
                    ),
            );

        let mute_label = if player.muted { "Unmute" } else { "Mute" };
        let mute_button = secondary_button("player-mute", mute_label)
            .w(px(mute_button_width))
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.note_player_activity(cx);
                this.send(ServiceCommand::ToggleMute);
                cx.notify();
            }));

        let volume_label = format!("{}%", (volume * 100.0).round() as i32);

        let left_tools = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(mute_button)
            .when(!narrow, |d| d.child(volume_slider))
            .when(!narrow, |d| {
                d.child(
                    div()
                        .w(px(40.0))
                        .text_size(px(11.0))
                        .text_color(rgb(theme::text_secondary()))
                        .child(volume_label.clone()),
                )
            });

        let center_transport = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .child(
                secondary_button("player-seek-back", format!("-{}s", seek_step / 1000)).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::SeekRelative {
                            delta_ms: -seek_step,
                        });
                        cx.notify();
                    }),
                ),
            )
            .child(
                primary_button("player-play-pause", play_label).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.send(ServiceCommand::TogglePause);
                        cx.notify();
                    },
                )),
            )
            .child(
                secondary_button("player-seek-forward", format!("+{}s", seek_step / 1000))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::SeekRelative {
                            delta_ms: seek_step,
                        });
                        cx.notify();
                    })),
            )
            .children(player.can_play_next.then(|| {
                secondary_button("player-next-episode", "Next").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.send(ServiceCommand::PlayNextEpisode);
                        cx.notify();
                    },
                ))
            }));

        let right_tools = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(6.0))
            .flex_wrap()
            .child(
                secondary_button("player-speed", format!("{:.2}x", player.speed)).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.send(ServiceCommand::CycleSpeed);
                        cx.notify();
                    }),
                ),
            )
            .child(
                secondary_button("player-audio-track", format!("Audio: {audio_label}")).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.player_panel =
                            if this.player_panel == crate::app::PlayerPanelTab::Tracks {
                                crate::app::PlayerPanelTab::None
                            } else {
                                crate::app::PlayerPanelTab::Tracks
                            };
                        this.note_player_activity(cx);
                        cx.notify();
                    }),
                ),
            )
            .child(
                secondary_button("player-subtitle-track", format!("Subs: {subtitle_label}"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.player_panel =
                            if this.player_panel == crate::app::PlayerPanelTab::Tracks {
                                crate::app::PlayerPanelTab::None
                            } else {
                                crate::app::PlayerPanelTab::Tracks
                            };
                        this.note_player_activity(cx);
                        cx.notify();
                    })),
            )
            .child({
                let label = if self.player_fullscreen {
                    "Exit full"
                } else {
                    "Fullscreen"
                };
                let btn = if self.player_fullscreen {
                    primary_button("player-fullscreen", label)
                } else {
                    secondary_button("player-fullscreen", label)
                };
                btn.on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_player_fullscreen(window, cx);
                }))
            })
            .child(ghost_button("player-close", "Close").on_click(cx.listener(
                |this, _, window, cx| {
                    if this.player_fullscreen || window.is_fullscreen() {
                        this.set_player_fullscreen(false, window, cx);
                    }
                    this.leave_player();
                    this.back(cx);
                },
            )));

        let mut panel_tabs = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_wrap();
        for tab in crate::app::PlayerPanelTab::ALL {
            let active = self.player_panel == tab;
            let id = SharedString::from(format!("player-tab-{}", tab.label().to_ascii_lowercase()));
            let label = tab.label();
            panel_tabs = panel_tabs.child(
                if active {
                    primary_button(id, label)
                } else {
                    secondary_button(id, label)
                }
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.player_panel = if this.player_panel == tab {
                        crate::app::PlayerPanelTab::None
                    } else {
                        tab
                    };
                    cx.notify();
                })),
            );
        }

        let panel = render_player_panel(self, &player, cx);

        let deck = div()
            .w_full()
            .max_w(px(1180.0))
            .rounded(px(24.0))
            .bg(rgba(0x12171de8))
            .border_1()
            .border_color(rgba(0x00bcd455))
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .flex_1()
                            .min_w(px(0.0))
                            .child(
                                secondary_button("player-back", "Back").on_click(cx.listener(
                                    |this, _, window, cx| {
                                        if this.player_fullscreen || window.is_fullscreen() {
                                            this.set_player_fullscreen(false, window, cx);
                                        }
                                        this.leave_player();
                                        this.back(cx);
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .min_w(px(0.0))
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(theme::accent()))
                                            .child("SENZO  /  NOW PLAYING"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(theme::text_primary()))
                                            .truncate()
                                            .child(if player.title.is_empty() {
                                                "SENZO Player".to_owned()
                                            } else {
                                                player.title.clone()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(rgb(theme::text_secondary()))
                                            .truncate()
                                            .child(if player.subtitle.is_empty() {
                                                status_text.clone()
                                            } else {
                                                format!("{}  •  {}", player.subtitle, status_text)
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(status_tone))
                                    .child(status_text.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(format!("{percent}%")),
                            ),
                    ),
            )
            .child(seek_row)
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .flex_wrap()
                    .child(left_tools)
                    .child(center_transport)
                    .child(right_tools),
            )
            .child(panel_tabs);
        let mut deck = deck;
        if let Some(panel) = panel {
            deck = deck.child(panel);
        }

        if controls_visible {
            let strip = div()
                .w_full()
                .flex_none()
                .h(px(controls_height))
                .px(px(side_padding))
                .py(px(12.0))
                .bg(rgba(0x000000cc))
                .flex()
                .items_end()
                .justify_center()
                .child(deck);

            root = root.child(strip);
        }

        root
    }

    pub(crate) fn set_player_fullscreen(
        &mut self,
        fullscreen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let actual = window.is_fullscreen();
        if actual != fullscreen {
            window.toggle_fullscreen();
        }
        self.player_fullscreen = window.is_fullscreen();
        cx.notify();
    }

    pub(crate) fn toggle_player_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !window.is_fullscreen();
        self.set_player_fullscreen(next, window, cx);
    }

    pub(crate) fn handle_player_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let seek_step = self.snapshot.settings.core.seek_time_duration.max(1000) as i64;
        let fullscreen_key = self
            .snapshot
            .settings
            .app
            .shortcut_fullscreen
            .trim()
            .to_ascii_lowercase();
        let mute_key = self
            .snapshot
            .settings
            .app
            .shortcut_mute
            .trim()
            .to_ascii_lowercase();
        let play_pause_key = self
            .snapshot
            .settings
            .app
            .shortcut_play_pause
            .trim()
            .to_ascii_lowercase();
        match key {
            _ if key == play_pause_key || key == "space" || key == "k" => {
                self.send(ServiceCommand::TogglePause);
                cx.notify();
            }
            "left" | "arrowleft" => {
                self.send(ServiceCommand::SeekRelative {
                    delta_ms: -seek_step,
                });
                cx.notify();
            }
            "right" | "arrowright" => {
                self.send(ServiceCommand::SeekRelative {
                    delta_ms: seek_step,
                });
                cx.notify();
            }
            "up" | "arrowup" => {
                let volume = (self.snapshot.player.volume + 0.05).clamp(0.0, 2.0);
                self.send(ServiceCommand::SetVolume { volume });
                cx.notify();
            }
            "down" | "arrowdown" => {
                let volume = (self.snapshot.player.volume - 0.05).clamp(0.0, 2.0);
                self.send(ServiceCommand::SetVolume { volume });
                cx.notify();
            }
            _ if key == mute_key || key == "m" => {
                self.send(ServiceCommand::ToggleMute);
                cx.notify();
            }
            _ if key == fullscreen_key || key == "f" => {
                self.toggle_player_fullscreen(window, cx);
            }
            "s" => {
                self.send(ServiceCommand::CycleSubtitleTrack);
                cx.notify();
            }
            "d" => {
                self.player_panel = if self.player_panel == crate::app::PlayerPanelTab::Stats {
                    crate::app::PlayerPanelTab::None
                } else {
                    crate::app::PlayerPanelTab::Stats
                };
                cx.notify();
            }
            "n" => {
                if self.snapshot.player.can_play_next {
                    self.send(ServiceCommand::PlayNextEpisode);
                }
            }
            "c" => {
                self.player_panel = if self.player_panel == crate::app::PlayerPanelTab::Chapters {
                    crate::app::PlayerPanelTab::None
                } else {
                    crate::app::PlayerPanelTab::Chapters
                };
                cx.notify();
            }
            "escape" => {
                if self.player_fullscreen || window.is_fullscreen() {
                    self.set_player_fullscreen(false, window, cx);
                } else {
                    self.leave_player();
                    self.back(cx);
                }
            }
            _ => {}
        }
    }
}

fn render_player_panel(
    this: &mut SenzoApp,
    player: &crate::services::snapshot::PlayerSnapshot,
    cx: &mut Context<SenzoApp>,
) -> Option<gpui::Stateful<Div>> {
    use crate::app::PlayerPanelTab;
    let panel = this.player_panel;
    if panel == PlayerPanelTab::None {
        return None;
    }
    let mut content = div()
        .id("player-panel-scroll")
        .w_full()
        .flex_1()
        .min_h(px(0.0))
        .overflow_scroll()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .pt(px(4.0));

    match panel {
        PlayerPanelTab::Chapters => {
            if player.chapters.is_empty() {
                content = content.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(theme::text_secondary()))
                        .child("No chapters reported by MPV."),
                );
            } else {
                let mut list = div().w_full().flex().flex_col().gap(px(4.0));
                for chapter in player.chapters.iter().take(40).cloned() {
                    let idx = chapter.index;
                    let label = if chapter.title.is_empty() {
                        format!("Chapter {}", chapter.index + 1)
                    } else {
                        chapter.title.clone()
                    };
                    let time = format_time(chapter.start_ms);
                    list = list.child(
                        secondary_button(
                            SharedString::from(format!("chapter-{idx}")),
                            format!("{time}  {label}"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::SeekChapter { index: idx });
                            cx.notify();
                        })),
                    );
                }
                content = content.child(list);
            }
        }
        PlayerPanelTab::Tracks => {
            let mut audio = div().w_full().flex().flex_col().gap(px(4.0)).child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Audio tracks"),
            );
            for track in player.audio_tracks.iter().cloned() {
                let id = track.id.clone();
                let label = if track.selected {
                    format!("ÃƒÂ¢Ã¢â‚¬â€Ã‚Â {}", track.label)
                } else {
                    track.label.clone()
                };
                audio = audio.child(
                    secondary_button(SharedString::from(format!("audio-{}", track.id)), label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::SetAudioTrack {
                                track_id: Some(id.clone()),
                            });
                            cx.notify();
                        })),
                );
            }
            let mut subs = div().w_full().flex().flex_col().gap(px(4.0)).child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Subtitle tracks"),
            );
            subs = subs.child(
                secondary_button(
                    "sub-off",
                    if player.subtitle_track.is_none() {
                        "ÃƒÂ¢Ã¢â‚¬â€Ã‚Â Off"
                    } else {
                        "Off"
                    }
                    .to_owned(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(ServiceCommand::SetSubtitleTrack { track_id: None });
                    cx.notify();
                })),
            );
            for track in player.subtitle_tracks.iter().cloned() {
                let id = track.id.clone();
                let label = if track.selected {
                    format!("ÃƒÂ¢Ã¢â‚¬â€Ã‚Â {}", track.label)
                } else {
                    track.label.clone()
                };
                subs = subs.child(
                    secondary_button(SharedString::from(format!("sub-{}", track.id)), label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::SetSubtitleTrack {
                                track_id: Some(id.clone()),
                            });
                            cx.notify();
                        })),
                );
            }
            content = content.child(audio).child(subs);
        }
        PlayerPanelTab::Video => {
            let mut row = div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(6.0))
                .flex_wrap();
            row = row
                .child(
                    secondary_button("sub-delay-down", "Sub delay -50ms").on_click(cx.listener(
                        |this, _, _, cx| {
                            let d = this.snapshot.player.subtitle_delay_ms - 50;
                            this.send(ServiceCommand::SetSubtitleDelay { delay_ms: d });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    secondary_button("sub-delay-up", "Sub delay +50ms").on_click(cx.listener(
                        |this, _, _, cx| {
                            let d = this.snapshot.player.subtitle_delay_ms + 50;
                            this.send(ServiceCommand::SetSubtitleDelay { delay_ms: d });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    secondary_button("audio-delay-down", "Audio delay -50ms").on_click(
                        cx.listener(|this, _, _, cx| {
                            let d = this.snapshot.player.audio_delay_ms - 50;
                            this.send(ServiceCommand::SetAudioDelay { delay_ms: d });
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    secondary_button("audio-delay-up", "Audio delay +50ms").on_click(cx.listener(
                        |this, _, _, cx| {
                            let d = this.snapshot.player.audio_delay_ms + 50;
                            this.send(ServiceCommand::SetAudioDelay { delay_ms: d });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    secondary_button("sub-scale-down", "Sub size -10%").on_click(cx.listener(
                        |this, _, _, cx| {
                            let s =
                                (this.snapshot.player.subtitle_scale_percent as f64 / 100.0) - 0.1;
                            this.send(ServiceCommand::SetSubtitleScale { scale: s });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    secondary_button("sub-scale-up", "Sub size +10%").on_click(cx.listener(
                        |this, _, _, cx| {
                            let s =
                                (this.snapshot.player.subtitle_scale_percent as f64 / 100.0) + 0.1;
                            this.send(ServiceCommand::SetSubtitleScale { scale: s });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    secondary_button("sub-offset-down", "Sub offset -1%").on_click(cx.listener(
                        |this, _, _, cx| {
                            let o = (this.snapshot.player.subtitle_offset_percent - 1.0)
                                .clamp(0.0, 100.0);
                            this.send(ServiceCommand::SetSubtitleOffset { offset_percent: o });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    secondary_button("sub-offset-up", "Sub offset +1%").on_click(cx.listener(
                        |this, _, _, cx| {
                            let o = (this.snapshot.player.subtitle_offset_percent + 1.0)
                                .clamp(0.0, 100.0);
                            this.send(ServiceCommand::SetSubtitleOffset { offset_percent: o });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    secondary_button(
                        "sub-bold",
                        if player.subtitle_bold {
                            "Bold: On"
                        } else {
                            "Bold: Off"
                        }
                        .to_owned(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let enabled = !this.snapshot.player.subtitle_bold;
                        this.send(ServiceCommand::SetSubtitleBold { enabled });
                        cx.notify();
                    })),
                )
                .child(
                    secondary_button(
                        "audio-passthrough",
                        if player.audio_passthrough {
                            "Passthrough: On"
                        } else {
                            "Passthrough: Off"
                        }
                        .to_owned(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let enabled = !this.snapshot.player.audio_passthrough;
                        this.send(ServiceCommand::SetAudioPassthrough { enabled });
                        cx.notify();
                    })),
                )
                .child(secondary_button("ab-a", "A-B set A").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.send(ServiceCommand::SetAbLoopA);
                        cx.notify();
                    },
                )))
                .child(secondary_button("ab-b", "A-B set B").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.send(ServiceCommand::SetAbLoopB);
                        cx.notify();
                    },
                )))
                .child(
                    secondary_button("ab-clear", "A-B clear").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.send(ServiceCommand::ClearAbLoop);
                            cx.notify();
                        },
                    )),
                );

            let mut hdr_row = div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(6.0))
                .flex_wrap()
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(theme::text_secondary()))
                        .child(format!(
                            "HDR: {} (content: {}, passthrough: {})",
                            crate::player_features::hdr_mode_label(player.hdr_mode),
                            if player.hdr_content { "yes" } else { "no" },
                            if player.hdr_passthrough_available {
                                "available"
                            } else {
                                "unavailable"
                            }
                        )),
                );
            for (label, mode) in [
                ("Auto", playback_mpv::HdrMode::Auto),
                ("Passthrough", playback_mpv::HdrMode::Passthrough),
                ("Tone-map", playback_mpv::HdrMode::ToneMap),
                ("Disabled", playback_mpv::HdrMode::Disabled),
            ] {
                let id = SharedString::from(format!("hdr-{}", label.to_ascii_lowercase()));
                let active = player.hdr_mode == mode;
                hdr_row = hdr_row.child(
                    (if active {
                        primary_button(id, label)
                    } else {
                        secondary_button(id, label)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::SetHdrMode { mode });
                        cx.notify();
                    })),
                );
            }

            let mut shader_row = div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(6.0))
                .flex_wrap()
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(theme::text_secondary()))
                        .child(format!("Shaders: {}", player.shader_status)),
                );
            for preset in crate::player_features::ShaderPreset::ALL {
                let available = player.shader_availability[preset.index()];
                let active = player.shader_preset == preset;
                let label = preset.display_name();
                let id = SharedString::from(format!("shader-{}", preset.index()));
                let mut btn = if active {
                    primary_button(id, label)
                } else {
                    secondary_button(id, label)
                };
                if available || preset == crate::player_features::ShaderPreset::Off {
                    btn = btn.on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::SetShaderPreset {
                            preset: preset as i32,
                        });
                        cx.notify();
                    }));
                }
                shader_row = shader_row.child(btn);
            }

            content = content.child(row).child(hdr_row).child(shader_row);
        }
        PlayerPanelTab::Stats => {
            let lines = vec![
                format!("Status: {}", player.status_message),
                format!(
                    "Time: {} / {}  buffered {}",
                    format_time(player.position_ms),
                    format_time(player.duration_ms),
                    format_time(player.buffered_until_ms)
                ),
                format!("Cache: {:.0}%", player.cache_buffering_percent),
                format!(
                    "Tracks: A{} S{}",
                    player.audio_tracks.len(),
                    player.subtitle_tracks.len()
                ),
                format!(
                    "Video: {}",
                    if player.video_format.is_empty() {
                        "unknown"
                    } else {
                        player.video_format.as_str()
                    }
                ),
                format!(
                    "Audio: {}",
                    if player.audio_format.is_empty() {
                        "unknown"
                    } else {
                        player.audio_format.as_str()
                    }
                ),
                format!(
                    "Decoder: {}",
                    if player.hardware_decoder.is_empty() {
                        "unknown"
                    } else {
                        player.hardware_decoder.as_str()
                    }
                ),
                format!(
                    "HDR: {} / content {}",
                    crate::player_features::hdr_mode_label(player.hdr_mode),
                    if player.hdr_content { "yes" } else { "no" }
                ),
                format!(
                    "Spatial: req {} / applied {} ({})",
                    crate::player_features::spatial_audio_mode_label(
                        player.spatial_audio_requested
                    ),
                    crate::player_features::spatial_audio_mode_label(player.spatial_audio_applied),
                    if player.spatial_audio_status.is_empty() {
                        "no status"
                    } else {
                        player.spatial_audio_status.as_str()
                    }
                ),
                format!(
                    "Shaders: {}",
                    if player.shader_status.is_empty() {
                        "n/a"
                    } else {
                        player.shader_status.as_str()
                    }
                ),
            ];
            let mut list = div().w_full().flex().flex_col().gap(px(2.0));
            for line in lines {
                list = list.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(theme::text_secondary()))
                        .child(line),
                );
            }
            content = content.child(list);
        }
        PlayerPanelTab::Stream => {
            let lines = vec![
                format!(
                    "Source: {}",
                    if player.stream_source.is_empty() {
                        "unknown"
                    } else {
                        player.stream_source.as_str()
                    }
                ),
                format!(
                    "Details: {}",
                    if player.stream_details.is_empty() {
                        "n/a"
                    } else {
                        player.stream_details.as_str()
                    }
                ),
                format!(
                    "File: {}",
                    if player.filename.is_empty() {
                        "n/a"
                    } else {
                        player.filename.as_str()
                    }
                ),
                format!(
                    "Format: {}",
                    if player.file_format.is_empty() {
                        "n/a"
                    } else {
                        player.file_format.as_str()
                    }
                ),
                format!(
                    "Size: {}",
                    player
                        .file_size
                        .map(|v| format!("{} bytes", v))
                        .unwrap_or_else(|| "unknown".to_owned())
                ),
                format!(
                    "Next episode: {}",
                    player
                        .next_episode_title
                        .clone()
                        .unwrap_or_else(|| "none".to_owned())
                ),
            ];
            let mut list = div().w_full().flex().flex_col().gap(px(2.0));
            for line in lines {
                list = list.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(theme::text_secondary()))
                        .child(line),
                );
            }
            content = content.child(list);
        }
        PlayerPanelTab::None => {}
    }

    Some(content)
}
fn format_time(ms: u64) -> String {
    let total_seconds = ms / 1000;
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[allow(dead_code)]
fn _keep_rgba() {
    let _ = rgba(theme::overlay());
}
