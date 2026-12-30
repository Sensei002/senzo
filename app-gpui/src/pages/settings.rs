//! Settings, profiles, shortcuts, Plugins/Direct Sources, and the download
//! queue.

use gpui::{
    Context, Div, FontWeight, KeyDownEvent, SharedString, Stateful, div, prelude::*, px, relative,
    rgb,
};

use stremio_core::types::profile::Settings as ProfileSettings;

use crate::{
    app::{SenzoApp, SettingsSection},
    backend::ServiceCommand,
    components::{
        badge, chip, danger_button, ghost_button, panel, primary_button, secondary_button,
        section_heading, state_panel, text_input_shell, toggle_switch,
    },
    theme,
};

impl SenzoApp {
    pub(super) fn render_settings(&mut self, cx: &mut Context<Self>) -> Div {
        let mut content = div().w_full().flex().flex_col().gap(px(16.0));
        let mut tabs = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_wrap();
        for section in SettingsSection::ALL {
            tabs = tabs.child(
                chip(
                    format!("settings-tab-{}", section.label()),
                    section.label(),
                    self.settings_section == section,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_section = section;
                    cx.notify();
                })),
            );
        }
        content = content.child(tabs);

        let body = match self.settings_section {
            SettingsSection::General => self.render_settings_general(cx),
            SettingsSection::Playback => self.render_settings_playback(cx),
            SettingsSection::Appearance => self.render_settings_appearance(cx),
            SettingsSection::Profiles => self.render_profiles_section(cx),
            SettingsSection::Shortcuts => self.render_shortcuts_modal(cx),
            SettingsSection::About => self.render_settings_about(cx),
        };
        content.child(body)
    }

    fn setting_row(
        &self,
        id: &str,
        title: &str,
        help: &str,
        on: bool,
        command: ServiceCommand,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(SharedString::from(id.to_owned()))
            .tab_index(0)
            .aria_label(format!("Toggle setting: {title}"))
            .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
            .active(|style| style.bg(rgb(theme::surface_raised())))
            .w_full()
            .py(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(command.clone());
                cx.notify();
            }))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::text_primary()))
                            .child(title.to_owned()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::text_muted()))
                            .child(help.to_owned()),
                    ),
            )
            .child(toggle_switch(on))
    }

    fn core_toggle(
        &self,
        id: &str,
        title: &str,
        help: &str,
        current: bool,
        update: impl FnOnce(&mut ProfileSettings),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut next = self.snapshot.settings.core.clone();
        update(&mut next);
        self.setting_row(
            id,
            title,
            help,
            current,
            ServiceCommand::ApplyCoreSettings(next),
            cx,
        )
    }

    fn render_settings_general(&self, cx: &mut Context<Self>) -> Div {
        let core = self.snapshot.settings.core.clone();
        let app = self.snapshot.settings.app.clone();
        let mut body = div().flex().flex_col().gap(px(2.0));
        body = body.child(self.setting_row(
            "setting-living-room",
            "Living-room console mode",
            "Use the console-style header, tab rail, and living-room badge.",
            app.living_room_mode,
            ServiceCommand::SetLivingRoomMode(!app.living_room_mode),
            cx,
        ));
        body = body.child(self.setting_row(
            "setting-discord-rpc",
            "Discord Rich Presence",
            "Show SENZO browsing and playback activity in Discord when Discord is running.",
            app.discord_rpc_enabled,
            ServiceCommand::SetDiscordRpcEnabled(!app.discord_rpc_enabled),
            cx,
        ));
        body = body.child(self.setting_row(
            "setting-hide-spoilers",
            "Hide spoilers",
            "Hide descriptions and episode overviews for titles that are not in your library.",
            core.hide_spoilers,
            ServiceCommand::ApplyCoreSettings({
                let mut next = core.clone();
                next.hide_spoilers = !core.hide_spoilers;
                next
            }),
            cx,
        ));
        body = body.child(self.setting_row(
            "setting-gamepad",
            "Gamepad support (saved preference)",
            "Stored in your SENZO profile. Gamepad input handling is not wired into the GPUI window yet.",
            core.gamepad_support,
            ServiceCommand::ApplyCoreSettings({
                let mut next = core.clone();
                next.gamepad_support = !core.gamepad_support;
                next
            }),
            cx,
        ));

        let clear = div()
            .w_full()
            .py(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::text_primary()))
                            .child("Search history"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::text_muted()))
                            .child("Delete every recent search query stored in your profile."),
                    ),
            )
            .child(
                secondary_button("setting-clear-history", "Clear search history").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.send(ServiceCommand::ClearSearchHistory);
                        cx.notify();
                    }),
                ),
            );
        body = body.child(clear);

        let server_url = core.streaming_server_url.to_string();
        let server_status = if self.snapshot.streaming_server_available {
            "connected/available"
        } else if let Some(error) = self.snapshot.streaming_server_error.as_deref() {
            error
        } else {
            "not available"
        };
        let server_row = div()
            .w_full()
            .py(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::text_primary()))
                            .child("Streaming server"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::text_muted()))
                            .child(format!("URL: {server_url}")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::text_muted()))
                            .child(format!("Status: {server_status}")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::text_muted()))
                            .child("Needed for torrent/magnet/archive playback. The GPUI build starts an embedded local streaming server automatically."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .flex_wrap()
                    .child(
                        secondary_button("setting-reload-streaming-server", "Reload").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.send(ServiceCommand::ReloadStreamingServer);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        secondary_button("setting-default-streaming-server", "Use local default").on_click(
                            cx.listener(|this, _, _, cx| {
                                let mut next = this.snapshot.settings.core.clone();
                                if let Ok(url) = url::Url::parse("http://127.0.0.1:11470/") {
                                    next.streaming_server_url = url;
                                    this.send(ServiceCommand::ApplyCoreSettings(next));
                                    this.send(ServiceCommand::ReloadStreamingServer);
                                    this.push_notice("Streaming server URL set to local default (http://127.0.0.1:11470/).".to_owned());
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        secondary_button("setting-download-streaming-server", "Download server").on_click(
                            cx.listener(|this, _, _, cx| {
                                let _ = std::process::Command::new("explorer")
                                    .arg(crate::backend::STREAMING_SERVER_DOWNLOAD_URL)
                                    .spawn();
                                this.push_notice("Opened streaming server download page.".to_owned());
                                cx.notify();
                            }),
                        ),
                    ),
            );
        body = body.child(server_row);

        panel()
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(body)
    }

    fn render_settings_playback(&self, cx: &mut Context<Self>) -> Div {
        let core = self.snapshot.settings.core.clone();
        let mut body = div().flex().flex_col().gap(px(2.0));
        body = body.child(self.core_toggle(
            "setting-hardware-decoding",
            "Hardware decoding",
            "Pass hardware decoding to the embedded MPV player when playback starts.",
            core.hardware_decoding,
            |settings| settings.hardware_decoding = !core.hardware_decoding,
            cx,
        ));
        body = body.child(self.core_toggle(
            "setting-binge-watching",
            "Binge watching",
            "Keep the next-episode behaviour enabled for series playback.",
            core.binge_watching,
            |settings| settings.binge_watching = !core.binge_watching,
            cx,
        ));
        body = body.child(self.core_toggle(
            "setting-play-background",
            "Play in background",
            "Allow playback to continue when the player is not focused.",
            core.play_in_background,
            |settings| settings.play_in_background = !core.play_in_background,
            cx,
        ));
        body = body.child(self.core_toggle(
            "setting-pause-minimize",
            "Pause on minimize",
            "Pause active playback when the SENZO window is minimized.",
            core.pause_on_minimize,
            |settings| settings.pause_on_minimize = !core.pause_on_minimize,
            cx,
        ));
        body = body.child(self.core_toggle(
            "setting-esc-fullscreen",
            "Escape leaves fullscreen first",
            "While playing fullscreen, Escape exits fullscreen before leaving the player.",
            core.esc_exit_fullscreen,
            |settings| settings.esc_exit_fullscreen = !core.esc_exit_fullscreen,
            cx,
        ));
        body = body.child(self.core_toggle(
            "setting-auto-subtitles",
            "Auto-select subtitles",
            "Prefer subtitle tracks matching your preferred subtitle language.",
            core.subtitles_auto_select,
            |settings| settings.subtitles_auto_select = !core.subtitles_auto_select,
            cx,
        ));
        body = body.child(self.core_toggle(
            "setting-subtitle-bold",
            "Bold subtitles",
            "Render subtitles in bold when MPV applies your subtitle style.",
            core.subtitles_bold,
            |settings| settings.subtitles_bold = !core.subtitles_bold,
            cx,
        ));
        body = body.child(self.core_toggle(
            "setting-audio-passthrough",
            "Audio passthrough",
            "Request passthrough of supported audio codecs to the output device.",
            core.audio_passthrough,
            |settings| settings.audio_passthrough = !core.audio_passthrough,
            cx,
        ));

        // Subtitle size stepper.
        let size = core.subtitles_size;
        let smaller = {
            let mut next = core.clone();
            next.subtitles_size = size.saturating_sub(2).max(10);
            next
        };
        let larger = {
            let mut next = core.clone();
            next.subtitles_size = size.saturating_add(2).min(100);
            next
        };
        body = body.child(
            div()
                .w_full()
                .py(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme::text_primary()))
                                .child("Subtitle size"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(theme::text_muted()))
                                .child("Applied to MPV subtitles (10-100)."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            ghost_button("setting-sub-size-down", "A-").on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send(ServiceCommand::ApplyCoreSettings(smaller.clone()));
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            div()
                                .w(px(32.0))
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme::text_primary()))
                                .child(size.to_string()),
                        )
                        .child(
                            ghost_button("setting-sub-size-up", "+").on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send(ServiceCommand::ApplyCoreSettings(larger.clone()));
                                    cx.notify();
                                },
                            )),
                        ),
                ),
        );

        // Seek step presets.
        let mut seek_row = div()
            .w_full()
            .py(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::text_primary()))
                            .child("Seek step"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::text_muted()))
                            .child("Seconds moved by the seek controls and arrow keys."),
                    ),
            );
        let mut presets = div().flex().items_center().gap(px(6.0));
        for seconds in [5u32, 10, 30] {
            let selected = core.seek_time_duration == seconds * 1000;
            let mut next = core.clone();
            next.seek_time_duration = seconds * 1000;
            presets = presets.child(
                chip(
                    format!("setting-seek-{seconds}"),
                    format!("{seconds}s"),
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(ServiceCommand::ApplyCoreSettings(next.clone()));
                    cx.notify();
                })),
            );
        }
        seek_row = seek_row.child(presets);
        body = body.child(seek_row);

        // Shader preset (GPUI-owned setting).
        let mut shader_row = div()
            .w_full()
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(theme::text_primary())).child("Video shaders"))
                    .child(div().text_size(px(11.0)).text_color(rgb(theme::text_muted())).child("Anime4K/FSR presets for the embedded MPV player. Availability depends on shader files under the MPV config directory.")),
            );
        let mut shader_chips = div().flex().items_center().gap(px(6.0)).flex_wrap();
        let selected_shader = self.snapshot.settings.app.shader_preset;
        for preset in crate::player_features::ShaderPreset::ALL {
            let active = selected_shader == preset;
            shader_chips = shader_chips.child(
                chip(
                    format!("setting-shader-{}", preset.index()),
                    preset.display_name().to_owned(),
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(ServiceCommand::SetShaderPreset {
                        preset: preset as i32,
                    });
                    cx.notify();
                })),
            );
        }
        shader_row = shader_row.child(shader_chips);
        body = body.child(shader_row);

        // Spatial audio mode (GPUI-owned setting).
        let mut spatial_row = div()
            .w_full()
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(theme::text_primary())).child("Spatial audio"))
                    .child(div().text_size(px(11.0)).text_color(rgb(theme::text_muted())).child("Select the MPV spatial-audio mode. Omniphony 3D requires the patched libmpv runtime; unavailable modes are reported honestly at playback time.")),
            );
        let mut spatial_chips = div().flex().items_center().gap(px(6.0)).flex_wrap();
        let selected_spatial = self.snapshot.settings.app.spatial_audio_mode;
        for mode in [
            playback_mpv::SpatialAudioMode::Disabled,
            playback_mpv::SpatialAudioMode::OmniphonySpatial,
            playback_mpv::SpatialAudioMode::BinauralHrtf,
            playback_mpv::SpatialAudioMode::SurroundMatrix,
        ] {
            let active = selected_spatial == mode;
            spatial_chips = spatial_chips.child(
                chip(
                    format!(
                        "setting-spatial-{}",
                        crate::player_features::spatial_audio_mode_id(mode)
                    ),
                    crate::player_features::spatial_audio_mode_label(mode).to_owned(),
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(ServiceCommand::SetSpatialAudioMode { mode });
                    cx.notify();
                })),
            );
        }
        spatial_row = spatial_row.child(spatial_chips);
        body = body.child(spatial_row);

        body = body.child(
            div()
                .w_full()
                .pt(px(10.0))
                .text_size(px(11.0))
                .text_color(rgb(theme::text_muted()))
                .child("Embedded playback applies core profile settings (hardware decoding, subtitle style, audio passthrough, seek step) and GPUI playback settings (shader preset, spatial audio). Per-title chapter/track/delay/offset/HDR controls are available in the player panels; thumbnail seek preview is not wired in the GPUI build yet."),
        );
        panel()
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(body)
    }

    fn render_profiles_section(&self, cx: &mut Context<Self>) -> Div {
        let settings = self.snapshot.settings.clone();
        let mut body = div().flex().flex_col().gap(px(10.0));
        for profile in &settings.profiles {
            let mut row = panel()
                .p(px(14.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(36.0))
                                .h(px(36.0))
                                .rounded_full()
                                .bg(rgb(if profile.active {
                                    theme::accent()
                                } else {
                                    theme::surface_raised()
                                }))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(if profile.active {
                                    theme::accent_contrast()
                                } else {
                                    theme::text_secondary()
                                }))
                                .child(
                                    profile
                                        .name
                                        .chars()
                                        .next()
                                        .map(|ch| ch.to_uppercase().collect::<String>())
                                        .unwrap_or_else(|| "?".to_owned()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(14.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(theme::text_primary()))
                                                .child(profile.name.clone()),
                                        )
                                        .child(badge(
                                            profile.role.to_uppercase(),
                                            if profile.role == "owner" {
                                                theme::accent()
                                            } else if profile.role == "kids" {
                                                theme::warning()
                                            } else {
                                                theme::text_secondary()
                                            },
                                        ))
                                        .when(profile.active, |row| {
                                            row.child(badge("ACTIVE", theme::success()))
                                        })
                                        .when(profile.has_pin, |row| {
                                            row.child(badge("PIN", theme::text_muted()))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(rgb(theme::text_muted()))
                                        .child(profile.id.clone()),
                                ),
                        ),
                );
            let mut actions = div().flex().items_center().gap(px(6.0)).flex_wrap();
            if !profile.active {
                let id = profile.id.clone();
                let has_pin = profile.has_pin;
                actions = actions.child(
                    secondary_button(format!("profile-switch-{}", profile.id), "Switch").on_click(
                        cx.listener(move |this, _, _, cx| {
                            if has_pin {
                                this.begin_profile_pin_prompt(
                                    id.clone(),
                                    crate::app::ProfilePinAction::Switch,
                                );
                            } else {
                                this.send(ServiceCommand::SwitchProfile {
                                    profile_id: id.clone(),
                                    pin: None,
                                });
                            }
                            cx.notify();
                        }),
                    ),
                );
            }
            if !profile.has_pin {
                let id = profile.id.clone();
                actions = actions.child(
                    secondary_button(format!("profile-pin-set-{}", profile.id), "Set PIN")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.begin_profile_pin_prompt(
                                id.clone(),
                                crate::app::ProfilePinAction::Set,
                            );
                            cx.notify();
                        })),
                );
            } else {
                let id = profile.id.clone();
                actions = actions.child(
                    secondary_button(format!("profile-pin-clear-{}", profile.id), "Remove PIN")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.begin_profile_pin_prompt(
                                id.clone(),
                                crate::app::ProfilePinAction::Clear,
                            );
                            cx.notify();
                        })),
                );
            }
            if profile.role != "owner" && !profile.active {
                let id = profile.id.clone();
                actions = actions.child(
                    danger_button(format!("profile-delete-{}", profile.id), "Delete").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::DeleteProfile {
                                profile_id: id.clone(),
                            });
                            cx.notify();
                        }),
                    ),
                );
            }
            row = row.child(actions);
            body = body.child(row);
        }

        // Create profile form.
        let name_input = text_input_shell(
            "profile-name-input",
            &self.profile_name_input,
            "New profile name",
            self.profile_name_focused,
            &self.profile_name_focus,
        )
        .w(px(240.0))
        .on_click(cx.listener(|this, _, window, cx| {
            this.profile_name_focused = true;
            window.focus(&this.profile_name_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            let key = event.keystroke.key.as_str();
            match key {
                "backspace" => {
                    cx.stop_propagation();
                    this.profile_name_input.pop();
                    cx.notify();
                }
                "escape" => {
                    cx.stop_propagation();
                    this.profile_name_focused = false;
                    cx.notify();
                }
                _ => {
                    if let Some(ch) = event.keystroke.key_char.as_deref()
                        && !ch.is_empty()
                        && !event.keystroke.modifiers.control
                        && !event.keystroke.modifiers.platform
                        && !event.keystroke.modifiers.alt
                        && this.profile_name_input.chars().count() < 40
                    {
                        cx.stop_propagation();
                        this.profile_name_input.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }));
        let mut create_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_wrap()
            .child(name_input);
        for role in [("standard", "Standard"), ("kids", "Kids")] {
            create_row = create_row.child(
                chip(
                    format!("profile-role-{}", role.0),
                    role.1,
                    self.profile_role == role.0,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.profile_role = role.0;
                    cx.notify();
                })),
            );
        }
        create_row = create_row.child(primary_button("profile-create", "Create profile").on_click(
            cx.listener(|this, _, _, cx| {
                let name = this.profile_name_input.trim().to_owned();
                if !name.is_empty() {
                    this.send(ServiceCommand::CreateProfile {
                        name,
                        role: this.profile_role.to_owned(),
                    });
                    this.profile_name_input.clear();
                }
                cx.notify();
            }),
        ));
        body = body.child(
            panel()
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::text_primary()))
                        .child("Create a local profile"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(theme::text_muted()))
                        .child("Profiles are stored in the shared SENZO database. Switching profiles rebuilds the core runtime with that profile's add-ons, library, and settings. PIN-protected profiles require the PIN before switching."),
                )
                .child(create_row),
        );
        body
    }

    pub(crate) fn render_profiles_modal(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::text_primary()))
                            .child("Profiles"),
                    )
                    .child(
                        ghost_button("profiles-modal-close", "Close")
                            .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))),
                    ),
            )
            .child(self.render_profiles_section(cx))
    }

    pub(crate) fn render_shortcuts_modal(&self, cx: &mut Context<Self>) -> Div {
        let fixed = [
            ("1-8", "Switch primary section"),
            ("Enter", "Submit header search"),
            ("Esc", "Close overlay, leave fullscreen, or go back"),
            ("Backspace", "Navigate back"),
            ("Ctrl + Backspace", "Navigate forward"),
            ("Alt + Left / Alt + Right", "Navigate back / forward"),
            ("Click video", "Show or hide player controls"),
            ("Left / Right", "Seek backward / forward"),
            ("Up / Down", "Volume up / down"),
        ];

        let app = &self.snapshot.settings.app;
        let editable: [(&str, &str, String); 4] = [
            (
                "palette",
                "Open command palette",
                app.shortcut_palette.clone(),
            ),
            (
                "play_pause",
                "Play / pause",
                app.shortcut_play_pause.clone(),
            ),
            ("mute", "Mute / unmute", app.shortcut_mute.clone()),
            (
                "fullscreen",
                "Toggle fullscreen",
                app.shortcut_fullscreen.clone(),
            ),
        ];

        let mut rows = div().flex().flex_col().gap(px(8.0));
        rows = rows.child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::text_primary()))
                .child("Rebindable shortcuts"),
        );

        for (action, label, current) in editable {
            let action_id = action.to_owned();
            let action_save = action.to_owned();
            let is_editing = self.shortcut_edit_action.as_deref() == Some(action);
            let mut row = div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .py(px(4.0))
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
                                .text_color(rgb(theme::text_secondary()))
                                .child(label.to_owned()),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(theme::text_muted()))
                                .child(format!("Current: {current}")),
                        ),
                );

            if is_editing {
                row = row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            text_input_shell(
                                format!("shortcut-input-{action}"),
                                &self.shortcut_input,
                                "e.g. ctrl+k or f",
                                self.shortcut_input_focused,
                                &self.shortcut_input_focus,
                            )
                            .w(px(180.0))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.shortcut_input_focused = true;
                                window.focus(&this.shortcut_input_focus, cx);
                                cx.notify();
                            }))
                            .on_key_down(cx.listener(
                                |this, event: &KeyDownEvent, _, cx| {
                                    let key = event.keystroke.key.as_str();
                                    match key {
                                        "enter" => {
                                            cx.stop_propagation();
                                            if let Some(action) = this.shortcut_edit_action.clone()
                                            {
                                                let value =
                                                    this.shortcut_input.trim().to_ascii_lowercase();
                                                if !value.is_empty() {
                                                    this.send(ServiceCommand::SetShortcut {
                                                        action,
                                                        value,
                                                    });
                                                }
                                            }
                                            this.shortcut_edit_action = None;
                                            this.shortcut_input.clear();
                                            this.shortcut_input_focused = false;
                                            cx.notify();
                                        }
                                        "escape" => {
                                            cx.stop_propagation();
                                            this.shortcut_edit_action = None;
                                            this.shortcut_input.clear();
                                            this.shortcut_input_focused = false;
                                            cx.notify();
                                        }
                                        "backspace" => {
                                            cx.stop_propagation();
                                            this.shortcut_input.pop();
                                            cx.notify();
                                        }
                                        _ => {
                                            if let Some(ch) = event.keystroke.key_char.as_deref()
                                                && !ch.is_empty()
                                                && !event.keystroke.modifiers.control
                                                && !event.keystroke.modifiers.platform
                                                && !event.keystroke.modifiers.alt
                                                && this.shortcut_input.chars().count() < 40
                                            {
                                                cx.stop_propagation();
                                                this.shortcut_input.push_str(ch);
                                                cx.notify();
                                            } else if (event.keystroke.modifiers.control
                                                || event.keystroke.modifiers.platform
                                                || event.keystroke.modifiers.alt)
                                                && !key.is_empty()
                                            {
                                                cx.stop_propagation();
                                                let mut parts: Vec<String> = Vec::new();
                                                if event.keystroke.modifiers.control
                                                    || event.keystroke.modifiers.platform
                                                {
                                                    parts.push("ctrl".to_owned());
                                                }
                                                if event.keystroke.modifiers.alt {
                                                    parts.push("alt".to_owned());
                                                }
                                                if event.keystroke.modifiers.shift {
                                                    parts.push("shift".to_owned());
                                                }
                                                parts.push(key.to_ascii_lowercase());
                                                this.shortcut_input = parts.join("+");
                                                cx.notify();
                                            }
                                        }
                                    }
                                },
                            )),
                        )
                        .child(
                            primary_button(format!("shortcut-save-{action_save}"), "Save")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(action) = this.shortcut_edit_action.clone() {
                                        let value = this.shortcut_input.trim().to_ascii_lowercase();
                                        if !value.is_empty() {
                                            this.send(ServiceCommand::SetShortcut {
                                                action,
                                                value,
                                            });
                                        }
                                    }
                                    this.shortcut_edit_action = None;
                                    this.shortcut_input.clear();
                                    this.shortcut_input_focused = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            ghost_button(format!("shortcut-cancel-{action}"), "Cancel").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.shortcut_edit_action = None;
                                    this.shortcut_input.clear();
                                    this.shortcut_input_focused = false;
                                    cx.notify();
                                }),
                            ),
                        ),
                );
            } else {
                row = row.child(
                    secondary_button(format!("shortcut-edit-{action_id}"), "Edit").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.shortcut_edit_action = Some(action_id.clone());
                            this.shortcut_input = current.clone();
                            this.shortcut_input_focused = true;
                            cx.notify();
                        }),
                    ),
                );
            }
            rows = rows.child(row);
        }

        rows = rows.child(
            div()
                .mt(px(8.0))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::text_primary()))
                .child("Fixed shortcuts"),
        );
        for (keys, action) in fixed {
            rows = rows.child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .py(px(4.0))
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .bg(rgb(theme::surface_raised()))
                            .border_1()
                            .border_color(rgb(theme::card_border()))
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::accent()))
                            .child(keys),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::text_secondary()))
                            .child(action),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::text_primary()))
                            .child("Keyboard shortcuts"),
                    )
                    .child(
                        ghost_button("shortcuts-close", "Close").on_click(cx.listener(
                            |this, _, _, cx| this.close_modal(cx),
                        )),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::text_muted()))
                    .child("Core navigation shortcuts are fixed. The shortcuts below are saved per profile and applied to the GPUI player/command palette."),
            )
            .child(rows)
    }
    fn render_settings_appearance(&self, cx: &mut Context<Self>) -> Div {
        let path = gpui_theme_config_path();
        let active = load_gpui_theme_config().unwrap_or_default();
        let preset_name = active
            .get("preset")
            .and_then(|v| v.as_str())
            .unwrap_or("SENZO Default")
            .to_owned();
        let json_preview =
            serde_json::to_string_pretty(&active).unwrap_or_else(|_| "{}".to_owned());
        let chrome_mode = window_chrome_mode();
        let chrome_label = if chrome_mode == "compact" {
            "Compact (restart required)".to_owned()
        } else {
            "System".to_owned()
        };
        let selected_token = self.theme_editor_token.clone();
        let selected_hex = self.theme_editor_hex.clone();
        let mut token_rows = div().flex().flex_col().gap(px(6.0));
        for token in theme_token_names() {
            let token_name = (*token).to_owned();
            let is_selected = token_name == selected_token;
            let value = theme_token_value(token);
            let swatch_hex = parse_hex_color(&value).unwrap_or(theme::accent());
            let token_name_click = token_name.clone();
            token_rows = token_rows.child(
                div()
                    .id(SharedString::from(format!("theme-token-{token_name}")))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(rgb(if is_selected {
                        theme::surface_raised()
                    } else {
                        theme::secondary_background()
                    }))
                    .border_1()
                    .border_color(rgb(if is_selected {
                        theme::accent()
                    } else {
                        theme::card_border()
                    }))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(theme::surface_raised())))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.blur_inputs();
                        this.theme_editor_token = token_name_click.clone();
                        this.theme_editor_hex = theme_token_value(&token_name_click);
                        this.theme_editor_focused = true;
                        window.focus(&this.theme_editor_focus, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(4.0))
                                    .bg(rgb(swatch_hex))
                                    .border_1()
                                    .border_color(rgb(theme::card_border())),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(theme::text_primary()))
                                    .child(token_name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::text_muted()))
                            .child(value),
                    ),
            );
        }

        panel()
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(div().flex().flex_col().gap(px(2.0))
                .child(div().text_size(px(16.0)).font_weight(FontWeight::BOLD).text_color(rgb(theme::text_primary())).child("Appearance"))
                .child(div().text_size(px(12.0)).text_color(rgb(theme::text_secondary())).child("Live theme presets, per-token color editor, and window chrome mode. Changes apply to the GPUI shell."))
            )
            .child(info_line("Active preset", preset_name))
            .child(info_line("Window chrome", chrome_label))
            .child(info_line("Theme config", path.display().to_string()))
            .child(div().flex().items_center().gap(px(8.0)).flex_wrap()
                .child(secondary_button("appearance-preset-default", "SENZO Default").on_click(cx.listener(|this, _, _, cx| {
                    let preset = gpui_theme_preset("SENZO Default");
                    match save_gpui_theme_config(&preset) { Ok(()) => { apply_gpui_theme_config(&preset); this.push_notice("Theme preset applied (SENZO Default).".to_owned()); } Err(e) => this.push_notice(format!("Could not save theme preset: {e}")), }
                    cx.notify();
                })))
                .child(secondary_button("appearance-preset-oled", "OLED Black").on_click(cx.listener(|this, _, _, cx| {
                    let preset = gpui_theme_preset("OLED Black");
                    match save_gpui_theme_config(&preset) { Ok(()) => { apply_gpui_theme_config(&preset); this.push_notice("Theme preset applied (OLED Black).".to_owned()); } Err(e) => this.push_notice(format!("Could not save theme preset: {e}")), }
                    cx.notify();
                })))
                .child(secondary_button("appearance-preset-slate", "Slate").on_click(cx.listener(|this, _, _, cx| {
                    let preset = gpui_theme_preset("Slate");
                    match save_gpui_theme_config(&preset) { Ok(()) => { apply_gpui_theme_config(&preset); this.push_notice("Theme preset applied (Slate).".to_owned()); } Err(e) => this.push_notice(format!("Could not save theme preset: {e}")), }
                    cx.notify();
                })))
            )
            .child(div().flex().items_center().gap(px(8.0)).flex_wrap()
                .child(secondary_button("appearance-chrome-system", "Window chrome: System").on_click(cx.listener(|this, _, _, cx| {
                    match set_window_chrome("system") { Ok(()) => this.push_notice("Window chrome set to System. Restart GPUI to apply.".to_owned()), Err(e) => this.push_notice(format!("Could not save window chrome: {e}")), }
                    cx.notify();
                })))
                .child(secondary_button("appearance-chrome-compact", "Window chrome: Compact").on_click(cx.listener(|this, _, _, cx| {
                    match set_window_chrome("compact") { Ok(()) => this.push_notice("Window chrome set to Compact. Restart GPUI to apply.".to_owned()), Err(e) => this.push_notice(format!("Could not save window chrome: {e}")), }
                    cx.notify();
                })))
            )
            .child(panel().p(px(14.0)).flex().flex_col().gap(px(10.0))
                .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(theme::text_primary())).child("Per-token color editor"))
                .child(div().text_size(px(11.0)).text_color(rgb(theme::text_muted())).child("Select a token, edit its hex value (#RRGGBB), then Apply. Applied values are saved to gpui-theme.json."))
                .child(info_line("Selected token", selected_token.clone()))
                .child(div().flex().items_center().gap(px(8.0)).flex_wrap()
                    .child(div().w(px(320.0)).child(
                        text_input_shell("theme-token-hex", &selected_hex, "#RRGGBB", self.theme_editor_focused, &self.theme_editor_focus)
                            .on_click(cx.listener(|this, _, window, cx| { this.blur_inputs(); this.theme_editor_focused = true; window.focus(&this.theme_editor_focus, cx); cx.notify(); }))
                            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| { this.handle_theme_editor_key(event, window, cx); }))
                    ))
                    .child(secondary_button("theme-token-apply", "Apply token").on_click(cx.listener(|this, _, _, cx| {
                        apply_theme_token_hex(&this.theme_editor_token, &this.theme_editor_hex);
                        match save_current_theme_config(&this.theme_editor_token, &this.theme_editor_hex) { Ok(()) => this.push_notice(format!("Applied token {}.", this.theme_editor_token)), Err(e) => this.push_notice(format!("Could not save token: {e}")), }
                        cx.notify();
                    })))
                    .child(secondary_button("theme-token-copy-current", "Load current").on_click(cx.listener(|this, _, _, cx| { this.theme_editor_hex = theme_token_value(&this.theme_editor_token); cx.notify(); })))
                )
                .child(token_rows)
            )
            .child(div().flex().items_center().gap(px(8.0)).flex_wrap()
                .child(secondary_button("appearance-export", "Export theme JSON").on_click(cx.listener(|this, _, _, cx| {
                    let cfg = load_gpui_theme_config().unwrap_or_else(|_| gpui_theme_preset("SENZO Default"));
                    let default_name = format!("senzo-gpui-theme-{}.json", chrono::Utc::now().format("%Y%m%d-%H%M%S"));
                    let Some(path) = rfd::FileDialog::new().set_title("Export GPUI theme JSON").set_file_name(&default_name).add_filter("JSON", &["json"]).save_file() else { return; };
                    match serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string()).and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string())) {
                        Ok(()) => this.push_notice(format!("Theme exported to {}.", path.display())),
                        Err(e) => this.push_notice(format!("Could not export theme: {e}")),
                    }
                    cx.notify();
                })))
                .child(secondary_button("appearance-import", "Import theme JSON").on_click(cx.listener(|this, _, _, cx| {
                    let Some(path) = rfd::FileDialog::new().set_title("Import GPUI theme JSON").add_filter("JSON", &["json"]).pick_file() else { return; };
                    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).map_err(|e| e.to_string())) {
                        Ok(value) => { match save_gpui_theme_config(&value) { Ok(()) => { apply_gpui_theme_config(&value); this.push_notice(format!("Theme imported and applied from {}.", path.display())); } Err(e) => this.push_notice(format!("Could not save imported theme: {e}")), } }
                        Err(e) => this.push_notice(format!("Could not import theme: {e}")),
                    }
                    cx.notify();
                })))
                .child(secondary_button("appearance-reset", "Reset theme").on_click(cx.listener(|this, _, _, cx| {
                    let path = gpui_theme_config_path();
                    match std::fs::remove_file(&path) {
                        Ok(()) => { theme::set_palette(theme::DARK); this.push_notice("Theme reset to SENZO default.".to_owned()); }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => { theme::set_palette(theme::DARK); this.push_notice("Theme is already default.".to_owned()); }
                        Err(e) => this.push_notice(format!("Could not reset theme: {e}")),
                    }
                    cx.notify();
                })))
                .child(secondary_button("appearance-open-config", "Open config folder").on_click(cx.listener(|this, _, _, cx| {
                    let dir = senzo_storage::paths::get().root();
                    let _ = std::fs::create_dir_all(&dir);
                    #[cfg(target_os = "windows")]
                    { let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn(); }
                    this.push_notice(format!("Config folder: {}", dir.display()));
                    cx.notify();
                })))
            )
            .child(div().w_full().p(px(12.0)).rounded(px(theme::RADIUS_CONTROL)).bg(rgb(theme::secondary_background())).border_1().border_color(rgb(theme::card_border()))
                .child(div().text_size(px(11.0)).text_color(rgb(theme::text_muted())).child("Current theme JSON"))
                .child(div().mt(px(6.0)).text_size(px(11.0)).text_color(rgb(theme::text_secondary())).child(json_preview))
            )
    }

    fn render_settings_about(&self, cx: &mut Context<Self>) -> Div {
        let version = if self.snapshot.settings.version.is_empty() {
            env!("CARGO_PKG_VERSION").to_owned()
        } else {
            self.snapshot.settings.version.clone()
        };
        panel()
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::text_primary()))
                    .child("SENZO for Windows - GPUI frontend"),
            )
            .child(info_line("Version", version))
            .child(info_line(
                "Active profile",
                format!(
                    "{} ({} local profile(s))",
                    self.snapshot.profile_name,
                    self.snapshot.settings.profiles.len().max(self.snapshot.profile_count)
                ),
            ))
            .child(info_line(
                "Shared data",
                "Uses the existing SENZO application-data directory and stremio.db schema. No second database is created.".to_owned(),
            ))
            .child(
                div()
                    .w_full()
                    .h(px(1.0))
                    .bg(gpui::rgba(theme::divider())),
            )
            .child(info_line("Logs", senzo_storage::paths::get().logs().display().to_string()))
            .child(info_line(
                "Crash report endpoint",
                crash_report_endpoint().unwrap_or_else(|| "Not configured (set SENZO_CRASH_REPORT_ENDPOINT)".to_owned()),
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(secondary_button("settings-open-logs", "Open logs folder").on_click(cx.listener(|this, _, _, cx| {
                        match open_logs_folder() {
                            Ok(()) => this.push_notice("Opened logs folder.".to_owned()),
                            Err(error) => this.push_notice(format!("Could not open logs folder: {error}")),
                        }
                        cx.notify();
                    })))
                    .child(secondary_button("settings-export-diagnostics", "Export diagnostics").on_click(cx.listener(|this, _, _, cx| {
                        match export_diagnostics_bundle() {
                            Ok(path) => this.push_notice(format!("Diagnostics exported to {path}")),
                            Err(error) => this.push_notice(format!("Could not export diagnostics: {error}")),
                        }
                        cx.notify();
                    })))
                    .child(secondary_button("settings-upload-diagnostics", "Upload diagnostics").on_click(cx.listener(|this, _, _, cx| {
                        let Some(endpoint) = crash_report_endpoint() else {
                            this.push_notice("Crash report endpoint is not configured (set SENZO_CRASH_REPORT_ENDPOINT).".to_owned());
                            cx.notify();
                            return;
                        };
                        this.push_notice("Uploading diagnostics...".to_owned());
                        cx.notify();
                        cx.spawn(async move |this, cx| {
                            let result = std::thread::spawn(move || upload_diagnostics_bundle(&endpoint))
                                .join()
                                .unwrap_or_else(|_| Err("diagnostics upload thread panicked".to_owned()));
                            let _ = this.update(cx, |app, cx| {
                                match result {
                                    Ok(msg) => app.push_notice(msg),
                                    Err(error) => app.push_notice(format!("Could not upload diagnostics: {error}")),
                                }
                                cx.notify();
                            });
                        })
                        .detach();
                    })))
                    .child(secondary_button("settings-export-backup", "Export backup").on_click(cx.listener(|this, _, _, cx| {
                        let backend = this.backend.clone();
                        std::thread::spawn(move || {
                            let Some(path) = rfd::FileDialog::new()
                                .add_filter("SENZO backup", &["senzo-backup"])
                                .set_file_name("senzo-backup.senzo-backup")
                                .save_file() else { return; };
                            if let Some(backend) = backend {
                                backend.send(ServiceCommand::ExportBackup {
                                    path: path.to_string_lossy().into_owned(),
                                    include_secrets: false,
                                    passphrase: None,
                                });
                            }
                        });
                        this.push_notice("Choose a backup destination...".to_owned());
                        cx.notify();
                    })))
                    .child(secondary_button("settings-restore-backup", "Restore backup").on_click(cx.listener(|this, _, _, cx| {
                        let backend = this.backend.clone();
                        std::thread::spawn(move || {
                            let Some(path) = rfd::FileDialog::new()
                                .add_filter("SENZO backup", &["senzo-backup"])
                                .pick_file() else { return; };
                            if let Some(backend) = backend {
                                backend.send(ServiceCommand::RestoreBackup {
                                    path: path.to_string_lossy().into_owned(),
                                    passphrase: None,
                                });
                            }
                        });
                        this.push_notice("Choose a backup to restore...".to_owned());
                        cx.notify();
                    })))
                    .child(secondary_button("settings-check-updates", if self.update_status.checking { "Checking..." } else { "Check for updates" }).on_click(cx.listener(|this, _, _, cx| {
                        this.check_for_updates(cx);
                    })))
                    .child(secondary_button("settings-open-releases", "Open releases page").on_click(cx.listener(|this, _, _, cx| {
                        let _ = std::process::Command::new("explorer")
                            .arg("https://github.com/Sensei002/senzo/releases/latest")
                            .spawn();
                        this.push_notice("Opened releases page.".to_owned());
                        cx.notify();
                    })))
                    .child(secondary_button("settings-restart-app", "Restart app").on_click(cx.listener(|_this, _, _, cx| {
                        restart_app();
                        cx.notify();
                    })))
            )
            .child({
                let status = if self.update_status.installing {
                    "Downloading and verifying update installer...".to_owned()
                } else if let Some(version) = self.update_status.available_version.as_ref() {
                    let size = self
                        .update_status
                        .download_size
                        .map(|b| format!(" ({:.1} MB)", b as f64 / (1024.0 * 1024.0)))
                        .unwrap_or_default();
                    format!(
                        "Update available: v{version}{size}. Current v{}.",
                        env!("CARGO_PKG_VERSION")
                    )
                } else if self.update_status.up_to_date {
                    format!("SENZO is up to date (v{}).", env!("CARGO_PKG_VERSION"))
                } else if let Some(error) = self.update_status.last_error.as_ref() {
                    format!("Update status: {error}")
                } else {
                    format!(
                        "Current version: v{}. No update check performed yet.",
                        env!("CARGO_PKG_VERSION")
                    )
                };
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_secondary()))
                    .child(status)
            })
            .children(self.update_status.available_version.clone().map(|version| {
                let label = if self.update_status.installing {
                    "Installing update...".to_owned()
                } else if self.update_status.can_install {
                    format!("Download and install v{version}")
                } else {
                    "Open release page for update".to_owned()
                };
                primary_button("settings-install-update", label).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.install_update(cx);
                    },
                ))
            }))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::text_primary()))
                    .child("Known limitations in this GPUI build"),
            )
            .child(bullet("Torrent/magnet/archive playback (including plugin torrent/info-hash streams) resolves through the configured streaming server when available. The native streaming-server/libtorrent stack is not bundled in this GPUI package, so those streams require a running/configured streaming server (Settings > General shows status/URL and can reload or set local default)."))
            .child(bullet("GPUI now manages plugin repositories/providers, Direct Sources, the persistent download queue, local media folders, command palette, onboarding, forwarded stremio deep links, profile PIN protection, local backup/restore/diagnostics export, and Discord Rich Presence toggle/activity sync."))
            .child(bullet("Native Win32 tray icon/menu (Show/Quit), taskbar thumbnail play/pause+progress button, and SMTC/media-key integration (souvlaki + keepawake) are wired. Manifest-based update check/download/install is wired (stages installer and launches on quit). A full hot Theme Studio/custom window chrome editor remains pending (M11). Crash-report upload is manual from Settings and also auto-attempted on next startup when a crash marker exists; uploads run only when SENZO_CRASH_REPORT_ENDPOINT is configured (no endpoint/default upload)."))
            .child(bullet("Embedded-player seek thumbnails are wired in code; physical Windows QA (HDR/DPI/device-loss/low-end perf/keyboard display scaling) remains pending (M10/M13)."))
    }
}

