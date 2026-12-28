//! Settings, profiles, shortcuts, and honest placeholders for not-yet-ported
//! sections (Plugins, Downloads).

use gpui::{
    Context, Div, FontWeight, KeyDownEvent, SharedString, Stateful, div, prelude::*, px, rgb,
};

use stremio_core::types::profile::Settings as ProfileSettings;

use crate::{
    app::{SenzoApp, SettingsSection},
    backend::ServiceCommand,
    components::{
        badge, chip, danger_button, ghost_button, panel, primary_button, secondary_button, section_heading,
        state_panel, text_input_shell, toggle_switch,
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
            SettingsSection::Profiles => self.render_profiles_section(cx),
            SettingsSection::Shortcuts => self.render_shortcuts_modal(cx),
            SettingsSection::About => self.render_settings_about(),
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
            .focus_visible(|style| style.border_color(rgb(theme::FOCUS_RING)))
            .active(|style| style.bg(rgb(theme::SURFACE_RAISED)))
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
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child(title.to_owned()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::TEXT_MUTED))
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
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child("Search history"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::TEXT_MUTED))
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
                                .text_color(rgb(theme::TEXT_PRIMARY))
                                .child("Subtitle size"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(theme::TEXT_MUTED))
                                .child("Applied to MPV subtitles (10–100)."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            ghost_button("setting-sub-size-down", "−").on_click(cx.listener(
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
                                .text_color(rgb(theme::TEXT_PRIMARY))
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
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child("Seek step"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::TEXT_MUTED))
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

        body = body.child(
            div()
                .w_full()
                .pt(px(10.0))
                .text_size(px(11.0))
                .text_color(rgb(theme::TEXT_MUTED))
                .child("Spatial audio, shaders, HDR modes, and per-title playback overrides are not exposed in GPUI yet; the embedded player applies hardware decoding, subtitle style, audio passthrough, and seek step from these settings."),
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
                                    theme::ACCENT
                                } else {
                                    theme::SURFACE_RAISED
                                }))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(if profile.active {
                                    theme::ACCENT_CONTRAST
                                } else {
                                    theme::TEXT_SECONDARY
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
                                                .text_color(rgb(theme::TEXT_PRIMARY))
                                                .child(profile.name.clone()),
                                        )
                                        .child(badge(
                                            profile.role.to_uppercase(),
                                            if profile.role == "owner" {
                                                theme::ACCENT
                                            } else {
                                                theme::TEXT_SECONDARY
                                            },
                                        ))
                                        .when(profile.active, |row| {
                                            row.child(badge("ACTIVE", theme::SUCCESS))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(rgb(theme::TEXT_MUTED))
                                        .child(profile.id.clone()),
                                ),
                        ),
                );
            let mut actions = div().flex().items_center().gap(px(6.0));
            if !profile.active {
                let id = profile.id.clone();
                actions = actions.child(
                    secondary_button(format!("profile-switch-{}", profile.id), "Switch").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::SwitchProfile {
                                profile_id: id.clone(),
                            });
                            cx.notify();
                        }),
                    ),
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
                        .text_color(rgb(theme::TEXT_PRIMARY))
                        .child("Create a local profile"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(theme::TEXT_MUTED))
                        .child("Profiles are stored in the shared SENZO database. Switching profiles rebuilds the core runtime with that profile's add-ons, library, and settings. PIN protection is not ported yet."),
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
                            .text_color(rgb(theme::TEXT_PRIMARY))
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
        let shortcuts = [
            ("1 – 8", "Switch primary section"),
            ("Enter", "Submit header search"),
            ("Esc", "Close overlay, leave fullscreen, or go back"),
            ("Backspace", "Navigate back"),
            ("Ctrl + Backspace", "Navigate forward"),
            ("Alt + ← / →", "Navigate back / forward"),
            ("Click video", "Show or hide player controls"),
            ("Space", "Play / pause"),
            ("← / →", "Seek backward / forward"),
            ("↑ / ↓", "Volume up / down"),
            ("M", "Mute / unmute"),
            ("F", "Toggle fullscreen"),
        ];
        let mut rows = div().flex().flex_col().gap(px(6.0));
        for (keys, action) in shortcuts {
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
                            .bg(rgb(theme::SURFACE_RAISED))
                            .border_1()
                            .border_color(rgb(theme::CARD_BORDER))
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::ACCENT))
                            .child(keys),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::TEXT_SECONDARY))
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
                            .text_color(rgb(theme::TEXT_PRIMARY))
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
                    .text_color(rgb(theme::TEXT_MUTED))
                    .child("Fixed GPUI shortcuts for this milestone. The full rebindable shortcut editor from the Slint client is tracked in M11."),
            )
            .child(rows)
    }

    fn render_settings_about(&self) -> Div {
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
                    .text_color(rgb(theme::TEXT_PRIMARY))
                    .child("SENZO for Windows — GPUI frontend"),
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
                    .bg(gpui::rgba(theme::DIVIDER)),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::TEXT_PRIMARY))
                    .child("Known limitations in this GPUI build"),
            )
            .child(bullet("Torrent and streaming-server playback require the bundled streaming server, which is not linked into the GPUI package yet (M10)."))
            .child(bullet("Plugin runtime, Direct Sources, Downloads, and local media are still on the Slint client (M8/M9)."))
            .child(bullet("Tray, taskbar media controls, Discord Rich Presence, updater, and crash reporting are not ported yet (M11)."))
            .child(bullet("PIN-protected profiles and Theme Studio customization are not ported yet (M11)."))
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
                .text_color(rgb(theme::TEXT_MUTED))
                .child(label.to_uppercase()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(12.0))
                .text_color(rgb(theme::TEXT_SECONDARY))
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
                .text_color(rgb(theme::ACCENT))
                .child("•"),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(12.0))
                .text_color(rgb(theme::TEXT_SECONDARY))
                .child(text.to_owned()),
        )
}

impl SenzoApp {
    pub(super) fn render_plugins(&mut self, _cx: &mut Context<Self>) -> Div {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(state_panel(
                "Plugins are not ported to GPUI yet",
                "The SENZO provider plugin runtime (repositories, provider settings, and the Lua/JS provider engine) is still part of the Slint client. This section stays honestly unavailable instead of showing placeholder providers.",
                theme::WARNING,
            ))
            .child(state_panel(
                "What works here today",
                "Built-in catalog, metadata, and stream add-ons work through the shared Stremio core runtime, including add-on install/uninstall and stream selection. Plugin-backed providers and Direct Sources are scheduled with milestone M8.",
                theme::TEXT_SECONDARY,
            ))
    }

    pub(super) fn render_downloads(&mut self, _cx: &mut Context<Self>) -> Div {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(state_panel(
                "Downloads are not ported to GPUI yet",
                "The persistent download manager, queue states, pause/resume controls, and local media library remain on the Slint client for now. The shared database already contains the download_jobs and local_roots tables, so the GPUI client can reuse them once M9 lands.",
                theme::WARNING,
            ))
            .child(state_panel(
                "What works here today",
                "Browsing, details, streams, library, and the embedded player cover direct HTTP streams. Local files and queued downloads are scheduled with milestone M9.",
                theme::TEXT_SECONDARY,
            ))
    }
}
