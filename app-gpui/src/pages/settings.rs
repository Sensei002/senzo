//! Settings, profiles, shortcuts, and honest placeholders for not-yet-ported
//! sections (Plugins, Downloads).

use gpui::{
    Context, Div, FontWeight, KeyDownEvent, SharedString, Stateful, div, prelude::*, px, relative, rgb,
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

    pub(super) fn render_downloads(&mut self, cx: &mut Context<Self>) -> Div {
        let downloads = self.snapshot.downloads.clone();
        let local = self.snapshot.local_library.clone();
        let mut content = div().w_full().flex().flex_col().gap(px(18.0));

        content = content.child(
            div().w_full().flex().items_center().justify_between().gap(px(12.0))
                .child(div().flex().flex_col().gap(px(2.0))
                    .child(div().text_size(px(17.0)).font_weight(FontWeight::BOLD).text_color(rgb(theme::TEXT_PRIMARY)).child("Download queue"))
                    .child(div().text_size(px(11.0)).text_color(rgb(theme::TEXT_MUTED)).child(format!("{} saved job(s) · active profile", downloads.jobs.len()))))
                .child(secondary_button("downloads-refresh", "Refresh")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(ServiceCommand::DownloadsReload);
                        cx.notify();
                    })))
        );
        if let Some(error) = downloads.error.as_deref() {
            content = content.child(state_panel("Downloads unavailable", error, theme::DANGER));
        } else if downloads.jobs.is_empty() {
            content = content.child(state_panel(
                "No downloads yet",
                "Use Download on a direct HTTP stream to keep a copy available offline. Queue state is persisted per profile.",
                theme::TEXT_SECONDARY,
            ));
        }
        for (index, job) in downloads.jobs.iter().enumerate() {
            let id = job.id.clone();
            let mut actions = div().flex().items_center().gap(px(6.0)).flex_wrap();
            if job.can_play {
                let play_id = id.clone();
                actions = actions.child(primary_button(format!("download-play-{index}"), "Play")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::DownloadPlay(play_id.clone()));
                        this.navigate(crate::app::Route::Player, cx);
                        cx.notify();
                    })));
            }
            if job.can_pause {
                let pause_id = id.clone();
                actions = actions.child(secondary_button(format!("download-pause-{index}"), "Pause")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::DownloadPause(pause_id.clone()));
                        cx.notify();
                    })));
            }
            if job.can_resume {
                let resume_id = id.clone();
                actions = actions.child(secondary_button(format!("download-resume-{index}"), "Resume")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::DownloadResume(resume_id.clone()));
                        cx.notify();
                    })));
            }
            if job.can_cancel {
                let cancel_id = id.clone();
                actions = actions.child(secondary_button(format!("download-cancel-{index}"), "Cancel")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::DownloadCancel(cancel_id.clone()));
                        cx.notify();
                    })));
            }
            if job.can_delete {
                let delete_id = id.clone();
                actions = actions.child(danger_button(format!("download-delete-{index}"), "Delete")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::DownloadDelete(delete_id.clone()));
                        cx.notify();
                    })));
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
                theme::DANGER
            } else if job.status == "Completed" {
                theme::SUCCESS
            } else {
                theme::ACCENT
            };
            content = content.child(
                panel().p(px(13.0)).flex().flex_col().gap(px(8.0))
                    .child(div().w_full().flex().items_center().justify_between().gap(px(12.0))
                        .child(div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(2.0))
                            .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(theme::TEXT_PRIMARY)).child(job.title.clone()))
                            .child(div().text_size(px(10.0)).text_color(rgb(theme::TEXT_MUTED)).child(format!("{} · {}", job.filename, job.destination))))
                        .child(badge(job.status.clone(), status_color)))
                    .child(div().w_full().h(px(6.0)).rounded_full().bg(rgb(theme::CARD_BORDER)).overflow_hidden()
                        .child(div().h_full().w(relative(progress)).rounded_full().bg(rgb(status_color))))
                    .child(div().w_full().flex().items_center().justify_between()
                        .child(div().text_size(px(10.0)).text_color(rgb(theme::TEXT_MUTED)).child(bytes))
                        .child(div().text_size(px(10.0)).text_color(rgb(theme::TEXT_MUTED)).child(format!("{:.0}%", progress * 100.0))))
                    .child(actions)
            );
        }

        content = content.child(div().h(px(1.0)).w_full().bg(rgb(theme::DIVIDER)));
        content = content.child(
            div().w_full().flex().items_center().justify_between().gap(px(12.0))
                .child(div().flex().flex_col().gap(px(2.0))
                    .child(div().text_size(px(17.0)).font_weight(FontWeight::BOLD).text_color(rgb(theme::TEXT_PRIMARY)).child("Local media library"))
                    .child(div().text_size(px(11.0)).text_color(rgb(theme::TEXT_MUTED)).child(format!("{} folder(s) · {} indexed item(s)", local.roots.len(), local.items.len()))))
        );

        let root_input = text_input_shell(
            "local-root-path",
            &self.local_root_input,
            "Folder path, e.g. D:\\Movies",
            self.local_root_focused,
            &self.local_root_focus,
        )
        .flex_1()
        .on_click(cx.listener(|this, _, window, cx| {
            this.local_root_focused = true;
            window.focus(&this.local_root_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            match event.keystroke.key.as_str() {
                "backspace" => { cx.stop_propagation(); this.local_root_input.pop(); cx.notify(); }
                "escape" => { cx.stop_propagation(); this.local_root_input.clear(); this.local_root_focused = false; cx.notify(); }
                "enter" => {
                    cx.stop_propagation();
                    let path = this.local_root_input.trim().to_owned();
                    if !path.is_empty() {
                        this.send(ServiceCommand::LocalAddRoot(path));
                        this.local_root_input.clear();
                    }
                    cx.notify();
                }
                _ => if let Some(ch) = event.keystroke.key_char.as_deref()
                    && !ch.is_empty()
                    && !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.platform
                    && !event.keystroke.modifiers.alt
                {
                    cx.stop_propagation();
                    this.local_root_input.push_str(ch);
                    cx.notify();
                }
            }
        }));
        content = content.child(
            panel().p(px(12.0)).flex().items_center().gap(px(8.0))
                .child(root_input)
                .child(primary_button("local-root-add", "Add folder")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let path = this.local_root_input.trim().to_owned();
                        if !path.is_empty() {
                            this.send(ServiceCommand::LocalAddRoot(path));
                            this.local_root_input.clear();
                        }
                        cx.notify();
                    })))
        );

        if let Some(error) = local.error.as_deref() {
            content = content.child(state_panel("Local library error", error, theme::DANGER));
        }
        if local.loading {
            content = content.child(state_panel(
                "Scanning media folder",
                format!("Visited {} entries and indexed {} media file(s).", local.scan.visited, local.scan.matched),
                theme::ACCENT,
            ));
        }
        content = content.child(section_heading("Media folders", format!("{} configured", local.roots.len())));
        for (index, root) in local.roots.iter().enumerate() {
            let id = root.id.clone();
            let enabled = root.enabled;
            let scan_id = id.clone();
            let remove_id = id.clone();
            let last_scan = root.last_scan_at
                .map(|time| chrono::DateTime::<chrono::Utc>::from_timestamp(time, 0)
                    .map(|date| date.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_else(|| "unknown".to_owned()))
                .unwrap_or_else(|| "Not scanned yet".to_owned());
            content = content.child(
                panel().p(px(12.0)).flex().flex_col().gap(px(7.0))
                    .child(div().w_full().flex().items_center().justify_between().gap(px(10.0))
                        .child(div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(2.0))
                            .child(div().text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(theme::TEXT_PRIMARY)).child(root.path.clone()))
                            .child(div().text_size(px(10.0)).text_color(rgb(if root.last_error.is_some() { theme::DANGER } else { theme::TEXT_MUTED })).child(root.last_error.clone().unwrap_or(last_scan))))
                        .child(secondary_button(format!("local-root-enable-{index}"), if enabled { "Enabled" } else { "Disabled" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send(ServiceCommand::LocalSetRootEnabled { id: id.clone(), enabled: !enabled });
                                cx.notify();
                            })))
                    )
                    .child(div().flex().gap(px(8.0))
                        .child(secondary_button(format!("local-root-scan-{index}"), "Scan now")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send(ServiceCommand::LocalScanRoot(scan_id.clone()));
                                cx.notify();
                            })))
                        .child(danger_button(format!("local-root-remove-{index}"), "Remove")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send(ServiceCommand::LocalRemoveRoot(remove_id.clone()));
                                cx.notify();
                            })))
                    )
            );
        }

        content = content.child(section_heading("Indexed media", format!("{} item(s)", local.items.len())));
        if local.items.is_empty() && local.roots.is_empty() {
            content = content.child(state_panel("No local media folders", "Add a folder path above to scan your movies and series. The index remains on this device.", theme::TEXT_SECONDARY));
        } else if local.items.is_empty() {
            content = content.child(state_panel("No media indexed yet", "Scan one of your media folders to populate the local library.", theme::TEXT_SECONDARY));
        }
        for (index, item) in local.items.iter().enumerate() {
            let id = item.id.clone();
            let episode = match (item.season, item.episode) {
                (Some(season), Some(episode)) => format!(" · S{season:02}E{episode:02}"),
                _ => String::new(),
            };
            content = content.child(
                panel().p(px(11.0)).flex().items_center().gap(px(10.0))
                    .child(div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(2.0))
                        .child(div().text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(theme::TEXT_PRIMARY)).child(format!("{}{}", item.title, episode)))
                        .child(div().text_size(px(10.0)).text_color(rgb(theme::TEXT_MUTED)).child(format!("{} · {}", item.media_type, item.path)))
                        .child(div().text_size(px(10.0)).text_color(rgb(theme::TEXT_MUTED)).child(crate::downloads::format_bytes(item.size_bytes))))
                    .child(primary_button(format!("local-media-play-{index}"), "Play")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::LocalPlay(id.clone()));
                            this.navigate(crate::app::Route::Player, cx);
                            cx.notify();
                        })))
            );
        }
        content
    }
}
