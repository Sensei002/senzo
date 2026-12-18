use serde::{Deserialize, Serialize};
use std::sync::{OnceLock, RwLock};

static APP_CONFIG: OnceLock<RwLock<AppConfig>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub config_version: u32,
    pub server_url: String,
    pub active_tab: i32,
    pub auto_launch_player: bool,
    pub torrent_port: u16,
    pub hardware_acceleration: bool,
    pub theme: ThemeConfig,
    pub tidb_api_key: String,
    pub tidb_show_intro: bool,
    pub tidb_show_recap: bool,
    pub tidb_show_credits: bool,
    pub tidb_show_preview: bool,
    pub shaders_enabled: bool,
    pub active_shader_preset: u8,
    #[serde(alias = "thumbfast_enabled")]
    pub thumbnail_previews_enabled: bool,
    pub onboarding_completed: bool,
    /// One-time seed of the official add-ons for a brand-new local profile.
    /// It stays true after the user removes every add-on, so an intentionally
    /// empty board is not silently repopulated on the next launch.
    pub official_addons_seeded: bool,
    pub download_bandwidth_limit_bps: u64,
    pub region: String,
    pub home_row_order: Vec<String>,
    /// Independent Direct Sources subsystem. Kept separate from installed
    /// Stremio add-ons and Torrentio.
    pub direct_sources: crate::direct_sources::types::DirectSourcesConfig,
    /// Nuvio-compatible plugin repositories and provider toggles.
    pub plugins: crate::nuvio_plugins::PluginsConfig,
    /// Console-first shell: hides the sidebar and gives the board the whole
    /// window while keeping every desktop control and the mouse usable.
    #[serde(default = "default_true")]
    pub living_room_mode: bool,
    /// While the player is fullscreen, Escape leaves fullscreen instead of
    /// closing playback. Users who prefer the old close-on-Escape behaviour
    /// can turn this off in Settings.
    #[serde(default = "default_true")]
    pub esc_exit_fullscreen: bool,
    /// Global interface motion. Turning it off resolves every transition in
    /// the UI to zero duration for users who are sensitive to movement or
    /// prefer an instant interface.
    #[serde(default = "default_true")]
    pub motion_enabled: bool,
}

fn default_true() -> bool {
    true
}