fn info_line(label: &str, value: String) -> Div {
    div()
        .w_full()
        .flex()
        .items_start()
        .gap(px(12.0))
        .child(
            div()
                .w(px(120.0))
                .flex_none()
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::text_muted()))
                .child(label.to_uppercase()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(12.0))
                .text_color(rgb(theme::text_secondary()))
                .child(value),
        )
}

fn bullet(text: &str) -> Div {
    div()
        .w_full()
        .flex()
        .items_start()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(theme::accent()))
                .child("•"),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(12.0))
                .text_color(rgb(theme::text_secondary()))
                .child(text.to_owned()),
        )
}

impl SenzoApp {
    pub(super) fn render_plugins(&mut self, cx: &mut Context<Self>) -> Div {
        let plugins = self.snapshot.plugins.clone();
        let direct = self.snapshot.direct_sources.clone();
        let mut content = div().w_full().flex().flex_col().gap(px(16.0)).pt(px(8.0));

        let enabled_provider_count = plugins
            .config
            .providers
            .iter()
            .filter(|p| p.enabled)
            .count();
        let total_provider_count = plugins.config.providers.len();
        let repo_count = plugins.config.repositories.len();

        // Title row (matches Slint PluginsPage)
        content = content.child(
            div()
                .w_full()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(30.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(theme::text_primary()))
                                .child("Plugins"),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(theme::text_muted()))
                                .child("Stream sources for every title. The SENZO source repository is built in and ready out of the box."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .pt(px(6.0))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if plugins.config.enabled { rgb(theme::success()) } else { rgb(theme::text_muted()) })
                                .child(if plugins.config.enabled { "PLUGINS ON" } else { "PLUGINS PAUSED" }),
                        )
                        .child(
                            secondary_button(
                                "plugins-master-toggle",
                                if plugins.config.enabled { "On" } else { "Off" },
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(ServiceCommand::PluginSetMaster(!this.snapshot.plugins.config.enabled));
                                cx.notify();
                            })),
                        ),
                ),
        );

        // Hero status card (matches Slint "Setting up your sources")
        let hero_title = if !plugins.config.enabled {
            "Plugins are paused"
        } else if total_provider_count == 0 {
            "Setting up your sources"
        } else {
            "You're ready to stream"
        };
        let hero_desc = if !plugins.config.enabled {
            "Turn plugins back on to search for stream sources again.".to_owned()
        } else if total_provider_count == 0 {
            "SENZO is loading its built-in source repository. This only takes a moment.".to_owned()
        } else {
            format!(
                "{enabled_provider_count} of {total_provider_count} sources are on. New sources start enabled automatically."
            )
        };
        let status_line = format!("{repo_count} repositories  ·  {enabled_provider_count} active");

        content = content.child(
            panel()
                .p(px(20.0))
                .flex()
                .items_center()
                .gap(px(16.0))
                .child(
                    div()
                        .w(px(56.0))
                        .h(px(56.0))
                        .rounded(px(14.0))
                        .bg(rgba(if plugins.config.enabled {
                            0x00d4aa33
                        } else {
                            0xffffff14
                        }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_none()
                        .child(
                            div()
                                .text_size(px(24.0))
                                .text_color(if plugins.config.enabled {
                                    rgb(theme::accent())
                                } else {
                                    rgb(theme::text_muted())
                                })
                                .child("⎇"),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(24.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(theme::text_primary()))
                                .child(hero_title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(theme::text_secondary()))
                                .child(hero_desc),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(theme::text_muted()))
                                .child(status_line),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(2.0))
                        .flex_none()
                        .child(
                            div()
                                .text_size(px(40.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if plugins.config.enabled {
                                    rgb(theme::accent())
                                } else {
                                    rgb(theme::text_muted())
                                })
                                .child(format!("{enabled_provider_count}")),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(theme::text_muted()))
                                .child("active sources"),
                        ),
                )
                .child(
                    primary_button(
                        "plugins-refresh-all",
                        if plugins.refreshing_all {
                            "Refreshing..."
                        } else {
                            "Refresh"
                        },
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(ServiceCommand::PluginRefreshAll);
                        cx.notify();
                    })),
                ),
        );

        // Action row
        content = content.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    secondary_button(
                        "plugins-manage-repos",
                        if self.plugin_repos_open {
                            "Hide repositories"
                        } else {
                            "Manage repositories"
                        },
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.plugin_repos_open = !this.plugin_repos_open;
                        cx.notify();
                    })),
                )
                .child(
                    secondary_button("plugins-add-repo-toggle", "Add repository").on_click(
                        cx.listener(|this, _, window, cx| {
                            this.plugin_repos_open = true;
                            this.plugin_repo_focused = true;
                            this.plugin_provider_search_focused = false;
                            this.plugin_settings_focused = false;
                            window.focus(&this.plugin_repo_focus, cx);
                            cx.notify();
                        }),
                    ),
                )
                .child(div().flex_1())
                .child(
                    secondary_button(
                        "plugins-group-toggle",
                        if plugins.config.group_by_repository {
                            "Grouped"
                        } else {
                            "Flat list"
                        },
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(ServiceCommand::PluginSetGrouped(
                            !this.snapshot.plugins.config.group_by_repository,
                        ));
                        cx.notify();
                    })),
                ),
        );

        // Add repository / manage repositories panel
        if self.plugin_repos_open {
            let repo_input = text_input_shell(
                "plugin-repository-url",
                &self.plugin_repo_input,
                "https://raw.githubusercontent.com/owner/repo/main/manifest.json",
                self.plugin_repo_focused,
                &self.plugin_repo_focus,
            )
            .flex_1()
            .min_w(px(220.0))
            .on_click(cx.listener(|this, _, window, cx| {
                this.plugin_repo_focused = true;
                this.plugin_provider_search_focused = false;
                this.plugin_settings_focused = false;
                window.focus(&this.plugin_repo_focus, cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                match key {
                    "backspace" => {
                        cx.stop_propagation();
                        this.plugin_repo_input.pop();
                        cx.notify();
                    }
                    "escape" => {
                        cx.stop_propagation();
                        this.plugin_repo_input.clear();
                        this.plugin_repo_focused = false;
                        cx.notify();
                    }
                    "enter" => {
                        cx.stop_propagation();
                        let url = this.plugin_repo_input.trim().to_owned();
                        if !url.is_empty() {
                            this.send(ServiceCommand::PluginAddRepository(url));
                            this.plugin_repo_input.clear();
                        }
                        cx.notify();
                    }
                    "space" => {
                        cx.stop_propagation();
                        this.plugin_repo_input.push(' ');
                        cx.notify();
                    }
                    _ => {
                        if let Some(text) = &event.keystroke.key_char {
                            if !event.keystroke.modifiers.control
                                && !event.keystroke.modifiers.platform
                                && !event.keystroke.modifiers.alt
                            {
                                cx.stop_propagation();
                                this.plugin_repo_input.push_str(text);
                                cx.notify();
                            }
                        }
                    }
                }
            }));

            let mut repo_panel = panel()
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme::text_primary()))
                                        .child("Repositories"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(rgb(theme::text_muted()))
                                        .child("A repository is a manifest of providers. Add one only if you trust its publisher."),
                                ),
                        )
                        .child(
                            secondary_button("plugins-repos-close", "Close").on_click(cx.listener(|this, _, _, cx| {
                                this.plugin_repos_open = false;
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(repo_input)
                        .child(primary_button("plugins-add-repo", "Install").on_click(cx.listener(|this, _, _, cx| {
                            let url = this.plugin_repo_input.trim().to_owned();
                            if !url.is_empty() {
                                this.send(ServiceCommand::PluginAddRepository(url));
                                this.plugin_repo_input.clear();
                            }
                            cx.notify();
                        }))),
                );

            if plugins.config.repositories.is_empty() {
                repo_panel = repo_panel.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(theme::text_muted()))
                        .child("No repositories installed. SENZO ships with its own source repository; add another only if you want more sources."),
                );
            }

            content = content.child(repo_panel);
        }

        if let Some(error) = plugins.error.as_deref() {
            content = content.child(state_panel("Plugin action failed", error, theme::danger()));
        } else if !plugins.message.is_empty() {
            content = content.child(state_panel(
                "Plugin status",
                &plugins.message,
                theme::text_secondary(),
            ));
        }

        content = content.child(section_heading(
            "Repositories",
            &format!("{} installed", plugins.config.repositories.len()),
        ));
        for (index, repository) in plugins.config.repositories.iter().enumerate() {
            let url = repository.manifest_url.clone();
            let toggle_url = url.clone();
            let refresh_url = url.clone();
            let refresh_url_busy = url.clone();
            let remove_url = url.clone();
            let enable_all_url = url.clone();
            let disable_all_url = url.clone();
            let repository_enabled = repository.enabled;
            let provider_count = plugins
                .config
                .providers
                .iter()
                .filter(|provider| provider.repository_url == url)
                .count();
            let enabled_count = plugins
                .config
                .providers
                .iter()
                .filter(|provider| provider.repository_url == url && provider.enabled)
                .count();
            let status = plugins
                .repository_status
                .iter()
                .find(|(key, _)| key == &url)
                .map(|(_, status)| status.clone())
                .unwrap_or_default();
            let is_refreshing = status.busy;
            content = content.child(
                panel()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(220.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(theme::text_primary()))
                                            .child(repository.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(rgb(theme::text_muted()))
                                            .child(format!(
                                                "{} · {}/{} provider(s) enabled",
                                                repository.version, enabled_count, provider_count
                                            )),
                                    ),
                            )
                            .child(
                                div().flex().flex_wrap().gap(px(8.0)).child(
                                    secondary_button(
                                        format!("plugin-repo-toggle-{index}"),
                                        if repository.enabled {
                                            "Repo enabled"
                                        } else {
                                            "Repo disabled"
                                        },
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.send(ServiceCommand::PluginSetRepositoryEnabled {
                                                url: toggle_url.clone(),
                                                enabled: !repository_enabled,
                                            });
                                            cx.notify();
                                        },
                                    )),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(theme::text_muted()))
                            .child(repository.manifest_url.clone()),
                    )
                    .child(if status.message.is_empty() {
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(theme::text_muted()))
                            .child("Not refreshed in this session")
                    } else {
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(if status.error {
                                theme::danger()
                            } else {
                                theme::success()
                            }))
                            .child(status.message)
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(
                                secondary_button(
                                    format!("plugin-repo-refresh-{index}"),
                                    if is_refreshing {
                                        "Refreshing..."
                                    } else {
                                        "Refresh"
                                    },
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let busy = this
                                            .snapshot
                                            .plugins
                                            .repository_status
                                            .iter()
                                            .find(|(key, _)| key == &refresh_url_busy)
                                            .is_some_and(|(_, status)| status.busy);
                                        if busy {
                                            return;
                                        }
                                        this.send(ServiceCommand::PluginRefreshRepository(
                                            refresh_url.clone(),
                                        ));
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                secondary_button(
                                    format!("plugin-repo-enable-all-{index}"),
                                    "Enable all",
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(
                                            ServiceCommand::PluginSetRepositoryProvidersEnabled {
                                                url: enable_all_url.clone(),
                                                enabled: true,
                                            },
                                        );
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                secondary_button(
                                    format!("plugin-repo-disable-all-{index}"),
                                    "Disable all",
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(
                                            ServiceCommand::PluginSetRepositoryProvidersEnabled {
                                                url: disable_all_url.clone(),
                                                enabled: false,
                                            },
                                        );
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                secondary_button(format!("plugin-repo-remove-{index}"), "Remove")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.send(ServiceCommand::PluginRemoveRepository(
                                            remove_url.clone(),
                                        ));
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }

        let search_input = text_input_shell(
            "plugin-provider-search",
            &self.plugin_provider_search,
            "Search providers by name or description",
            self.plugin_provider_search_focused,
            &self.plugin_provider_search_focus,
        )
        .flex_1()
        .min_w(px(220.0))
        .on_click(cx.listener(|this, _, window, cx| {
            this.plugin_provider_search_focused = true;
            this.plugin_repo_focused = false;
            this.plugin_settings_focused = false;
            window.focus(&this.plugin_provider_search_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            match event.keystroke.key.as_str() {
                "backspace" => {
                    cx.stop_propagation();
                    this.plugin_provider_search.pop();
                    cx.notify();
                }
                "escape" => {
                    cx.stop_propagation();
                    this.plugin_provider_search.clear();
                    this.plugin_provider_search_focused = false;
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
                        this.plugin_provider_search.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }));

        let type_options = ["all", "movie", "series", "anime", "tv"];
        let enabled_options = ["all", "enabled", "disabled"];
        let mut repo_options = vec!["all".to_owned()];
        for repo in &plugins.config.repositories {
            repo_options.push(repo.manifest_url.clone());
        }
        if !repo_options.iter().any(|v| v == &self.plugin_filter_repo) {
            self.plugin_filter_repo = "all".to_owned();
        }

        let mut filter_row = div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .items_center()
            .child(search_input);
        for opt in type_options {
            let selected = self.plugin_filter_type == opt;
            let value = opt.to_owned();
            filter_row = filter_row.child(
                secondary_button(
                    format!("plugin-filter-type-{opt}"),
                    if opt == "all" { "All types" } else { opt },
                )
                .when(selected, |d| {
                    d.bg(rgb(theme::accent())).text_color(rgb(0x041216))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.plugin_filter_type = value.clone();
                    cx.notify();
                })),
            );
        }
        for opt in enabled_options {
            let selected = self.plugin_filter_enabled == opt;
            let value = opt.to_owned();
            let label = match opt {
                "all" => "All states",
                "enabled" => "Enabled only",
                "disabled" => "Disabled only",
                _ => opt,
            };
            filter_row = filter_row.child(
                secondary_button(format!("plugin-filter-enabled-{opt}"), label)
                    .when(selected, |d| {
                        d.bg(rgb(theme::accent())).text_color(rgb(0x041216))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.plugin_filter_enabled = value.clone();
                        cx.notify();
                    })),
            );
        }
        for (repo_index, opt) in repo_options.iter().enumerate() {
            let selected = &self.plugin_filter_repo == opt;
            let value = opt.clone();
            let label = if opt == "all" {
                "All repos".to_owned()
            } else {
                plugins
                    .config
                    .repositories
                    .iter()
                    .find(|r| &r.manifest_url == opt)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| opt.clone())
            };
            filter_row = filter_row.child(
                secondary_button(format!("plugin-filter-repo-{repo_index}"), label)
                    .when(selected, |d| {
                        d.bg(rgb(theme::accent())).text_color(rgb(0x041216))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.plugin_filter_repo = value.clone();
                        cx.notify();
                    })),
            );
        }

        content = content.child(
            panel()
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(theme::text_muted()))
                        .child("Provider filters"),
                )
                .child(filter_row),
        );

        let query = self.plugin_provider_search.trim().to_lowercase();
        let mut provider_indices = (0..plugins.config.providers.len()).collect::<Vec<_>>();
        provider_indices.retain(|index| {
            let provider = &plugins.config.providers[*index];
            if self.plugin_filter_enabled == "enabled" && !provider.enabled {
                return false;
            }
            if self.plugin_filter_enabled == "disabled" && provider.enabled {
                return false;
            }
            if self.plugin_filter_type != "all"
                && !provider
                    .supported_types
                    .iter()
                    .any(|t| t.eq_ignore_ascii_case(&self.plugin_filter_type))
            {
                return false;
            }
            if self.plugin_filter_repo != "all"
                && provider.repository_url != self.plugin_filter_repo
            {
                return false;
            }
            if !query.is_empty() {
                let hay = format!(
                    "{} {} {} {} {}",
                    provider.name,
                    provider.description,
                    provider.repository_url,
                    provider.supported_types.join(" "),
                    provider.languages.join(" ")
                )
                .to_lowercase();
                if !hay.contains(&query) {
                    return false;
                }
            }
            true
        });
        if plugins.config.group_by_repository {
            provider_indices.sort_by_key(|index| {
                plugins
                    .config
                    .repositories
                    .iter()
                    .position(|repository| {
                        repository.manifest_url == plugins.config.providers[*index].repository_url
                    })
                    .unwrap_or(usize::MAX)
            });
        }

        let filtered_enabled = provider_indices
            .iter()
            .filter(|index| plugins.config.providers[**index].enabled)
            .count();
        content = content.child(section_heading(
            "Providers",
            &format!(
                "{} shown · {} enabled / {} total",
                provider_indices.len(),
                filtered_enabled,
                total_provider_count
            ),
        ));
        if plugins.config.providers.is_empty() {
            content = content.child(state_panel(
                "No plugin providers loaded",
                "Refresh the built-in SENZO repository or add a compatible Nuvio/CloudStream repository. Providers stay inactive until you enable them.",
                theme::text_secondary(),
            ));
        } else if provider_indices.is_empty() {
            content = content.child(state_panel(
                "No providers match the current filters",
                "Clear the search or filter selections to see more providers.",
                theme::text_secondary(),
            ));
        }

        let mut active_provider_repository: Option<String> = None;
        for index in provider_indices {
            let provider = &plugins.config.providers[index];
            if plugins.config.group_by_repository
                && active_provider_repository.as_deref() != Some(provider.repository_url.as_str())
            {
                active_provider_repository = Some(provider.repository_url.clone());
                let repository_name = plugins
                    .config
                    .repositories
                    .iter()
                    .find(|repository| repository.manifest_url == provider.repository_url)
                    .map(|repository| repository.name.clone())
                    .unwrap_or_else(|| provider.repository_url.clone());
                let count = plugins
                    .config
                    .providers
                    .iter()
                    .filter(|item| item.repository_url == provider.repository_url)
                    .count();
                let enabled_in_repo = plugins
                    .config
                    .providers
                    .iter()
                    .filter(|item| item.repository_url == provider.repository_url && item.enabled)
                    .count();
                content = content.child(section_heading(
                    &repository_name,
                    &format!("{enabled_in_repo}/{count} enabled"),
                ));
            }
            let key = provider.key.clone();
            let toggle_key = key.clone();
            let test_key = key.clone();
            let settings_key = key.clone();
            let provider_settings = provider.settings.clone();
            let enabled = provider.enabled;
            let status = plugins
                .provider_status
                .iter()
                .find(|(item, _)| item == &key)
                .map(|(_, status)| status.clone())
                .unwrap_or_default();
            content = content.child(
                panel()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(220.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(theme::text_primary()))
                                            .child(provider.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(rgb(theme::text_muted()))
                                            .child(provider.description.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(8.0))
                                    .child(
                                        secondary_button(
                                            format!("plugin-provider-toggle-{index}"),
                                            if enabled { "Enabled" } else { "Enable" },
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.send(
                                                    ServiceCommand::PluginSetProviderEnabled {
                                                        key: toggle_key.clone(),
                                                        enabled: !enabled,
                                                    },
                                                );
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .child({
                                        let is_testing = status.busy;
                                        secondary_button(
                                            format!("plugin-provider-test-{index}"),
                                            if is_testing {
                                                "Testing..."
                                            } else {
                                                "Test script"
                                            },
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                let busy = this
                                                    .snapshot
                                                    .plugins
                                                    .provider_status
                                                    .iter()
                                                    .find(|(item, _)| item == &test_key)
                                                    .is_some_and(|(_, item_status)| {
                                                        item_status.busy
                                                    });
                                                if busy {
                                                    return;
                                                }
                                                this.send(ServiceCommand::PluginTestProvider(
                                                    test_key.clone(),
                                                ));
                                                cx.notify();
                                            }),
                                        )
                                    })
                                    .when(provider.has_settings, |row| {
                                        row.child(
                                            secondary_button(
                                                format!("plugin-provider-settings-edit-{index}"),
                                                "Settings",
                                            )
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    this.plugin_settings_key =
                                                        Some(settings_key.clone());
                                                    this.plugin_settings_input =
                                                        provider_settings.clone();
                                                    this.plugin_settings_focused = true;
                                                    this.plugin_repo_focused = false;
                                                    this.plugin_provider_search_focused = false;
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(theme::text_muted()))
                            .child(format!(
                                "{} · {} · {}",
                                provider.supported_types.join(", "),
                                if provider.languages.is_empty() {
                                    "languages unspecified".to_owned()
                                } else {
                                    provider.languages.join(", ")
                                },
                                if provider.formats.is_empty() {
                                    "formats unspecified".to_owned()
                                } else {
                                    provider.formats.join(", ")
                                }
                            )),
                    )
                    .child(if status.message.is_empty() {
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(theme::text_muted()))
                            .child("Not tested")
                    } else {
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(if status.error {
                                theme::danger()
                            } else {
                                theme::success()
                            }))
                            .child(status.message)
                    })
                    .child(
                        if provider.has_settings
                            && self.plugin_settings_key.as_deref() == Some(provider.key.as_str())
                        {
                            let settings_input = text_input_shell(
                                format!("plugin-provider-settings-{index}"),
                                &self.plugin_settings_input,
                                "Provider settings as a JSON object, e.g. {\"apiKey\":\"...\"}",
                                self.plugin_settings_focused,
                                &self.plugin_settings_focus,
                            )
                            .flex_1()
                            .min_w(px(220.0))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.plugin_settings_focused = true;
                                this.plugin_provider_search_focused = false;
                                this.plugin_repo_focused = false;
                                window.focus(&this.plugin_settings_focus, cx);
                                cx.notify();
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                match event.keystroke.key.as_str() {
                                    "backspace" => {
                                        cx.stop_propagation();
                                        this.plugin_settings_input.pop();
                                        cx.notify();
                                    }
                                    "escape" => {
                                        cx.stop_propagation();
                                        this.plugin_settings_key = None;
                                        this.plugin_settings_focused = false;
                                        cx.notify();
                                    }
                                    "enter" => {
                                        cx.stop_propagation();
                                        if let Some(key) = this.plugin_settings_key.clone() {
                                            this.send(ServiceCommand::PluginSetProviderSettings {
                                                key,
                                                json: this.plugin_settings_input.clone(),
                                            });
                                            this.plugin_settings_key = None;
                                            this.plugin_settings_focused = false;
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
                                            this.plugin_settings_input.push_str(ch);
                                            cx.notify();
                                        }
                                    }
                                }
                            }));
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(settings_input)
                                .child(
                                    primary_button(
                                        format!("plugin-provider-settings-save-{index}"),
                                        "Save",
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            if let Some(key) = this.plugin_settings_key.clone() {
                                                this.send(
                                                    ServiceCommand::PluginSetProviderSettings {
                                                        key,
                                                        json: this.plugin_settings_input.clone(),
                                                    },
                                                );
                                                this.plugin_settings_key = None;
                                                this.plugin_settings_focused = false;
                                            }
                                            cx.notify();
                                        },
                                    )),
                                )
                        } else {
                            div()
                        },
                    ),
            );
        }

        content = content.child(section_heading(
            "Direct Sources",
            if direct.config.enabled {
                "ENABLED"
            } else {
                "DISABLED"
            },
        ));
        content = content.child(
            div().w_full().flex().items_center().justify_between().gap(px(12.0))
                .child(div().flex_1().text_size(px(11.0)).text_color(rgb(theme::text_muted())).child("Independent authorized providers. These do not install Stremio add-ons or execute remote scripts."))
                .child(secondary_button("direct-master-toggle", if direct.config.enabled { "Disable" } else { "Enable" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(ServiceCommand::DirectSetMaster(!this.snapshot.direct_sources.config.enabled));
                        cx.notify();
                    })))
        );
        if let Some(error) = direct.status.error.as_deref() {
            content = content.child(state_panel("Direct Sources error", error, theme::danger()));
        } else {
            content = content.child(state_panel(
                "Direct Sources status",
                &direct.status.message,
                theme::text_secondary(),
            ));
        }
        content = content.child(section_heading(
            "Built-in providers",
            "Open-license sources only",
        ));
        for definition in crate::direct_sources::types::builtin_definitions() {
            let id = definition.id.to_owned();
            let toggle_id = id.clone();
            let validate_id = id.clone();
            let enabled = direct.config.builtin_enabled(definition.id);
            let health = direct
                .health
                .iter()
                .find(|(key, _)| key == &id)
                .map(|(_, health)| health.status.clone())
                .unwrap_or_else(|| "Not checked".to_owned());
            content = content.child(
                panel()
                    .p(px(12.0))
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
                                    .child(definition.name),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(definition.description),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(health),
                            ),
                    )
                    .child(
                        secondary_button(
                            format!("direct-builtin-toggle-{id}"),
                            if enabled { "Enabled" } else { "Enable" },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::DirectToggleProvider {
                                id: toggle_id.clone(),
                                enabled: !enabled,
                            });
                            cx.notify();
                        })),
                    )
                    .child(
                        secondary_button(format!("direct-builtin-validate-{id}"), "Check")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send(ServiceCommand::DirectValidate(validate_id.clone()));
                                cx.notify();
                            })),
                    ),
            );
        }

        content = content.child(section_heading("Add a custom source", "M3U or JSON feed"));
        let name_input = text_input_shell(
            "direct-source-name",
            &self.direct_source_name_input,
            "Source name",
            self.direct_source_name_focused,
            &self.direct_source_name_focus,
        )
        .flex_1()
        .on_click(cx.listener(|this, _, window, cx| {
            this.direct_source_name_focused = true;
            window.focus(&this.direct_source_name_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            match event.keystroke.key.as_str() {
                "backspace" => {
                    cx.stop_propagation();
                    this.direct_source_name_input.pop();
                    cx.notify();
                }
                "escape" => {
                    cx.stop_propagation();
                    this.direct_source_name_input.clear();
                    this.direct_source_name_focused = false;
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
                        this.direct_source_name_input.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }));
        let url_input = text_input_shell(
            "direct-source-url",
            &self.direct_source_url_input,
            "https://example.com/playlist.m3u",
            self.direct_source_url_focused,
            &self.direct_source_url_focus,
        )
        .flex_1()
        .on_click(cx.listener(|this, _, window, cx| {
            this.direct_source_url_focused = true;
            window.focus(&this.direct_source_url_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            match event.keystroke.key.as_str() {
                "backspace" => {
                    cx.stop_propagation();
                    this.direct_source_url_input.pop();
                    cx.notify();
                }
                "escape" => {
                    cx.stop_propagation();
                    this.direct_source_url_input.clear();
                    this.direct_source_url_focused = false;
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
                        this.direct_source_url_input.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }));
        content = content.child(
            panel()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(name_input)
                .child(url_input)
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            chip(
                                "direct-kind-m3u",
                                "M3U playlist",
                                self.direct_source_kind
                                    == crate::direct_sources::types::CustomSourceKind::M3u,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.direct_source_kind =
                                    crate::direct_sources::types::CustomSourceKind::M3u;
                                cx.notify();
                            })),
                        )
                        .child(
                            chip(
                                "direct-kind-json",
                                "JSON feed",
                                self.direct_source_kind
                                    == crate::direct_sources::types::CustomSourceKind::JsonFeed,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.direct_source_kind =
                                    crate::direct_sources::types::CustomSourceKind::JsonFeed;
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    primary_button("direct-source-save", "Save custom source").on_click(
                        cx.listener(|this, _, _, cx| {
                            let name = this.direct_source_name_input.trim().to_owned();
                            let url = this.direct_source_url_input.trim().to_owned();
                            if !name.is_empty() && !url.is_empty() {
                                this.send(ServiceCommand::DirectSaveCustom {
                                    id: this.direct_source_edit_id.clone(),
                                    name,
                                    url,
                                    kind: this.direct_source_kind,
                                    content_types: vec!["movie".to_owned(), "series".to_owned()],
                                    formats: if this.direct_source_kind
                                        == crate::direct_sources::types::CustomSourceKind::M3u
                                    {
                                        vec!["m3u8".to_owned(), "mp4".to_owned()]
                                    } else {
                                        vec![
                                            "m3u8".to_owned(),
                                            "mpd".to_owned(),
                                            "mp4".to_owned(),
                                            "mkv".to_owned(),
                                            "webm".to_owned(),
                                        ]
                                    },
                                    enabled: true,
                                });
                                this.direct_source_name_input.clear();
                                this.direct_source_url_input.clear();
                                this.direct_source_edit_id = None;
                            }
                            cx.notify();
                        }),
                    ),
                ),
        );

        content = content.child(section_heading(
            "My custom sources",
            &format!("{} saved", direct.config.custom.len()),
        ));
        for (index, source) in direct.config.custom.iter().enumerate() {
            let id = source.id.clone();
            let toggle_id = id.clone();
            let edit_id = id.clone();
            let validate_id = id.clone();
            let remove_id = id.clone();
            let enabled = source.enabled;
            let status = direct
                .health
                .iter()
                .find(|(key, _)| key == &id)
                .map(|(_, health)| health.status.clone())
                .unwrap_or_else(|| "Not checked".to_owned());
            content = content.child(
                panel()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .child(
                        div()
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
                                            .child(source.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(rgb(theme::text_muted()))
                                            .child(format!(
                                                "{} · {}",
                                                source.kind.label(),
                                                source.url
                                            )),
                                    ),
                            )
                            .child(
                                secondary_button(
                                    format!("direct-custom-toggle-{index}"),
                                    if enabled { "Enabled" } else { "Enable" },
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(ServiceCommand::DirectToggleProvider {
                                            id: toggle_id.clone(),
                                            enabled: !enabled,
                                        });
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(theme::text_muted()))
                            .child(status),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                secondary_button(format!("direct-custom-edit-{index}"), "Edit")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(source) = this
                                            .snapshot
                                            .direct_sources
                                            .config
                                            .custom
                                            .iter()
                                            .find(|source| source.id == edit_id)
                                        {
                                            this.direct_source_edit_id = Some(source.id.clone());
                                            this.direct_source_name_input = source.name.clone();
                                            this.direct_source_url_input = source.url.clone();
                                            this.direct_source_kind = source.kind;
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                secondary_button(
                                    format!("direct-custom-check-{index}"),
                                    "Validate",
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(ServiceCommand::DirectValidate(
                                            validate_id.clone(),
                                        ));
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                danger_button(format!("direct-custom-remove-{index}"), "Remove")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.send(ServiceCommand::DirectRemoveCustom(
                                            remove_id.clone(),
                                        ));
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }

        content = content.child(section_heading(
            "Discover a provider",
            "Domain-restricted · robots.txt aware",
        ));
        let discovery_input = text_input_shell(
            "direct-discovery-domain",
            &self.direct_discover_input,
            "example.com",
            self.direct_discover_focused,
            &self.direct_discover_focus,
        )
        .flex_1()
        .on_click(cx.listener(|this, _, window, cx| {
            this.direct_discover_focused = true;
            window.focus(&this.direct_discover_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            match event.keystroke.key.as_str() {
                "backspace" => {
                    cx.stop_propagation();
                    this.direct_discover_input.pop();
                    cx.notify();
                }
                "escape" => {
                    cx.stop_propagation();
                    this.direct_discover_input.clear();
                    this.direct_discover_focused = false;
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
                        this.direct_discover_input.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }));
        content = content.child(
            div()
                .w_full()
                .flex()
                .gap(px(8.0))
                .child(discovery_input)
                .child(
                    secondary_button("direct-discover", "Discover").on_click(cx.listener(
                        |this, _, _, cx| {
                            let domain = this.direct_discover_input.trim().to_owned();
                            if !domain.is_empty() {
                                this.send(ServiceCommand::DirectDiscover(domain));
                            }
                            cx.notify();
                        },
                    )),
                ),
        );
        for (index, candidate) in direct.discoveries.iter().enumerate() {
            let id = candidate.id.clone();
            let can_add = candidate.kind.is_some();
            content = content.child(
                panel()
                    .p(px(12.0))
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
                                    .child(candidate.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(format!("{} · {}", candidate.method, candidate.status)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(candidate.required_config.clone()),
                            ),
                    )
                    .child(if can_add {
                        primary_button(format!("direct-discovery-add-{index}"), "Add").on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.send(ServiceCommand::DirectAddDiscovery(id.clone()));
                                cx.notify();
                            }),
                        )
                    } else {
                        secondary_button(
                            format!("direct-discovery-unsupported-{index}"),
                            "Unsupported",
                        )
                        .opacity(0.45)
                    }),
            );
        }

        content
    }

    pub(super) fn render_downloads(&mut self, cx: &mut Context<Self>) -> Div {
        let downloads = self.snapshot.downloads.clone();
        let mut content = div().w_full().flex().flex_col().gap(px(18.0));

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
                                .child("Download queue"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(theme::text_muted()))
                                .child(format!(
                                    "{} saved job(s) · active profile",
                                    downloads.jobs.len()
                                )),
                        ),
                )
                .child(
                    secondary_button("downloads-refresh", "Refresh").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.send(ServiceCommand::DownloadsReload);
                            cx.notify();
                        },
                    )),
                ),
        );

        let bandwidth_limit = self.snapshot.settings.app.download_bandwidth_limit_bps;
        let bandwidth_options: [(&str, u64); 5] = [
            ("Unlimited", 0),
            ("1 MB/s", 1024 * 1024),
            ("2 MB/s", 2 * 1024 * 1024),
            ("5 MB/s", 5 * 1024 * 1024),
            ("10 MB/s", 10 * 1024 * 1024),
        ];
        let mut bandwidth_chips = div().flex().flex_wrap().items_center().gap(px(6.0));
        for (index, (label, bps)) in bandwidth_options.into_iter().enumerate() {
            let limit = bps;
            bandwidth_chips = bandwidth_chips.child(
                chip(
                    format!("download-bandwidth-{index}"),
                    label,
                    bandwidth_limit == bps,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(ServiceCommand::SetDownloadBandwidthLimit {
                        bytes_per_second: limit,
                    });
                    cx.notify();
                })),
            );
        }
        content = content.child(
            panel()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::text_primary()))
                        .child("Bandwidth limit"),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(rgb(theme::text_muted()))
                        .child(
                            "Caps all active transfers; applies immediately and persists across restarts.",
                        ),
                )
                .child(bandwidth_chips),
        );

        if let Some(error) = downloads.error.as_deref() {
            content = content.child(state_panel("Downloads unavailable", error, theme::danger()));
        } else if downloads.jobs.is_empty() {
            content = content.child(state_panel(
                "No downloads yet",
                "Use Download on a direct HTTP stream to keep a copy available offline. Queue state is persisted per profile.",
                theme::text_secondary(),
            ));
        }
        for (index, job) in downloads.jobs.iter().enumerate() {
            let id = job.id.clone();
            let mut actions = div().flex().items_center().gap(px(6.0)).flex_wrap();
            if job.can_play {
                let play_id = id.clone();
                actions = actions.child(
                    primary_button(format!("download-play-{index}"), "Play").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.send(ServiceCommand::DownloadPlay(play_id.clone()));
                            this.navigate(crate::app::Route::Player, cx);
                            cx.notify();
                        },
                    )),
                );
            }
            if job.can_pause {
                let pause_id = id.clone();
                actions = actions.child(
                    secondary_button(format!("download-pause-{index}"), "Pause").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::DownloadPause(pause_id.clone()));
                            cx.notify();
                        }),
                    ),
                );
            }
            if job.can_resume {
                let resume_id = id.clone();
                let retry = job.status.starts_with("Failed") || job.status == "Cancelled";
                let action_id = if retry {
                    format!("download-retry-{index}")
                } else {
                    format!("download-resume-{index}")
                };
                actions = actions.child(
                    secondary_button(action_id, if retry { "Retry" } else { "Resume" }).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::DownloadResume(resume_id.clone()));
                            cx.notify();
                        }),
                    ),
                );
            }
            if job.can_cancel {
                let cancel_id = id.clone();
                actions = actions.child(
                    secondary_button(format!("download-cancel-{index}"), "Cancel").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::DownloadCancel(cancel_id.clone()));
                            cx.notify();
                        }),
                    ),
                );
            }
            if job.can_delete {
                let delete_id = id.clone();
                actions = actions.child(
                    danger_button(format!("download-delete-{index}"), "Delete").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::DownloadDelete(delete_id.clone()));
                            cx.notify();
                        }),
                    ),
                );
            }
            let bytes = match job.bytes_total {
                Some(total) if total > 0 => format!(
                    "{} / {}",
                    crate::downloads::format_bytes(job.bytes_downloaded),
                    crate::downloads::format_bytes(total)
                ),
                _ => crate::downloads::format_bytes(job.bytes_downloaded),
            };
            let progress = job.progress.clamp(0.0, 1.0);
            let status_color = if job.status.starts_with("Failed") {
                theme::danger()
            } else if job.status == "Completed" {
                theme::success()
            } else {
                theme::accent()
            };
            content = content.child(
                panel()
                    .p(px(13.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(theme::text_primary()))
                                            .child(job.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(rgb(theme::text_muted()))
                                            .child(format!(
                                                "{} · {}",
                                                job.filename, job.destination
                                            )),
                                    ),
                            )
                            .child(badge(job.status.clone(), status_color)),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded_full()
                            .bg(rgb(theme::card_border()))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(progress))
                                    .rounded_full()
                                    .bg(rgb(status_color)),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(bytes),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(format!(
                                        "{:.0}% · {}/s",
                                        progress * 100.0,
                                        crate::downloads::format_bytes(job.bytes_per_second)
                                    )),
                            ),
                    )
                    .child(actions),
            );
        }

        content
    }
}

