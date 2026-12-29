//! Reusable GPUI presentation primitives using the official SENZO theme tokens.
#![allow(dead_code)]

use gpui::{
    Div, FocusHandle, FontWeight, ObjectFit, SharedString, Stateful, div, img, prelude::*, px,
    relative, rgb, rgba,
};

use crate::{services::snapshot::MediaCard, theme};

pub fn panel() -> Div {
    div()
        .w_full()
        .rounded(px(theme::RADIUS_CARD))
        .bg(rgb(theme::card_background()))
        .border_1()
        .border_color(rgb(theme::card_border()))
}

pub fn elevated_panel() -> Div {
    div()
        .w_full()
        .rounded(px(theme::RADIUS_CARD))
        .bg(rgb(theme::surface_raised()))
        .border_1()
        .border_color(rgb(theme::card_border()))
}

fn button(
    id: SharedString,
    label: SharedString,
    background: u32,
    hover: u32,
    foreground: u32,
    border: u32,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(16.0))
        .py(px(9.0))
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(rgb(background))
        .border_1()
        .border_color(rgb(border))
        .cursor_pointer()
        .tab_index(0)
        .hover(move |style| style.bg(rgb(hover)).opacity(0.96))
        .active(move |style| style.bg(rgb(hover)).opacity(0.82))
        .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(foreground))
        .child(label)
}

pub fn primary_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    button(
        id.into(),
        label.into(),
        theme::accent(),
        theme::accent_hover(),
        theme::accent_contrast(),
        theme::accent(),
    )
}

pub fn secondary_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    button(
        id.into(),
        label.into(),
        theme::surface_raised(),
        theme::card_background(),
        theme::text_primary(),
        theme::card_border(),
    )
}

pub fn outline_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    button(
        id.into(),
        label.into(),
        theme::card_background(),
        theme::surface_raised(),
        theme::text_primary(),
        theme::accent(),
    )
}

pub fn danger_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    button(
        id.into(),
        label.into(),
        theme::card_background(),
        theme::surface_raised(),
        theme::danger(),
        theme::danger(),
    )
}

pub fn ghost_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    button(
        id.into(),
        label.into(),
        theme::card_background(),
        theme::surface_raised(),
        theme::text_secondary(),
        theme::card_border(),
    )
}