fn default_font_family() -> String {
    "Plus Jakarta Sans".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub active_preset_idx: i32,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    pub background: String,
    pub secondary_background: String,
    pub sidebar_background: String,
    pub modal_background: String,
    pub drawer_background: String,
    pub control_background: String,
    pub overlay: String,
    pub overlay_hover: String,
    pub overlay_pressed: String,
    pub divider: String,
    pub scrim: String,
    pub accent: String,
    pub accent_hover: String,
    pub success: String,
    pub warning: String,
    pub info: String,
    pub danger: String,
    pub focus: String,
    pub title_bar: String,
    pub card_background: String,
    pub card_border: String,
    pub text_primary: String,
    pub text_secondary: String,
    pub text_muted: String,
    pub skeleton_base: String,
    pub skeleton_shimmer: String,
    /// Palette the colour picker's "Saved" row offers, newest last.
    pub saved_colors: Vec<String>,
    pub saved_gradients: Vec<SavedGradientConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedGradientConfig {
    pub angle: f32,
    pub start: String,
    pub end: String,
}

fn saved_gradient(angle: f32, start: &str, end: &str) -> SavedGradientConfig {
    SavedGradientConfig {
        angle,
        start: start.to_string(),
        end: end.to_string(),
    }
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            // Official SENZO brand palette, matched to the logo and website
            // (senzo-website/app/globals.css): cyan accent on deep navy.
            active_preset_idx: 0,
            font_family: "Plus Jakarta Sans".to_string(),
            background: "#05070b".to_string(),
            secondary_background: "#0a0f18".to_string(),
            sidebar_background: "#0a0f18d9".to_string(),
            modal_background: "#0d1420".to_string(),
            drawer_background: "#0a0f18ee".to_string(),
            control_background: "#ffffff14".to_string(),
            overlay: "#ffffff14".to_string(),
            overlay_hover: "#ffffff24".to_string(),
            overlay_pressed: "#ffffff29".to_string(),
            divider: "#ffffff1f".to_string(),
            scrim: "#00000066".to_string(),
            accent: "#3ad7f2".to_string(),
            accent_hover: "#17a8c4".to_string(),
            success: "#34d399".to_string(),
            warning: "#fbbf24".to_string(),
            info: "#8f80f8".to_string(),
            danger: "#fb7185".to_string(),
            focus: "#3ad7f2".to_string(),
            title_bar: "#05070b".to_string(),
            card_background: "#0d1420".to_string(),
            card_border: "#1d2836".to_string(),
            text_primary: "#e9eef7".to_string(),
            text_secondary: "#97a4b8".to_string(),
            text_muted: "#6f7c8f".to_string(),
            skeleton_base: "#ffffff1a".to_string(),
            skeleton_shimmer: "#ffffff26".to_string(),
            saved_colors: [
                "#3ad7f2", "#17a8c4", "#8f80f8", "#34d399", "#fbbf24", "#fb7185", "#05070b",
                "#0a0f18", "#e9eef7",
            ]
            .iter()
            .map(|hex| hex.to_string())
            .collect(),
            saved_gradients: vec![
                saved_gradient(135.0, "#3ad7f2", "#0a0f18"),
                saved_gradient(135.0, "#8f80f8", "#05070b"),
                saved_gradient(135.0, "#17a8c4", "#05070b"),
                saved_gradient(135.0, "#34d399", "#0a0f18"),
                saved_gradient(135.0, "#fbbf24", "#0d1420"),
                saved_gradient(135.0, "#fb7185", "#05070b"),
            ],
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: 11,
            server_url: "http://127.0.0.1:11470".to_string(),
            active_tab: 0,
            auto_launch_player: true,
            torrent_port: 11470,
            hardware_acceleration: true,
            theme: ThemeConfig::default(),
            tidb_api_key: String::new(),
            tidb_show_intro: true,
            tidb_show_recap: true,
            tidb_show_credits: true,
            tidb_show_preview: true,
            shaders_enabled: true,
            active_shader_preset: 0,
            thumbnail_previews_enabled: true,
            onboarding_completed: false,
            official_addons_seeded: false,
            download_bandwidth_limit_bps: 0,
            region: "US".to_owned(),
            home_row_order: Vec::new(),
            direct_sources: crate::direct_sources::types::DirectSourcesConfig::default(),
            plugins: crate::nuvio_plugins::PluginsConfig::default(),
            living_room_mode: true,
            esc_exit_fullscreen: true,
            motion_enabled: true,
        }
    }
}

