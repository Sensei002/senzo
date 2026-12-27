//! Reusable GPUI presentation primitives using the official SENZO theme tokens.

use gpui::{Div, FontWeight, ObjectFit, SharedString, Stateful, div, img, prelude::*, px, rgb};

use crate::{services::snapshot::MediaCard, theme};

pub fn panel() -> Div {
    div()
        .w_full()
        .rounded_lg()
        .bg(rgb(theme::CARD_BACKGROUND))
        .border_1()
        .border_color(rgb(theme::CARD_BORDER))
}

pub fn action_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    primary: bool,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .self_start()
        .px_4()
        .py_2()
        .rounded_md()
        .bg(if primary {
            rgb(theme::ACCENT)
        } else {
            rgb(theme::SURFACE_RAISED)
        })
        .border_1()
        .border_color(if primary {
            rgb(theme::ACCENT)
        } else {
            rgb(theme::CARD_BORDER)
        })
        .cursor_pointer()
        .hover(|style| {
            style.bg(if primary {
                rgb(theme::ACCENT_HOVER)
            } else {
                rgb(theme::CARD_BACKGROUND)
            })
        })
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if primary {
            rgb(theme::ACCENT_CONTRAST)
        } else {
            rgb(theme::TEXT_PRIMARY)
        })
        .child(label.into())
}

pub fn filter_chip(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .self_start()
        .px_3()
        .py_1()
        .rounded_md()
        .bg(if selected {
            rgb(theme::ACCENT)
        } else {
            rgb(theme::SURFACE_RAISED)
        })
        .border_1()
        .border_color(if selected {
            rgb(theme::ACCENT)
        } else {
            rgb(theme::CARD_BORDER)
        })
        .cursor_pointer()
        .hover(|style| style.bg(rgb(theme::CARD_BACKGROUND)))
        .text_xs()
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(if selected {
            rgb(theme::ACCENT_CONTRAST)
        } else {
            rgb(theme::TEXT_SECONDARY)
        })
        .child(label.into())
}

pub fn section_heading(title: impl Into<SharedString>, status: impl Into<SharedString>) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::TEXT_PRIMARY))
                .child(title.into()),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(theme::TEXT_MUTED))
                .child(status.into()),
        )
}

pub fn poster_card(id: impl Into<SharedString>, card: &MediaCard) -> Stateful<Div> {
    let poster_body: Div = if let Some(url) = card.poster.clone() {
        div()
            .size_full()
            .child(img(url).size_full().object_fit(ObjectFit::Cover))
    } else {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(rgb(theme::TEXT_MUTED))
            .child("No poster")
    };

    let mut result = div()
        .id(id.into())
        .w(px(theme::POSTER_WIDTH))
        .flex_none()
        .flex()
        .flex_col()
        .gap_2()
        .cursor_pointer()
        .hover(|style| style.opacity(0.92))
        .child(
            div()
                .w(px(theme::POSTER_WIDTH))
                .h(px(theme::POSTER_HEIGHT))
                .rounded_md()
                .overflow_hidden()
                .bg(rgb(theme::SURFACE_RAISED))
                .border_1()
                .border_color(rgb(theme::CARD_BORDER))
                .child(poster_body),
        );
    if let Some(progress) = card.progress {
        result = result.child(
            div()
                .w_full()
                .h(px(4.0))
                .rounded_md()
                .bg(rgb(theme::CARD_BACKGROUND))
                .child(
                    div()
                        .w(gpui::relative(progress.clamp(0.0, 1.0)))
                        .h_full()
                        .rounded_md()
                        .bg(rgb(theme::ACCENT)),
                ),
        );
    }
    result
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(theme::TEXT_PRIMARY))
                .truncate()
                .child(card.name.clone()),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(theme::TEXT_MUTED))
                .truncate()
                .child(match (&card.release_info, &card.imdb_rating) {
                    (Some(release), Some(rating)) => format!("{release} · {rating}"),
                    (Some(release), None) => release.clone(),
                    (None, Some(rating)) => format!("IMDb {rating}"),
                    (None, None) => card.media_type.clone(),
                }),
        )
}

pub fn skeleton_row(prefix: &str, count: usize) -> Div {
    let mut row = div().w_full().flex().gap_3();
    for index in 0..count {
        row = row.child(
            div()
                .id(SharedString::from(format!("{prefix}-{index}")))
                .w(px(theme::POSTER_WIDTH))
                .flex_none()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .w(px(theme::POSTER_WIDTH))
                        .h(px(theme::POSTER_HEIGHT))
                        .rounded_md()
                        .bg(rgb(theme::CARD_BACKGROUND))
                        .border_1()
                        .border_color(rgb(theme::CARD_BORDER)),
                )
                .child(
                    div()
                        .w(px(110.0))
                        .h(px(12.0))
                        .rounded_md()
                        .bg(rgb(theme::CARD_BACKGROUND)),
                ),
        );
    }
    row
}

pub fn state_panel(title: &str, message: &str, tone: u32) -> Div {
    panel()
        .p(px(20.0))
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(tone))
                .child(title.to_owned()),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(theme::TEXT_SECONDARY))
                .child(message.to_owned()),
        )
}