/// Pill-shaped action button used in hero panels and modal footers.
pub fn pill_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    primary: bool,
) -> Stateful<Div> {
    let (background, hover, foreground, border) = if primary {
        (
            theme::accent(),
            theme::accent_hover(),
            theme::accent_contrast(),
            theme::accent(),
        )
    } else {
        (
            theme::card_background(),
            theme::surface_raised(),
            theme::text_primary(),
            theme::text_secondary(),
        )
    };
    div()
        .id(id.into())
        .px(px(24.0))
        .py(px(10.0))
        .rounded_full()
        .bg(rgb(background))
        .border_1()
        .border_color(rgb(border))
        .cursor_pointer()
        .tab_index(0)
        .hover(move |style| style.bg(rgb(hover)).opacity(0.96))
        .active(move |style| style.bg(rgb(hover)).opacity(0.82))
        .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
        .text_size(px(14.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(foreground))
        .child(label.into())
}

/// Small rounded filter/option chip.
pub fn chip(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .px(px(14.0))
        .py(px(6.0))
        .rounded_full()
        .bg(rgb(if selected {
            theme::accent()
        } else {
            theme::surface_raised()
        }))
        .border_1()
        .border_color(rgb(if selected {
            theme::accent()
        } else {
            theme::card_border()
        }))
        .cursor_pointer()
        .tab_index(0)
        .hover(|style| {
            if selected {
                style.bg(rgb(theme::accent_hover())).opacity(0.96)
            } else {
                style.bg(rgb(theme::card_background())).opacity(0.96)
            }
        })
        .active(|style| style.bg(rgb(theme::accent_hover())).opacity(0.82))
        .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
        .text_size(px(12.0))
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(rgb(if selected {
            theme::accent_contrast()
        } else {
            theme::text_secondary()
        }))
        .child(label.into())
}

/// Primary navigation pill in the top tab rail.
pub fn tab_pill(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    accessible_label: impl Into<SharedString>,
    selected: bool,
    compact: bool,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .items_center()
        .justify_center()
        .h(px(theme::TAB_HEIGHT))
        .rounded_full()
        .bg(rgb(if selected {
            theme::accent()
        } else {
            theme::surface_raised()
        }))
        .border_1()
        .border_color(rgb(if selected {
            theme::accent()
        } else {
            theme::card_border()
        }))
        .cursor_pointer()
        .tab_index(0)
        .aria_label(accessible_label)
        .hover(|style| {
            if selected {
                style.bg(rgb(theme::accent_hover())).opacity(0.96)
            } else {
                style.bg(rgb(theme::card_background())).opacity(0.96)
            }
        })
        .active(|style| style.bg(rgb(theme::accent_hover())).opacity(0.82))
        .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
        .text_size(px(if compact { 10.5 } else { 13.0 }))
        .truncate()
        .font_weight(if selected {
            FontWeight::BOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(rgb(if selected {
            theme::accent_contrast()
        } else {
            theme::text_secondary()
        }))
        .child(label.into())
}

/// Styled text input shell. Callers attach focus/key handling.
/// Styled text input shell. Callers attach focus/key handling.
pub fn text_input_shell(
    id: impl Into<SharedString>,
    value: &str,
    placeholder: &str,
    focused: bool,
    focus: &FocusHandle,
) -> Stateful<Div> {
    text_input_shell_with_state(id, value, placeholder, focused, false, focus)
}

/// Text input shell with a semantic invalid state for form validation.
pub fn text_input_shell_with_state(
    id: impl Into<SharedString>,
    value: &str,
    placeholder: &str,
    focused: bool,
    invalid: bool,
    focus: &FocusHandle,
) -> Stateful<Div> {
    let border = if invalid {
        theme::danger()
    } else if focused {
        theme::accent()
    } else {
        theme::card_border()
    };
    div()
        .id(id.into())
        .track_focus(focus)
        .tab_index(0)
        .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .min_w(px(0.0))
        .px(px(12.0))
        .py(px(9.0))
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(rgb(theme::surface_raised()))
        .border_1()
        .border_color(rgb(border))
        .cursor_text()
        .text_size(px(13.0))
        .text_color(rgb(if value.is_empty() {
            theme::text_muted()
        } else {
            theme::text_primary()
        }))
        .child(if value.is_empty() {
            placeholder.to_owned()
        } else {
            value.to_owned()
        })
}

pub fn toggle_switch(on: bool) -> Div {
    div()
        .w(px(40.0))
        .h(px(22.0))
        .flex_none()
        .rounded_full()
        .bg(rgb(if on {
            theme::success()
        } else {
            theme::card_border()
        }))
        .p(px(2.0))
        .flex()
        .items_center()
        .when(on, |row| row.justify_end())
        .child(
            div()
                .size(px(18.0))
                .rounded_full()
                .bg(rgb(theme::text_primary())),
        )
}

pub fn section_heading(title: impl Into<SharedString>, status: impl Into<SharedString>) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(18.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::text_primary()))
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(rgb(theme::text_muted()))
                .child(status.into()),
        )
}

/// A visibly disabled action. Disabled controls are deliberately not tab stops
/// and have no click handler to prevent keyboard or pointer activation.
pub fn disabled_button(label: impl Into<SharedString>) -> Div {
    div()
        .px(px(16.0))
        .py(px(9.0))
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(rgb(theme::card_background()))
        .border_1()
        .border_color(rgb(theme::card_border()))
        .opacity(0.45)
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::text_muted()))
        .child(label.into())
}

/// Error text for form controls, using the shared semantic danger token.
pub fn input_error(message: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(11.0))
        .text_color(rgb(theme::danger()))
        .child(message.into())
}