impl AppConfig {
    fn migrate(&mut self) -> bool {
        let original_version = self.config_version;

        if self.config_version < 1 {
            // Version zero was generated with a palette that predates the
            // official stremio-web tokens. Only replace it when all legacy
            // values still match, preserving genuinely customized themes.
            let legacy_theme = self.theme.background.eq_ignore_ascii_case("#08070d")
                && self
                    .theme
                    .sidebar_background
                    .eq_ignore_ascii_case("#13111f")
                && self.theme.accent.eq_ignore_ascii_case("#7b5bf5")
                && self.theme.card_background.eq_ignore_ascii_case("#1a1829")
                && self.theme.card_border.eq_ignore_ascii_case("#2c2842")
                && self.theme.text_primary.eq_ignore_ascii_case("#ffffff")
                && self.theme.text_secondary.eq_ignore_ascii_case("#8d8a9f");

            if legacy_theme {
                self.theme = ThemeConfig::default();
            }
            self.config_version = 1;
        }
        if self.config_version < 2 {
            self.config_version = 2;
        }
        if self.config_version < 3 {
            self.config_version = 3;
        }
        if self.config_version < 4 {
            // Update only values matching the previous shipped palette. Custom
            // colors are left untouched; user-saved colors/gradients survive.
            let shipped = [
                ("background", "#08070d", "#080d11"),
                ("sidebar_background", "#13111f", "#0b151b"),
                ("accent", "#7b5bf5", "#22d3ee"),
                ("card_background", "#1a1829", "#101b21"),
                ("card_border", "#2c2842", "#1e343d"),
                ("text_primary", "#ffffff", "#f3fafc"),
                ("text_secondary", "#8d8a9f", "#b8cbd1"),
                ("background", "#0c0b11", "#080d11"),
                ("secondary_background", "#1a173e", "#0d171d"),
                ("sidebar_background", "#0f0d2099", "#0b151b"),
                ("modal_background", "#0f0d20", "#101920"),
                ("control_background", "#ffffff0d", "#ffffff0b"),
                ("overlay", "#ffffff0d", "#ffffff0b"),
                ("overlay_hover", "#ffffff14", "#22d3ee14"),
                ("overlay_pressed", "#ffffff20", "#22d3ee20"),
                ("divider", "#ffffff14", "#b8dde51a"),
                ("accent", "#7b5bf5", "#22d3ee"),
                ("accent_hover", "#9275f7", "#67e8f9"),
                ("success", "#22b365", "#34d399"),
                ("warning", "#f6c700", "#fbbf24"),
                ("info", "#1245a6", "#a78bfa"),
                ("danger", "#dc2626", "#fb7185"),
                ("focus", "#ffffffe6", "#22d3ee"),
                ("title_bar", "#15122b", "#0a151a"),
                ("card_background", "#151320", "#101b21"),
                ("card_border", "#201e2f", "#1e343d"),
                ("text_primary", "#ffffffe6", "#f3fafc"),
                ("text_secondary", "#ffffff99", "#b8cbd1"),
                ("text_muted", "#ffffff66", "#8299a2"),
                ("skeleton_base", "#1a1828", "#ffffff1a"),
                ("skeleton_shimmer", "#2a2838", "#ffffff26"),
            ];
            for (field, old, new) in shipped {
                let value = match field {
                    "background" => &mut self.theme.background,
                    "secondary_background" => &mut self.theme.secondary_background,
                    "sidebar_background" => &mut self.theme.sidebar_background,
                    "modal_background" => &mut self.theme.modal_background,
                    "control_background" => &mut self.theme.control_background,
                    "overlay" => &mut self.theme.overlay,
                    "overlay_hover" => &mut self.theme.overlay_hover,
                    "overlay_pressed" => &mut self.theme.overlay_pressed,
                    "divider" => &mut self.theme.divider,
                    "accent" => &mut self.theme.accent,
                    "accent_hover" => &mut self.theme.accent_hover,
                    "success" => &mut self.theme.success,
                    "warning" => &mut self.theme.warning,
                    "info" => &mut self.theme.info,
                    "danger" => &mut self.theme.danger,
                    "focus" => &mut self.theme.focus,
                    "title_bar" => &mut self.theme.title_bar,
                    "card_background" => &mut self.theme.card_background,
                    "card_border" => &mut self.theme.card_border,
                    "text_primary" => &mut self.theme.text_primary,
                    "text_secondary" => &mut self.theme.text_secondary,
                    "text_muted" => &mut self.theme.text_muted,
                    "skeleton_base" => &mut self.theme.skeleton_base,
                    "skeleton_shimmer" => &mut self.theme.skeleton_shimmer,
                    _ => unreachable!(),
                };
                if value.eq_ignore_ascii_case(old) {
                    *value = new.to_owned();
                }
            }
            let previous_saved_colors = [
                "#10b981", "#3b82f6", "#6366f1", "#8b5cf6", "#d946ef", "#f43f5e", "#ef4444",
                "#f97316", "#7b5bf5",
            ]
            .iter()
            .map(|color| color.to_string())
            .collect::<Vec<_>>();
            if self.theme.saved_colors == previous_saved_colors {
                self.theme.saved_colors = ThemeConfig::default().saved_colors;
            }
            let previous_gradients = [
                (135.0, "#7b5bf5", "#1a173e"),
                (135.0, "#3b82f6", "#1c2541"),
                (135.0, "#10b981", "#047857"),
                (135.0, "#f43f5e", "#881337"),
                (135.0, "#a855f7", "#121212"),
                (135.0, "#f97316", "#431407"),
            ];
            let gradients_match_previous_defaults = self.theme.saved_gradients.len()
                == previous_gradients.len()
                && self
                    .theme
                    .saved_gradients
                    .iter()
                    .zip(previous_gradients)
                    .all(|(gradient, (angle, start, end))| {
                        gradient.angle == angle
                            && gradient.start.eq_ignore_ascii_case(start)
                            && gradient.end.eq_ignore_ascii_case(end)
                    });
            if gradients_match_previous_defaults {
                self.theme.saved_gradients = ThemeConfig::default().saved_gradients;
            }
            self.config_version = 4;
        }
        if self.config_version < 5 {
            // Direct Sources arrived in version 5. New installs start with the
            // subsystem and its vetted built-ins enabled; an existing profile
            // keeps every explicit provider state it already has. A provider
            // that was disabled is never re-enabled here.
            self.direct_sources.ensure_builtin_defaults();
            self.config_version = 5;
        }
        if self.config_version < 6 {
            // Plugin repositories arrived in version 6; providers stay off
            // until the user explicitly enables them.
            if self.plugins.repositories.is_empty() {
                self.plugins
                    .repositories
                    .push(crate::nuvio_plugins::PluginRepository::default());
            }
            self.config_version = 6;
        }
        if self.config_version < 7 {
            // SENZO Aurora replaces the previous cyan/green palette. Match
            // each old shipped value independently so deliberate custom colors
            // survive while untouched defaults move to the new identity.
            let shipped = [
                ("background", "#080d11", "#070a14"),
                ("secondary_background", "#0d171d", "#0b1222"),
                ("sidebar_background", "#0b151b", "#080c18"),
                ("modal_background", "#101920", "#111428"),
                ("drawer_background", "#00000066", "#0a0918ee"),
                ("control_background", "#ffffff0b", "#ffffff0d"),
                ("overlay", "#ffffff0b", "#ffffff0d"),
                ("overlay_hover", "#22d3ee14", "#8b5cf614"),
                ("overlay_pressed", "#22d3ee20", "#8b5cf620"),
                ("divider", "#b8dde51a", "#c9c4ff1a"),
                ("accent", "#22d3ee", "#8b5cf6"),
                ("accent_hover", "#67e8f9", "#a78bfa"),
                ("success", "#34d399", "#2dd4bf"),
                ("info", "#a78bfa", "#f472b6"),
                ("focus", "#22d3ee", "#8b5cf6"),
                ("title_bar", "#0a151a", "#070b16"),
                ("card_background", "#101b21", "#101426"),
                ("card_border", "#1e343d", "#2a2a4a"),
                ("text_primary", "#f3fafc", "#f6f4ff"),
                ("text_secondary", "#b8cbd1", "#c8c5df"),
                ("text_muted", "#8299a2", "#8e8cae"),
            ];
            for (field, old, new) in shipped {
                let value = match field {
                    "background" => &mut self.theme.background,
                    "secondary_background" => &mut self.theme.secondary_background,
                    "sidebar_background" => &mut self.theme.sidebar_background,
                    "modal_background" => &mut self.theme.modal_background,
                    "drawer_background" => &mut self.theme.drawer_background,
                    "control_background" => &mut self.theme.control_background,
                    "overlay" => &mut self.theme.overlay,
                    "overlay_hover" => &mut self.theme.overlay_hover,
                    "overlay_pressed" => &mut self.theme.overlay_pressed,
                    "divider" => &mut self.theme.divider,
                    "accent" => &mut self.theme.accent,
                    "accent_hover" => &mut self.theme.accent_hover,
                    "success" => &mut self.theme.success,
                    "info" => &mut self.theme.info,
                    "focus" => &mut self.theme.focus,
                    "title_bar" => &mut self.theme.title_bar,
                    "card_background" => &mut self.theme.card_background,
                    "card_border" => &mut self.theme.card_border,
                    "text_primary" => &mut self.theme.text_primary,
                    "text_secondary" => &mut self.theme.text_secondary,
                    "text_muted" => &mut self.theme.text_muted,
                    _ => unreachable!(),
                };
                if value.eq_ignore_ascii_case(old) {
                    *value = new.to_owned();
                }
            }
            let previous_saved_colors = [
                "#22d3ee", "#34d399", "#fbbf24", "#a78bfa", "#fb7185", "#67e8f9", "#0d171d",
                "#1e343d", "#8299a2",
            ]
            .iter()
            .map(|color| color.to_string())
            .collect::<Vec<_>>();
            if self.theme.saved_colors == previous_saved_colors {
                self.theme.saved_colors = ThemeConfig::default().saved_colors;
            }
            let previous_gradients = [
                (135.0, "#22d3ee", "#0d171d"),
                (135.0, "#34d399", "#0a151a"),
                (135.0, "#fbbf24", "#101920"),
                (135.0, "#a78bfa", "#080d11"),
                (135.0, "#fb7185", "#1e343d"),
                (135.0, "#67e8f9", "#0b151b"),
            ];
            let gradients_match_previous_defaults = self.theme.saved_gradients.len()
                == previous_gradients.len()
                && self
                    .theme
                    .saved_gradients
                    .iter()
                    .zip(previous_gradients)
                    .all(|(gradient, (angle, start, end))| {
                        gradient.angle == angle
                            && gradient.start.eq_ignore_ascii_case(start)
                            && gradient.end.eq_ignore_ascii_case(end)
                    });
            if gradients_match_previous_defaults {
                self.theme.saved_gradients = ThemeConfig::default().saved_gradients;
            }
            self.config_version = 7;
        }
        if self.config_version < 8 {
            // Version 7 shipped the Aurora palette. Move untouched installs to
            // the OLED Pitch Black default while preserving genuinely custom
            // themes and the colour picker's saved swatches.
            let shipped_aurora = self.theme.active_preset_idx == 0
                && self.theme.background.eq_ignore_ascii_case("#070a14")
                && self
                    .theme
                    .secondary_background
                    .eq_ignore_ascii_case("#0b1222")
                && self
                    .theme
                    .sidebar_background
                    .eq_ignore_ascii_case("#080c18")
                && self.theme.modal_background.eq_ignore_ascii_case("#111428")
                && self
                    .theme
                    .drawer_background
                    .eq_ignore_ascii_case("#0a0918ee")
                && self
                    .theme
                    .control_background
                    .eq_ignore_ascii_case("#ffffff0d")
                && self.theme.overlay.eq_ignore_ascii_case("#ffffff0d")
                && self.theme.overlay_hover.eq_ignore_ascii_case("#8b5cf614")
                && self.theme.overlay_pressed.eq_ignore_ascii_case("#8b5cf620")
                && self.theme.divider.eq_ignore_ascii_case("#c9c4ff1a")
                && self.theme.accent.eq_ignore_ascii_case("#8b5cf6")
                && self.theme.accent_hover.eq_ignore_ascii_case("#a78bfa")
                && self.theme.success.eq_ignore_ascii_case("#2dd4bf")
                && self.theme.warning.eq_ignore_ascii_case("#fbbf24")
                && self.theme.info.eq_ignore_ascii_case("#f472b6")
                && self.theme.danger.eq_ignore_ascii_case("#fb7185")
                && self.theme.focus.eq_ignore_ascii_case("#8b5cf6")
                && self.theme.title_bar.eq_ignore_ascii_case("#070b16")
                && self.theme.card_background.eq_ignore_ascii_case("#101426")
                && self.theme.card_border.eq_ignore_ascii_case("#2a2a4a")
                && self.theme.text_primary.eq_ignore_ascii_case("#f6f4ff")
                && self.theme.text_secondary.eq_ignore_ascii_case("#c8c5df")
                && self.theme.text_muted.eq_ignore_ascii_case("#8e8cae")
                && self.theme.skeleton_base.eq_ignore_ascii_case("#ffffff1a")
                && self
                    .theme
                    .skeleton_shimmer
                    .eq_ignore_ascii_case("#ffffff26");
            if shipped_aurora {
                let font_family = std::mem::take(&mut self.theme.font_family);
                let saved_colors = std::mem::take(&mut self.theme.saved_colors);
                let saved_gradients = std::mem::take(&mut self.theme.saved_gradients);
                self.theme = ThemeConfig::default();
                self.theme.font_family = font_family;
                self.theme.saved_colors = saved_colors;
                self.theme.saved_gradients = saved_gradients;
            }
            // Profiles created before the native caption followed the theme
            // still carry the navy default. Align them with OLED black.
            if self.theme.active_preset_idx == 13
                && self.theme.title_bar.eq_ignore_ascii_case("#070b16")
            {
                self.theme.title_bar = "#000000".to_string();
            }
            self.config_version = 8;
        }
        if self.config_version < 9 {
            // This release moves the untouched OLED default to the neutral
            // console palette and enables the living-room shell by default.
            // Custom palettes and saved swatches are preserved.
            let shipped_oled = self.theme.active_preset_idx == 13
                && self.theme.background.eq_ignore_ascii_case("#000000")
                && self
                    .theme
                    .secondary_background
                    .eq_ignore_ascii_case("#121212")
                && self.theme.accent.eq_ignore_ascii_case("#a855f7")
                && self.theme.focus.eq_ignore_ascii_case("#a855f7")
                && self.theme.card_background.eq_ignore_ascii_case("#181818")
                && self.theme.card_border.eq_ignore_ascii_case("#282828")
                && self.theme.text_primary.eq_ignore_ascii_case("#ffffff");
            if shipped_oled {
                let font_family = std::mem::take(&mut self.theme.font_family);
                let saved_colors = std::mem::take(&mut self.theme.saved_colors);
                let saved_gradients = std::mem::take(&mut self.theme.saved_gradients);
                self.theme = ThemeConfig::default();
                self.theme.font_family = font_family;
                self.theme.saved_colors = saved_colors;
                self.theme.saved_gradients = saved_gradients;
            }
            self.living_room_mode = true;
            self.esc_exit_fullscreen = true;
            self.config_version = 9;
        }
        if self.config_version < 10 {
            // This release restores the OLED Pitch Black palette as the
            // default. Only an untouched Console Graphite install is moved;
            // every custom palette and saved swatch is preserved.
            let shipped_graphite = self.theme.active_preset_idx == 14
                && self.theme.background.eq_ignore_ascii_case("#08090b")
                && self
                    .theme
                    .secondary_background
                    .eq_ignore_ascii_case("#101216")
                && self
                    .theme
                    .sidebar_background
                    .eq_ignore_ascii_case("#0d0f12d9")
                && self.theme.modal_background.eq_ignore_ascii_case("#15181d")
                && self
                    .theme
                    .drawer_background
                    .eq_ignore_ascii_case("#101216ee")
                && self.theme.accent.eq_ignore_ascii_case("#64748b")
                && self.theme.focus.eq_ignore_ascii_case("#e8eaed")
                && self.theme.card_background.eq_ignore_ascii_case("#15181d")
                && self.theme.card_border.eq_ignore_ascii_case("#2a2f38")
                && self.theme.text_primary.eq_ignore_ascii_case("#f7f8fa")
                && self.theme.text_secondary.eq_ignore_ascii_case("#b6bdc8")
                && self.theme.text_muted.eq_ignore_ascii_case("#7d8694");
            if shipped_graphite {
                let font_family = std::mem::take(&mut self.theme.font_family);
                let saved_colors = std::mem::take(&mut self.theme.saved_colors);
                let saved_gradients = std::mem::take(&mut self.theme.saved_gradients);
                self.theme = ThemeConfig::default();
                self.theme.font_family = font_family;
                self.theme.saved_colors = saved_colors;
                self.theme.saved_gradients = saved_gradients;
            }
            self.config_version = 10;
        }
        if self.config_version < 11 {
            // Align the shipped default with the official SENZO brand (cyan on
            // navy). Only the untouched violet OLED default is moved; a custom
            // palette or saved swatches are preserved verbatim.
            let shipped_violet_default = self.theme.active_preset_idx == 13
                && self.theme.background.eq_ignore_ascii_case("#000000")
                && self
                    .theme
                    .secondary_background
                    .eq_ignore_ascii_case("#121212")
                && self.theme.accent.eq_ignore_ascii_case("#a855f7")
                && self.theme.focus.eq_ignore_ascii_case("#a855f7")
                && self.theme.card_background.eq_ignore_ascii_case("#181818")
                && self.theme.card_border.eq_ignore_ascii_case("#282828")
                && self.theme.text_primary.eq_ignore_ascii_case("#ffffff");
            if shipped_violet_default {
                let font_family = std::mem::take(&mut self.theme.font_family);
                let saved_colors = std::mem::take(&mut self.theme.saved_colors);
                let saved_gradients = std::mem::take(&mut self.theme.saved_gradients);
                self.theme = ThemeConfig::default();
                self.theme.font_family = font_family;
                self.theme.saved_colors = saved_colors;
                self.theme.saved_gradients = saved_gradients;
            }
            self.config_version = 11;
        }
        self.config_version != original_version
    }
}