fn gpui_theme_config_path() -> std::path::PathBuf {
    senzo_storage::paths::get().root().join("gpui-theme.json")
}

fn load_gpui_theme_config() -> Result<serde_json::Value, String> {
    let path = gpui_theme_config_path();
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn save_gpui_theme_config(value: &serde_json::Value) -> Result<(), String> {
    let path = gpui_theme_config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

fn parse_hex_color(value: &str) -> Option<u32> {
    let hex = value.trim().trim_start_matches('#');
    match hex.len() {
        6 => u32::from_str_radix(hex, 16).ok(),
        8 => u32::from_str_radix(hex, 16).ok(),
        _ => None,
    }
}

fn apply_gpui_theme_config(value: &serde_json::Value) {
    let preset = value.get("preset").and_then(|v| v.as_str()).unwrap_or("");
    let mut palette = match preset {
        "OLED Black" => theme::AMOLED,
        "Slate" => theme::ThemePalette {
            background: 0x0B1016,
            secondary_background: 0x121924,
            card_background: 0x151D2A,
            card_border: 0x2A3445,
            surface_raised: 0x1A2230,
            text_primary: 0xEAF0F8,
            text_secondary: 0xA8B4C7,
            text_muted: 0x7E8A9C,
            accent: 0x7DD3FC,
            accent_hover: 0x38BDF8,
            accent_contrast: 0x071018,
            focus_ring: 0xBEE9FF,
            ..theme::DARK
        },
        "SENZO Default" | "" => theme::DARK,
        _ => theme::DARK,
    };
    if let Some(v) = value
        .get("background")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.background = v;
    }
    if let Some(v) = value
        .get("secondary_background")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.secondary_background = v;
    }
    if let Some(v) = value
        .get("card_background")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.card_background = v;
    }
    if let Some(v) = value
        .get("card_border")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.card_border = v;
    }
    if let Some(v) = value
        .get("surface_raised")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.surface_raised = v;
    }
    if let Some(v) = value
        .get("accent")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.accent = v;
    }
    if let Some(v) = value
        .get("accent_hover")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.accent_hover = v;
    }
    if let Some(v) = value
        .get("text_primary")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.text_primary = v;
    }
    if let Some(v) = value
        .get("text_secondary")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.text_secondary = v;
    }
    if let Some(v) = value
        .get("text_muted")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color)
    {
        palette.text_muted = v;
    }
    theme::set_palette(palette);
}

