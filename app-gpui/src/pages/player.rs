//! Full-window player route. The video itself is rendered by the embedded MPV
//! child HWND docked above this view's controls strip; GPUI draws the title,
//! seek bar, transport controls, track selectors and status feedback.

use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, Window, div, prelude::*, px, relative,
    rgb, rgba,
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
        let player = self.snapshot.player.clone();
        let viewport = window.viewport_size();
        let viewport_width = viewport.width.to_f64() as f32;
        let viewport_height = viewport.height.to_f64() as f32;
        let scale = window.scale_factor();
        let narrow = viewport_width < 700.0;
        let compact = viewport_width < 960.0;
        let controls_height = if narrow { 184.0 } else { CONTROLS_HEIGHT };
        let side_padding = if narrow {
            12.0
        } else if compact {
            16.0
        } else {
            20.0
        };

        // Create and position the native child surface that hosts MPV.
        if player.active && self.player_surface.is_none() {
            if let Some(parent) = win32::extract_window_handle(window)
                && let Some(child) = win32::ChildWindow::create(parent, 0, 0, 100, 100)
            {
                let hwnd = child.raw();
                self.player_surface = Some(child);
                self.player_surface_bounds = (0, 0, 100, 100);
                self.send(ServiceCommand::AttachPlayerSurface { hwnd });
            }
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
            .text_color(rgb(theme::TEXT_PRIMARY))
            .track_focus(&self.root_focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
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
                    theme::ACCENT,
                ));
        }
        root = root.child(video_area);

        // Docked controls strip (kept outside the child HWND rect).
        let status_text = if let Some(error) = &player.error {
            format!("Playback error: {error}")
        } else if player.ended {
            "Playback ended".to_owned()
        } else if player.loading {
            "Loading stream…".to_owned()
        } else if player.buffering {
            "Buffering…".to_owned()
        } else if player.paused {
            "Paused".to_owned()
        } else {
            "Playing".to_owned()
        };
        let status_tone = if player.error.is_some() {
            theme::DANGER
        } else if player.ended {
            theme::WARNING
        } else if player.buffering || player.loading {
            theme::ACCENT
        } else {
            theme::SUCCESS
        };

        let title_row = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(if narrow { 6.0 } else { 12.0 }))
            .flex_wrap()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::TEXT_PRIMARY))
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
                            .text_color(rgb(theme::TEXT_SECONDARY))
                            .truncate()
                            .child(if player.subtitle.is_empty() {
                                status_text.clone()
                            } else {
                                format!("{} · {}", player.subtitle, status_text)
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(if narrow { 4.0 } else { 8.0 }))
                    .flex_none()
                    .children(if narrow {
                        None
                    } else {
                        Some(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(status_tone))
                                .child(status_text),
                        )
                    })
                    .child(
                        secondary_button(
                            "player-fullscreen",
                            if narrow {
                                if self.player_fullscreen {
                                    "Exit full"
                                } else {
                                    "Full"
                                }
                            } else if self.player_fullscreen {
                                "Exit fullscreen"
                            } else {
                                "Fullscreen"
                            },
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_player_fullscreen(window, cx);
                        })),
                    )
                    .child(
                        ghost_button(
                            "player-close",
                            if narrow { "Close" } else { "Close player" },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.leave_player();
                            this.back(cx);
                        })),
                    ),
            );

        // Seek bar with click-to-seek.
        let duration = player.duration_ms.max(1);
        let fraction = (player.position_ms as f32 / duration as f32).clamp(0.0, 1.0);
        let bar_window_width = viewport_width;
        let seek_bar = div()
            .id("player-seek-bar")
            .tab_index(0)
            .focus_visible(|style| style.border_color(rgb(theme::FOCUS_RING)))
            .w_full()
            .h(px(16.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if this.snapshot.player.duration_ms == 0 {
                        return;
                    }
                    let x = event.position.x.to_f64() as f32;
                    let usable = (bar_window_width - 40.0).max(1.0);
                    let fraction = ((x - 20.0) / usable).clamp(0.0, 1.0);
                    let position_ms =
                        (fraction as f64 * this.snapshot.player.duration_ms as f64) as u64;
                    this.send(ServiceCommand::SeekAbsolute { position_ms });
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w_full()
                    .h(px(6.0))
                    .rounded_full()
                    .bg(rgb(theme::CARD_BORDER))
                    .overflow_hidden()
                    .child(
                        div()
                            .w(relative(fraction))
                            .h_full()
                            .rounded_full()
                            .bg(rgb(theme::ACCENT)),
                    ),
            );
        let progress_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(if narrow { 6.0 } else { 10.0 }))
            .child(
                div()
                    .w(px(if narrow { 40.0 } else { 52.0 }))
                    .flex_none()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(format_time(player.position_ms)),
            )
            .child(div().flex_1().min_w(px(0.0)).child(seek_bar))
            .child(
                div()
                    .w(px(if narrow { 40.0 } else { 52.0 }))
                    .flex_none()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(format_time(player.duration_ms)),
            );

        let play_label = if player.paused || player.ended {
            "▶ Play"
        } else {
            "⏸ Pause"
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

        let mut transport = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_wrap();
        transport =
            transport
                .child(
                    primary_button("player-play-pause", play_label).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.send(ServiceCommand::TogglePause);
                            cx.notify();
                        },
                    )),
                )
                .child(
                    secondary_button("player-seek-back", format!("−{}s", seek_step / 1000))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::SeekRelative {
                                delta_ms: -seek_step,
                            });
                            cx.notify();
                        })),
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
                .child(
                    secondary_button("player-speed", format!("{:.2}x", player.speed)).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.send(ServiceCommand::CycleSpeed);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    secondary_button("player-mute", if player.muted { "Unmute" } else { "Mute" })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(ServiceCommand::ToggleMute);
                            cx.notify();
                        })),
                )
                .child(
                    ghost_button("player-volume-down", "Vol −").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.send(ServiceCommand::SetVolume {
                                volume: (volume - 0.05).clamp(0.0, 1.0),
                            });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    ghost_button("player-volume-up", "Vol +").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.send(ServiceCommand::SetVolume {
                                volume: (volume + 0.05).clamp(0.0, 1.0),
                            });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    secondary_button("player-audio-track", format!("Audio: {audio_label}"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(ServiceCommand::CycleAudioTrack);
                            cx.notify();
                        })),
                )
                .child(
                    secondary_button(
                        "player-subtitle-track",
                        format!("Subtitles: {subtitle_label}"),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(ServiceCommand::CycleSubtitleTrack);
                        cx.notify();
                    })),
                );

        let strip = div()
            .w_full()
            .flex_none()
            .h(px(controls_height))
            .px(px(side_padding))
            .py(px(if narrow { 8.0 } else { 10.0 }))
            .bg(rgb(theme::SECONDARY_BACKGROUND))
            .border_1()
            .border_color(rgb(theme::CARD_BORDER))
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(6.0))
            .child(title_row)
            .child(progress_row)
            .child(transport);

        root.child(strip)
    }

    pub(crate) fn toggle_player_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.toggle_fullscreen();
        self.player_fullscreen = !self.player_fullscreen;
        cx.notify();
    }

    pub(crate) fn handle_player_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let seek_step = self.snapshot.settings.core.seek_time_duration.max(1000) as i64;
        match key {
            "space" => {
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
                let volume = (self.snapshot.player.volume + 0.05).clamp(0.0, 1.0);
                self.send(ServiceCommand::SetVolume { volume });
                cx.notify();
            }
            "down" | "arrowdown" => {
                let volume = (self.snapshot.player.volume - 0.05).clamp(0.0, 1.0);
                self.send(ServiceCommand::SetVolume { volume });
                cx.notify();
            }
            "m" => {
                self.send(ServiceCommand::ToggleMute);
                cx.notify();
            }
            "f" => {
                self.toggle_player_fullscreen(window, cx);
            }
            "s" => {
                self.send(ServiceCommand::CycleSubtitleTrack);
                cx.notify();
            }
            _ => {}
        }
    }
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
    let _ = rgba(theme::OVERLAY);
}