pub async fn init_config() {
    let mut config = AppConfig::default();

    // 1. Try to load from database settings table
    let mut loaded_from_db = false;
    if let Ok(conn) = crate::db::get_conn().await
        && let Ok(mut rows) = conn
            .query("SELECT value FROM settings WHERE key = 'app_config'", ())
            .await
        && let Ok(Some(row)) = rows.next().await
        && let Ok(val_str) = row.get::<String>(0)
        && let Ok(parsed) = serde_json::from_str::<AppConfig>(&val_str)
    {
        config = parsed;
        loaded_from_db = true;
    }

    // A clean install starts from database-backed defaults. Legacy working-
    // directory files are intentionally left untouched for manual recovery.
    if !loaded_from_db
        && let Ok(conn) = crate::db::get_conn().await
        && let Ok(serialized) = serde_json::to_string(&config)
    {
        let _ = conn
            .execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES ('app_config', ?)",
                [serialized],
            )
            .await;
    }

    let migrated = config.migrate();
    if migrated
        && loaded_from_db
        && let Ok(conn) = crate::db::get_conn().await
        && let Ok(serialized) = serde_json::to_string(&config)
    {
        let _ = conn
            .execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES ('app_config', ?)",
                [serialized],
            )
            .await;
    }

    let _ = APP_CONFIG.set(RwLock::new(config));
}