pub(crate) fn theme_token_names() -> &'static [&'static str] {
    &[
        "background",
        "secondary_background",
        "card_background",
        "card_border",
        "surface_raised",
        "text_primary",
        "text_secondary",
        "text_muted",
        "accent",
        "accent_hover",
        "accent_contrast",
        "focus_ring",
        "violet",
        "success",
        "warning",
        "danger",
    ]
}

pub(crate) fn theme_token_value(name: &str) -> String {
    let p = theme::current();
    let v = match name {
        "background" => p.background,
        "secondary_background" => p.secondary_background,
        "card_background" => p.card_background,
        "card_border" => p.card_border,
        "surface_raised" => p.surface_raised,
        "text_primary" => p.text_primary,
        "text_secondary" => p.text_secondary,
        "text_muted" => p.text_muted,
        "accent" => p.accent,
        "accent_hover" => p.accent_hover,
        "accent_contrast" => p.accent_contrast,
        "focus_ring" => p.focus_ring,
        "violet" => p.violet,
        "success" => p.success,
        "warning" => p.warning,
        "danger" => p.danger,
        _ => p.accent,
    };
    format!("#{v:06X}")
}

pub(crate) fn apply_theme_token_hex(name: &str, hex: &str) {
    let Some(v) = parse_hex_color(hex) else {
        return;
    };
    let mut p = theme::current();
    match name {
        "background" => p.background = v,
        "secondary_background" => p.secondary_background = v,
        "card_background" => p.card_background = v,
        "card_border" => p.card_border = v,
        "surface_raised" => p.surface_raised = v,
        "text_primary" => p.text_primary = v,
        "text_secondary" => p.text_secondary = v,
        "text_muted" => p.text_muted = v,
        "accent" => p.accent = v,
        "accent_hover" => p.accent_hover = v,
        "accent_contrast" => p.accent_contrast = v,
        "focus_ring" => p.focus_ring = v,
        "violet" => p.violet = v,
        "success" => p.success = v,
        "warning" => p.warning = v,
        "danger" => p.danger = v,
        _ => return,
    }
    theme::set_palette(p);
}

