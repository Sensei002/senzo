//! SENZO semantic palette and geometry tokens, mirrored from
//! `app/ui/theme.slint` so the GPUI shell keeps the existing navy/cyan identity
//! instead of inventing a new one.
// Design tokens mirror `theme.slint`; not every token is consumed on every page.
#![allow(dead_code)]

use std::sync::{OnceLock, RwLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemePalette {
    pub background: u32,
    pub secondary_background: u32,
    pub card_background: u32,
    pub card_border: u32,
    pub surface_raised: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_contrast: u32,
    pub focus_ring: u32,
    pub violet: u32,
    pub success: u32,
    pub warning: u32,
    pub danger: u32,
    pub overlay: u32,
    pub overlay_hover: u32,
    pub divider: u32,
    pub scrim: u32,
}

pub const DARK: ThemePalette = ThemePalette {
    background: 0x05070B,
    secondary_background: 0x0A0F18,
    card_background: 0x0D1420,
    card_border: 0x1D2836,
    surface_raised: 0x16161B,
    text_primary: 0xE9EEF7,
    text_secondary: 0x97A4B8,
    text_muted: 0x6F7C8F,
    accent: 0x3AD7F2,
    accent_hover: 0x17A8C4,
    accent_contrast: 0x05070B,
    focus_ring: 0xB6F2FF,
    violet: 0x8F80F8,
    success: 0x34D399,
    warning: 0xFBBF24,
    danger: 0xFB7185,
    overlay: 0xFFFFFF14,
    overlay_hover: 0xFFFFFF24,
    divider: 0xFFFFFF1F,
    scrim: 0x000000A6,
};

pub const LIGHT: ThemePalette = ThemePalette {
    background: 0xF4F7FB,
    secondary_background: 0xEAF0F8,
    card_background: 0xFFFFFF,
    card_border: 0xD7E2EF,
    surface_raised: 0xEEF3F9,
    text_primary: 0x121826,
    text_secondary: 0x4F5F75,
    text_muted: 0x708099,
    accent: 0x0EA5C6,
    accent_hover: 0x0284A8,
    accent_contrast: 0xF7FCFF,
    focus_ring: 0x0EA5C6,
    violet: 0x7C6EF2,
    success: 0x16A34A,
    warning: 0xD97706,
    danger: 0xE11D48,
    overlay: 0x00000010,
    overlay_hover: 0x0000001A,
    divider: 0x0000001A,
    scrim: 0x00000066,
};

pub const AMOLED: ThemePalette = ThemePalette {
    background: 0x000000,
    secondary_background: 0x05070B,
    card_background: 0x0A0D12,
    card_border: 0x1A2230,
    surface_raised: 0x10141C,
    text_primary: 0xF2F6FC,
    text_secondary: 0x9AA8BC,
    text_muted: 0x6F7C8F,
    accent: 0x3AD7F2,
    accent_hover: 0x17A8C4,
    accent_contrast: 0x000000,
    focus_ring: 0xB6F2FF,
    violet: 0x8F80F8,
    success: 0x34D399,
    warning: 0xFBBF24,
    danger: 0xFB7185,
    overlay: 0xFFFFFF10,
    overlay_hover: 0xFFFFFF20,
    divider: 0xFFFFFF1A,
    scrim: 0x000000B3,
};

fn runtime_theme() -> &'static RwLock<ThemePalette> {
    static THEME: OnceLock<RwLock<ThemePalette>> = OnceLock::new();
    THEME.get_or_init(|| RwLock::new(DARK))
}

pub fn current() -> ThemePalette {
    *runtime_theme()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn set_palette(palette: ThemePalette) {
    *runtime_theme()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = palette;
}

pub fn set_preset(name: &str) -> bool {
    let palette = match name.trim().to_ascii_lowercase().as_str() {
        "dark" => DARK,
        "light" => LIGHT,
        "amoled" | "amoled black" => AMOLED,
        _ => return false,
    };
    set_palette(palette);
    true
}

pub fn background() -> u32 {
    current().background
}
pub fn secondary_background() -> u32 {
    current().secondary_background
}
pub fn card_background() -> u32 {
    current().card_background
}
pub fn card_border() -> u32 {
    current().card_border
}
pub fn surface_raised() -> u32 {
    current().surface_raised
}
pub fn text_primary() -> u32 {
    current().text_primary
}
pub fn text_secondary() -> u32 {
    current().text_secondary
}
pub fn text_muted() -> u32 {
    current().text_muted
}
pub fn accent() -> u32 {
    current().accent
}
pub fn accent_hover() -> u32 {
    current().accent_hover
}
pub fn accent_contrast() -> u32 {
    current().accent_contrast
}
pub fn focus_ring() -> u32 {
    current().focus_ring
}
pub fn violet() -> u32 {
    current().violet
}
pub fn success() -> u32 {
    current().success
}
pub fn warning() -> u32 {
    current().warning
}
pub fn danger() -> u32 {
    current().danger
}
pub fn overlay() -> u32 {
    current().overlay
}
pub fn overlay_hover() -> u32 {
    current().overlay_hover
}
pub fn divider() -> u32 {
    current().divider
}
pub fn scrim() -> u32 {
    current().scrim
}

/// Shell geometry (logical pixels).
pub const SIDEBAR_WIDTH: f32 = 236.0;
pub const TOPBAR_HEIGHT: f32 = 64.0;
pub const TAB_HEIGHT: f32 = 38.0;
pub const POSTER_WIDTH: f32 = 150.0;
pub const POSTER_HEIGHT: f32 = 220.0;
pub const LANDSCAPE_WIDTH: f32 = 260.0;
pub const LANDSCAPE_HEIGHT: f32 = 146.0;
pub const RADIUS_CARD: f32 = 12.0;
pub const RADIUS_CONTROL: f32 = 8.0;

/// Motion contract (milliseconds), matching the Slint motion tokens.
pub const MOTION_FAST_MS: u64 = 140;
pub const MOTION_CONTROL_MS: u64 = 240;
pub const MOTION_PANEL_MS: u64 = 340;
pub const MOTION_FADE_IN_MS: u64 = 380;
pub const HERO_ROTATION_MS: u64 = 6_000;
pub const TOAST_DURATION_MS: u64 = 4_500;