pub fn load_config() -> AppConfig {
    if let Some(lock) = APP_CONFIG.get()
        && let Ok(guard) = lock.read()
    {
        return guard.clone();
    }
    AppConfig::default()
}

pub fn with_config<R>(read: impl FnOnce(&AppConfig) -> R) -> R {
    if let Some(lock) = APP_CONFIG.get()
        && let Ok(config) = lock.read()
    {
        return read(&config);
    }
    read(&AppConfig::default())
}

pub fn save_config(config: &AppConfig) {
    if let Some(lock) = APP_CONFIG.get()
        && let Ok(mut guard) = lock.write()
    {
        *guard = config.clone();
    }

    let config_cloned = config.clone();
    tokio::spawn(async move {
        if let Ok(conn) = crate::db::get_conn().await
            && let Ok(serialized) = serde_json::to_string(&config_cloned)
        {
            let _ = conn
                .execute(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES ('app_config', ?)",
                    [serialized],
                )
                .await;
        }
    });
}

pub async fn save_config_async(config: &AppConfig) -> anyhow::Result<()> {
    if let Some(lock) = APP_CONFIG.get()
        && let Ok(mut guard) = lock.write()
    {
        *guard = config.clone();
    }
    let serialized = serde_json::to_string(config)?;
    let conn = crate::db::get_conn().await?;
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES ('app_config', ?)",
        [serialized],
    )
    .await?;
    Ok(())
}

