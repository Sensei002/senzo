//! Calendar page: month navigation and per-day episode rows from the real
//! `Calendar` core model.

use gpui::{Context, Div, FontWeight, div, prelude::*, px, rgb};

use crate::{
    app::SenzoApp,
    backend::ServiceCommand,
    components::{panel, poster_card, secondary_button, skeleton_row, state_panel},
    theme,
};

impl SenzoApp {
    pub(super) fn render_calendar(&mut self, cx: &mut Context<Self>) -> Div {
        let calendar = self.snapshot.calendar.clone();
        let header =
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme::TEXT_PRIMARY))
                        .child(calendar.month_label.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(secondary_button("calendar-prev", "← Previous").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.send(ServiceCommand::CalendarPrev);
                                cx.notify();
                            }),
                        ))
                        .child(
                            secondary_button("calendar-next", "Next →").on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.send(ServiceCommand::CalendarNext);
                                    cx.notify();
                                },
                            )),
                        ),
                );

        let mut content = div().w_full().flex().flex_col().gap(px(16.0)).child(header);

        if calendar.loading {
            return content.child(skeleton_row(
                "calendar-loading",
                5,
                theme::POSTER_WIDTH,
                theme::POSTER_HEIGHT,
            ));
        }
        if calendar.days.is_empty() {
            return content.child(state_panel(
                "No upcoming episodes this month",
                "Library series with release dates appear here when their metadata add-ons provide them. Add series to your library to track upcoming episodes.",
                theme::TEXT_MUTED,
            ));
        }

        for (day_index, day) in calendar.days.iter().enumerate() {
            let mut row = div()
                .id(gpui::SharedString::from(format!(
                    "calendar-day-{day_index}"
                )))
                .w_full()
                .flex()
                .gap(px(14.0))
                .overflow_x_scroll()
                .pb(px(4.0));
            for (item_index, item) in day.items.iter().enumerate() {
                let to_open = item.clone();
                let card = poster_card(
                    format!("calendar-{day_index}-card-{item_index}"),
                    item,
                    theme::POSTER_WIDTH,
                    theme::POSTER_HEIGHT,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_details(
                        to_open.id.clone(),
                        to_open.media_type.clone(),
                        to_open.video_id.clone(),
                        cx,
                    );
                }));
                row = row.child(card);
            }
            content = content.child(
                panel()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::ACCENT))
                            .child(format!("Day {}", day.day)),
                    )
                    .child(row),
            );
        }
        content
    }
}
