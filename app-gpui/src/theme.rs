//! SENZO semantic palette and geometry tokens, mirrored from
//! `app/ui/theme.slint` so the GPUI shell keeps the existing navy/cyan identity
//! instead of inventing a new one.
// Design tokens mirror `theme.slint`; not every token is consumed on every page.
#![allow(dead_code)]

pub const BACKGROUND: u32 = 0x05070B;
pub const SECONDARY_BACKGROUND: u32 = 0x0A0F18;
pub const CARD_BACKGROUND: u32 = 0x0D1420;
pub const CARD_BORDER: u32 = 0x1D2836;
pub const SURFACE_RAISED: u32 = 0x16161B;

pub const TEXT_PRIMARY: u32 = 0xE9EEF7;
pub const TEXT_SECONDARY: u32 = 0x97A4B8;
pub const TEXT_MUTED: u32 = 0x6F7C8F;

pub const ACCENT: u32 = 0x3AD7F2;
pub const ACCENT_HOVER: u32 = 0x17A8C4;
pub const ACCENT_CONTRAST: u32 = 0x05070B;
/// Visible keyboard-focus outline, tuned to remain distinct from the accent fill.
pub const FOCUS_RING: u32 = 0xB6F2FF;
pub const VIOLET: u32 = 0x8F80F8;
pub const SUCCESS: u32 = 0x34D399;
pub const WARNING: u32 = 0xFBBF24;
pub const DANGER: u32 = 0xFB7185;

/// Translucent white overlays, stored as RGBA so `rgba()` can consume them.
pub const OVERLAY: u32 = 0xFFFFFF14;
pub const OVERLAY_HOVER: u32 = 0xFFFFFF24;
pub const DIVIDER: u32 = 0xFFFFFF1F;
pub const SCRIM: u32 = 0x000000A6;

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