pub fn parse_color(hex: &str) -> Option<slint::Color> {
    let hex = hex.trim_start_matches('#');
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(slint::Color::from_rgb_u8(r, g, b))
    } else if hex.len() == 8 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
        Some(slint::Color::from_argb_u8(a, r, g, b))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legacy_config() -> AppConfig {
        let mut config = AppConfig {
            config_version: 0,
            ..Default::default()
        };
        config.theme.background = "#08070d".to_string();
        config.theme.sidebar_background = "#13111f".to_string();
        config.theme.accent = "#7B5BF5".to_string();
        config.theme.card_background = "#1a1829".to_string();
        config.theme.card_border = "#2c2842".to_string();
        config.theme.text_primary = "#ffffff".to_string();
        config.theme.text_secondary = "#8d8a9f".to_string();
        config
    }

    #[test]
    fn motion_defaults_on_and_can_be_disabled() {
        assert!(AppConfig::default().motion_enabled);

        // A configuration stored before the field existed keeps motion on.
        let stored_before_field: AppConfig = {
            let mut value = serde_json::to_value(AppConfig::default()).unwrap();
            value
                .as_object_mut()
                .unwrap()
                .remove("motion_enabled")
                .expect("default config carries the field");
            serde_json::from_value(value).unwrap()
        };
        assert!(stored_before_field.motion_enabled);

        let mut config = AppConfig::default();
        config.motion_enabled = false;
        let round_trip: AppConfig =
            serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert!(!round_trip.motion_enabled);
    }

    #[test]
    fn migrates_generated_legacy_theme_to_official_defaults() {
        let mut config = legacy_config();

        assert!(config.migrate());
        assert_eq!(config.config_version, 11);
        assert_eq!(config.theme.background, "#05070b");
        assert_eq!(config.theme.secondary_background, "#0a0f18");
        assert_eq!(config.theme.success, "#34d399");
    }

    #[test]
    fn preserves_custom_theme_during_version_migration() {
        let mut config = legacy_config();
        config.theme.accent = "#ff3366".to_string();

        assert!(config.migrate());
        assert_eq!(config.config_version, 11);
        assert_eq!(config.theme.background, "#070a14");
        assert_eq!(config.theme.accent, "#ff3366");
    }

    #[test]
    fn fills_new_semantic_theme_slots_when_reading_old_json() {
        let config: AppConfig = serde_json::from_str(
            r##"{
                "server_url": "http://127.0.0.1:11470",
                "theme": {
                    "background": "#111111",
                    "accent": "#abcdef"
                }
            }"##,
        )
        .expect("old config should deserialize with semantic defaults");

        assert_eq!(config.theme.background, "#111111");
        assert_eq!(config.theme.accent, "#abcdef");
        assert_eq!(config.theme.drawer_background, "#0a0f18ee");
        assert_eq!(config.theme.text_muted, "#6f7c8f");
    }

    #[test]
    fn old_thumbfast_setting_deserializes_under_the_new_name() {
        let config: AppConfig = serde_json::from_str(r#"{"thumbfast_enabled":false}"#)
            .expect("legacy thumbnail setting should deserialize");
        assert!(!config.thumbnail_previews_enabled);
    }

    #[test]
    fn thumbnail_setting_serializes_only_the_new_name() {
        let serialized = serde_json::to_string(&AppConfig::default()).expect("serialize config");
        assert!(serialized.contains("thumbnail_previews_enabled"));
        assert!(!serialized.contains("thumbfast_enabled"));
    }

    fn version_eight_oled_config() -> AppConfig {
        let mut config = AppConfig {
            config_version: 8,
            ..Default::default()
        };
        config.theme.active_preset_idx = 13;
        config.theme.background = "#000000".to_string();
        config.theme.secondary_background = "#121212".to_string();
        config.theme.accent = "#a855f7".to_string();
        config.theme.focus = "#a855f7".to_string();
        config.theme.card_background = "#181818".to_string();
        config.theme.card_border = "#282828".to_string();
        config.theme.text_primary = "#ffffff".to_string();
        config
    }

    #[test]
    fn migrates_the_untouched_oled_theme_back_through_console_graphite() {
        let mut config = version_eight_oled_config();

        assert!(config.migrate());
        assert_eq!(config.config_version, 11);
        assert_eq!(config.theme.active_preset_idx, 0);
        assert_eq!(config.theme.background, "#05070b");
        assert_eq!(config.theme.accent, "#3ad7f2");
        assert!(config.living_room_mode);
        assert!(config.esc_exit_fullscreen);
    }

    #[test]
    fn migrates_the_untouched_console_graphite_theme_to_brand() {
        let mut config = AppConfig {
            config_version: 9,
            ..Default::default()
        };
        config.theme.active_preset_idx = 14;
        config.theme.background = "#08090b".to_string();
        config.theme.secondary_background = "#101216".to_string();
        config.theme.sidebar_background = "#0d0f12d9".to_string();
        config.theme.modal_background = "#15181d".to_string();
        config.theme.drawer_background = "#101216ee".to_string();
        config.theme.accent = "#64748b".to_string();
        config.theme.focus = "#e8eaed".to_string();
        config.theme.card_background = "#15181d".to_string();
        config.theme.card_border = "#2a2f38".to_string();
        config.theme.text_primary = "#f7f8fa".to_string();
        config.theme.text_secondary = "#b6bdc8".to_string();
        config.theme.text_muted = "#7d8694".to_string();

        assert!(config.migrate());
        assert_eq!(config.config_version, 11);
        assert_eq!(config.theme.active_preset_idx, 0);
        assert_eq!(config.theme.background, "#05070b");
        assert_eq!(config.theme.accent, "#3ad7f2");
        assert_eq!(config.theme.card_background, "#0d1420");
    }

    #[test]
    fn preserves_a_custom_palette_while_enabling_the_console_shell() {
        let mut config = version_eight_oled_config();
        config.theme.accent = "#ff3366".to_string();
        config.theme.focus = "#ff3366".to_string();

        assert!(config.migrate());
        assert_eq!(config.config_version, 11);
        assert_eq!(config.theme.background, "#000000");
        assert_eq!(config.theme.accent, "#ff3366");
        assert!(config.living_room_mode);
        assert!(config.esc_exit_fullscreen);
    }
}