pub(crate) fn save_current_theme_config(name: &str, hex: &str) -> Result<(), String> {
    let mut cfg =
        load_gpui_theme_config().unwrap_or_else(|_| serde_json::json!({"preset":"Custom"}));
    if let Some(obj) = cfg.as_object_mut() {
        obj.insert(
            "preset".to_owned(),
            serde_json::Value::String("Custom".to_owned()),
        );
        obj.insert(name.to_owned(), serde_json::Value::String(hex.to_owned()));
        obj.insert(
            "window_chrome".to_owned(),
            obj.get("window_chrome")
                .cloned()
                .unwrap_or_else(|| serde_json::Value::String("system".to_owned())),
        );
    }
    save_gpui_theme_config(&cfg)
}

pub(crate) fn set_window_chrome(mode: &str) -> Result<(), String> {
    let mut cfg =
        load_gpui_theme_config().unwrap_or_else(|_| serde_json::json!({"preset":"Custom"}));
    if let Some(obj) = cfg.as_object_mut() {
        obj.insert(
            "window_chrome".to_owned(),
            serde_json::Value::String(mode.to_owned()),
        );
    }
    save_gpui_theme_config(&cfg)
}

pub(crate) fn window_chrome_mode() -> String {
    load_gpui_theme_config()
        .ok()
        .and_then(|v| {
            v.get("window_chrome")
                .and_then(|v| v.as_str())
                .map(|s| s.to_owned())
        })
        .unwrap_or_else(|| "system".to_owned())
}
pub(crate) fn apply_saved_theme_config() {
    if let Ok(cfg) = load_gpui_theme_config() {
        apply_gpui_theme_config(&cfg);
    }
}