/// Poster/landscape media card with progress, watched and new-video badges.
pub fn poster_card(
    id: impl Into<SharedString>,
    card: &MediaCard,
    width: f32,
    height: f32,
) -> Stateful<Div> {
    let art_url = card.poster.clone().or_else(|| card.background.clone());
    let mut artwork = div()
        .relative()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .rounded(px(theme::RADIUS_CARD))
        .overflow_hidden()
        .bg(rgb(theme::surface_raised()))
        .border_1()
        .border_color(rgb(theme::card_border()));
    artwork = if let Some(url) = art_url {
        artwork.child(img(url).size_full().object_fit(ObjectFit::Cover))
    } else {
        artwork.child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.0))
                .text_color(rgb(theme::text_muted()))
                .child("No artwork"),
        )
    };
    if let Some(progress) = card.progress {
        artwork = artwork.child(
            div()
                .absolute()
                .bottom(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .h(px(4.0))
                .bg(rgb(theme::card_background()))
                .child(
                    div()
                        .w(relative(progress.clamp(0.0, 1.0)))
                        .h_full()
                        .bg(rgb(theme::accent())),
                ),
        );
    }
    if card.is_watched {
        artwork = artwork.child(
            div()
                .absolute()
                .top(px(8.0))
                .left(px(8.0))
                .px(px(6.0))
                .py(px(2.0))
                .rounded_full()
                .bg(rgb(theme::success()))
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::accent_contrast()))
                .child("WATCHED"),
        );
    }
    if card.new_videos > 0 {
        artwork = artwork.child(
            div()
                .absolute()
                .top(px(8.0))
                .right(px(8.0))
                .px(px(6.0))
                .py(px(2.0))
                .rounded_full()
                .bg(rgb(theme::accent()))
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::accent_contrast()))
                .child(format!("+{}", card.new_videos)),
        );
    }

    let meta_line = match (&card.release_info, &card.imdb_rating) {
        (Some(release), Some(rating)) => format!("{release} Â· IMDb {rating}"),
        (Some(release), None) => release.clone(),
        (None, Some(rating)) => format!("IMDb {rating}"),
        (None, None) => card.media_type.clone(),
    };

    div()
        .id(id.into())
        .w(px(width))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .cursor_pointer()
        .tab_index(0)
        .rounded(px(theme::RADIUS_CARD))
        .p(px(4.0))
        .hover(|style| style.opacity(0.96).bg(rgb(theme::surface_raised())))
        .active(|style| style.opacity(0.82).bg(rgb(theme::card_background())))
        .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
        .child(artwork)
        .child(
            div()
                .w_full()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(theme::text_primary()))
                .truncate()
                .child(card.name.clone()),
        )
        .child(
            div()
                .w_full()
                .text_size(px(11.0))
                .text_color(rgb(theme::text_muted()))
                .truncate()
                .child(meta_line),
        )
}

pub fn skeleton_block(prefix: &str, index: usize, width: f32, height: f32) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("{prefix}-{index}")))
        .w(px(width))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .w(px(width))
                .h(px(height))
                .rounded(px(theme::RADIUS_CARD))
                .bg(rgb(theme::card_background()))
                .border_1()
                .border_color(rgb(theme::card_border())),
        )
        .child(
            div()
                .w(px(width * 0.7))
                .h(px(11.0))
                .rounded(px(4.0))
                .bg(rgb(theme::card_background())),
        )
}

pub fn skeleton_row(prefix: &str, count: usize, width: f32, height: f32) -> Div {
    let mut row = div().w_full().flex().gap(px(14.0));
    for index in 0..count {
        row = row.child(skeleton_block(prefix, index, width, height));
    }
    row
}

pub fn state_panel(title: &str, message: &str, tone: u32) -> Div {
    panel()
        .p(px(20.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(tone))
                .child(title.to_owned()),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(theme::text_secondary()))
                .child(message.to_owned()),
        )
}

pub fn badge(label: impl Into<SharedString>, tone: u32) -> Div {
    div()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(6.0))
        .bg(rgba(theme::overlay()))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(tone))
        .child(label.into())
}

pub fn divider() -> Div {
    div().w_full().h(px(1.0)).bg(rgba(theme::divider()))
}