fn gpui_theme_preset(name: &str) -> serde_json::Value {
    match name {
        "OLED Black" => serde_json::json!({
            "preset": "OLED Black",
            "background": "#000000",
            "secondary_background": "#0A0A0A",
            "card_background": "#101010",
            "card_border": "#242424",
            "accent": "#3AD7F2",
            "text_primary": "#F2F5FA",
            "text_secondary": "#A0A8B5",
            "text_muted": "#707888",
        }),
        "Slate" => serde_json::json!({
            "preset": "Slate",
            "background": "#0B1016",
            "secondary_background": "#121924",
            "card_background": "#151D2A",
            "card_border": "#2A3445",
            "accent": "#7DD3FC",
            "text_primary": "#EAF0F8",
            "text_secondary": "#A8B4C7",
            "text_muted": "#7E8A9C",
        }),
        _ => serde_json::json!({
            "preset": "SENZO Default",
            "background": "#05070B",
            "secondary_background": "#0A0F18",
            "card_background": "#0D1420",
            "card_border": "#1D2836",
            "accent": "#3AD7F2",
            "accent_hover": "#17A8C4",
            "text_primary": "#E9EEF7",
            "text_secondary": "#97A4B8",
            "text_muted": "#6F7C8F",
        }),
    }
}

fn open_logs_folder() -> Result<(), String> {
    let path = senzo_storage::paths::get().logs();
    std::fs::create_dir_all(path).map_err(|error| error.to_string())?;
    std::process::Command::new("explorer")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn restart_app() {
    if let Ok(exe) = std::env::current_exe() {
        let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
        let _ = std::process::Command::new(exe).args(args).spawn();
    }
    std::process::exit(0);
}

pub(crate) fn crash_report_endpoint() -> Option<String> {
    std::env::var("SENZO_CRASH_REPORT_ENDPOINT")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn build_diagnostics_report() -> String {
    let logs = senzo_storage::paths::get().logs();
    let mut report = String::new();
    report.push_str("SENZO GPUI diagnostics\n");
    report.push_str(&format!("version: {}\n", env!("CARGO_PKG_VERSION")));
    report.push_str(&format!("os: {}\n", std::env::consts::OS));
    report.push_str(&format!("arch: {}\n", std::env::consts::ARCH));
    report.push_str(&format!("time_utc: {}\n", chrono::Utc::now().to_rfc3339()));
    report.push_str(&format!(
        "root: {}\n",
        senzo_storage::paths::get().root().display()
    ));
    report.push_str(&format!("logs: {}\n", logs.display()));
    report.push_str(&format!(
        "crash_report_endpoint: {}\n",
        crash_report_endpoint().unwrap_or_else(|| "(not configured)".to_owned())
    ));
    report.push_str("\n== recent log files ==\n");
    if let Ok(entries) = std::fs::read_dir(&logs) {
        let mut files: Vec<_> = entries
            .flatten()
            .filter(|entry| entry.path().is_file())
            .collect();
        files.sort_by_key(|entry| entry.metadata().and_then(|meta| meta.modified()).ok());
        for entry in files.iter().rev().take(5) {
            let path = entry.path();
            report.push_str(&format!("\n-- {} --\n", path.display()));
            if let Ok(text) = std::fs::read_to_string(&path) {
                let redacted = redact_diagnostics_text(&text);
                let tail: String = redacted
                    .chars()
                    .rev()
                    .take(20_000)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                report.push_str(&tail);
                report.push('\n');
            }
        }
    }
    report
}

pub(crate) fn upload_diagnostics_bundle(endpoint: &str) -> Result<String, String> {
    let url =
        url::Url::parse(endpoint).map_err(|error| format!("invalid endpoint URL: {error}"))?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err("endpoint must use http or https".to_owned());
    }
    let report = build_diagnostics_report();
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("senzo-gpui/{}", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .post(url)
        .header("content-type", "text/plain; charset=utf-8")
        .body(report)
        .send()
        .map_err(|error| error.to_string())?;
    let status = response.status();
    if status.is_success() {
        Ok(format!("Diagnostics uploaded ({status})."))
    } else {
        Err(format!("upload failed ({status})"))
    }
}

fn export_diagnostics_bundle() -> Result<String, String> {
    let logs = senzo_storage::paths::get().logs();
    let out_dir = logs.join("diagnostics");
    std::fs::create_dir_all(&out_dir).map_err(|error| error.to_string())?;
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let out = out_dir.join(format!("diagnostics-{stamp}.txt"));
    let report = build_diagnostics_report();
    std::fs::write(&out, report).map_err(|error| error.to_string())?;
    Ok(out.display().to_string())
}

fn redact_diagnostics_text(input: &str) -> String {
    input
        .lines()
        .map(|line| {
            let lower = line.to_lowercase();
            if lower.contains("authorization:")
                || lower.contains("api_key=")
                || lower.contains("token=")
                || lower.contains("password=")
                || lower.contains("secret=")
                || lower.contains("access_token")
            {
                "[REDACTED LINE]".to_owned()
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
