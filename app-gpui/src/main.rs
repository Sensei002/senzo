#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui::{
    App, Bounds, Context, Div, FontWeight, ObjectFit, Render, SharedString, Task, Window,
    WindowBounds, WindowOptions, div, img, prelude::*, px, relative, rgb, size,
};
use gpui_platform::application;

mod backend;
mod http_client;
mod services;
mod theme;

use backend::BackendHandle;
use services::snapshot::{AppSnapshot, CatalogSnapshot, CatalogState, MediaCard};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Home,
    Discover,
    Library,
    Addons,
    Plugins,
    Downloads,
    Settings,
}

impl Section {
    const ALL: [Self; 7] = [
        Self::Home,
        Self::Discover,
        Self::Library,
        Self::Addons,
        Self::Plugins,
        Self::Downloads,
        Self::Settings,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Discover => "Discover",
            Self::Library => "Library",
            Self::Addons => "Add-ons",
            Self::Plugins => "Plugins",
            Self::Downloads => "Downloads",
            Self::Settings => "Settings",
        }
    }

    const fn glyph(self) -> &'static str {
        match self {
            Self::Home => "H",
            Self::Discover => "D",
            Self::Library => "L",
            Self::Addons => "A",
            Self::Plugins => "P",
            Self::Downloads => "↓",
            Self::Settings => "S",
        }
    }

    const fn description(self) -> &'static str {
        match self {
            Self::Home => "Your entertainment space.",
            Self::Discover => "Explore catalogs and find something worth watching.",
            Self::Library => "Keep your local collection and watch progress together.",
            Self::Addons => "Connect Stremio-compatible catalogs and streams.",
            Self::Plugins => "Manage provider extensions and their sources.",
            Self::Downloads => "Manage media and background transfers.",
            Self::Settings => "Make SENZO feel and behave the way you prefer.",
        }
    }

    const fn milestone(self) -> &'static str {
        match self {
            Self::Home => "M2 · real Board catalogs are connected",
            Self::Discover => "M6 · catalog filters, pagination and search",
            Self::Library => "M7 · library management and local media",
            Self::Addons => "M8 · add-on installation and configuration",
            Self::Plugins => "M8 · provider plugin management",
            Self::Downloads => "M9 · download manager and local media",
            Self::Settings => "M11 · settings, profiles and Windows integrations",
        }
    }
}

struct SenzoApp {
    section: Section,
    snapshot: AppSnapshot,
    startup_error: Option<String>,
    selected: Option<MediaCard>,
    backend: Option<BackendHandle>,
    _snapshot_task: Option<Task<()>>,
}

impl SenzoApp {
    fn new(
        cx: &mut Context<Self>,
        backend: Option<BackendHandle>,
        startup_error: Option<String>,
    ) -> Self {
        let snapshot = backend
            .as_ref()
            .map(|backend| backend.snapshots.borrow().clone())
            .unwrap_or_default();
        let mut app = Self {
            section: Section::Home,
            snapshot,
            startup_error,
            selected: None,
            backend,
            _snapshot_task: None,
        };
        if let Some(mut snapshots) = app
            .backend
            .as_ref()
            .map(|backend| backend.snapshots.clone())
        {
            app._snapshot_task = Some(cx.spawn(async move |this, cx| {
                loop {
                    if snapshots.changed().await.is_err() {
                        break;
                    }
                    let snapshot = snapshots.borrow_and_update().clone();
                    if this
                        .update(cx, |app, cx| {
                            app.snapshot = snapshot;
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
        app
    }

    fn navigation_item(&self, section: Section, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.section == section;
        div()
            .id(SharedString::from(format!("nav-{}", section.label())))
            .w_full()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(if active {
                rgb(theme::CARD_BACKGROUND)
            } else {
                rgb(theme::SECONDARY_BACKGROUND)
            })
            .border_1()
            .border_color(if active {
                rgb(theme::ACCENT)
            } else {
                rgb(theme::SECONDARY_BACKGROUND)
            })
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme::CARD_BACKGROUND)))
            .child(
                div()
                    .size(px(26.0))
                    .rounded_md()
                    .bg(if active {
                        rgb(theme::ACCENT)
                    } else {
                        rgb(theme::CARD_BACKGROUND)
                    })
                    .text_color(if active {
                        rgb(theme::ACCENT_CONTRAST)
                    } else {
                        rgb(theme::TEXT_SECONDARY)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(section.glyph()),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active {
                        rgb(theme::TEXT_PRIMARY)
                    } else {
                        rgb(theme::TEXT_SECONDARY)
                    })
                    .child(section.label()),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.section = section;
                this.selected = None;
                cx.notify();
            }))
    }

    fn render_status_card(&self) -> Div {
        let snapshot = &self.snapshot;
        let backend_ready = self.backend.is_some();
        div()
            .w_full()
            .p(px(14.0))
            .rounded_lg()
            .bg(rgb(theme::CARD_BACKGROUND))
            .border_1()
            .border_color(rgb(theme::CARD_BORDER))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::ACCENT))
                    .child("LOCAL PROFILE"),
            )
            .child(div().text_sm().text_color(rgb(theme::TEXT_PRIMARY)).child(
                if snapshot.profile_name.is_empty() {
                    "Local Profile".to_owned()
                } else {
                    snapshot.profile_name.clone()
                },
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme::TEXT_MUTED))
                    .child(format!(
                        "{} add-ons · {} library items",
                        snapshot.addon_count, snapshot.library_count
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(if backend_ready {
                        rgb(theme::SUCCESS)
                    } else {
                        rgb(theme::DANGER)
                    })
                    .child(if backend_ready {
                        "Core runtime connected"
                    } else {
                        "Core runtime unavailable"
                    }),
            )
    }

    fn render_hero(&self, item: &MediaCard, cx: &mut Context<Self>) -> Div {
        let item_for_click = item.clone();
        let art = if let Some(url) = item.background.clone().or_else(|| item.poster.clone()) {
            div()
                .w(px(320.0))
                .h(px(190.0))
                .flex_none()
                .rounded_lg()
                .overflow_hidden()
                .bg(rgb(theme::SURFACE_RAISED))
                .child(img(url).size_full().object_fit(ObjectFit::Cover))
        } else {
            div()
                .w(px(320.0))
                .h(px(190.0))
                .flex_none()
                .rounded_lg()
                .bg(rgb(theme::SURFACE_RAISED))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(theme::TEXT_MUTED))
                .child("No artwork")
        };

        let mut meta = div().flex().items_center().gap_3();
        if let Some(release) = &item.release_info {
            meta = meta.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(release.clone()),
            );
        }
        if let Some(rating) = &item.imdb_rating {
            meta = meta.child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(theme::SURFACE_RAISED))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::WARNING))
                    .child(format!("IMDb {rating}")),
            );
        }

        let mut info = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::ACCENT))
                    .child("FROM YOUR CONNECTED CATALOGS"),
            )
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::TEXT_PRIMARY))
                    .child(item.name.clone()),
            )
            .child(meta);
        if let Some(description) = &item.description {
            info = info.child(
                div()
                    .text_sm()
                    .truncate()
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(description.clone()),
            );
        }
        info = info.child(
            div()
                .id("hero-open-details")
                .self_start()
                .px_4()
                .py_2()
                .rounded_md()
                .bg(rgb(theme::ACCENT))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme::ACCENT_HOVER)))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::ACCENT_CONTRAST))
                .child("View details")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = Some(item_for_click.clone());
                    cx.notify();
                })),
        );

        div()
            .w_full()
            .flex()
            .items_center()
            .gap_6()
            .p(px(24.0))
            .rounded_lg()
            .bg(rgb(theme::CARD_BACKGROUND))
            .border_1()
            .border_color(rgb(theme::CARD_BORDER))
            .child(info)
            .child(art)
    }

    fn render_media_card(
        &self,
        element_id: String,
        item: MediaCard,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let poster_body: Div = if let Some(url) = item.poster.clone() {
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

        let item_for_click = item.clone();
        let mut card = div()
            .id(SharedString::from(element_id))
            .w(px(theme::POSTER_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .cursor_pointer()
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
        if let Some(progress) = item.progress {
            card = card.child(
                div()
                    .w_full()
                    .h(px(4.0))
                    .rounded_md()
                    .bg(rgb(theme::CARD_BACKGROUND))
                    .child(
                        div()
                            .w(relative(progress.clamp(0.0, 1.0)))
                            .h_full()
                            .rounded_md()
                            .bg(rgb(theme::ACCENT)),
                    ),
            );
        }
        card = card
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::TEXT_PRIMARY))
                    .truncate()
                    .child(item.name.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme::TEXT_MUTED))
                    .truncate()
                    .child(match (&item.release_info, &item.imdb_rating) {
                        (Some(release), Some(rating)) => format!("{release} · {rating}"),
                        (Some(release), None) => release.clone(),
                        (None, Some(rating)) => format!("IMDb {rating}"),
                        (None, None) => item.media_type.clone(),
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(item_for_click.clone());
                cx.notify();
            }));
        card
    }

    fn render_card_skeletons(&self) -> Div {
        let mut row = div().w_full().flex().gap_3();
        for index in 0..5 {
            row = row.child(
                div()
                    .id(SharedString::from(format!("skeleton-card-{index}")))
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

    fn render_catalog_section(
        &self,
        index: usize,
        catalog: &CatalogSnapshot,
        cx: &mut Context<Self>,
    ) -> Div {
        let status = match &catalog.state {
            CatalogState::Loading => "Loading…".to_owned(),
            CatalogState::Ready(items) => format!("{} titles", items.len()),
            CatalogState::Empty => "Empty".to_owned(),
            CatalogState::Failed(_) => "Unavailable".to_owned(),
        };
        let mut section = div().w_full().flex().flex_col().gap_3().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::TEXT_PRIMARY))
                        .child(catalog.title.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme::TEXT_MUTED))
                        .child(status),
                ),
        );

        match &catalog.state {
            CatalogState::Loading => section.child(self.render_card_skeletons()),
            CatalogState::Failed(error) => section.child(
                div()
                    .w_full()
                    .p(px(16.0))
                    .rounded_lg()
                    .bg(rgb(theme::CARD_BACKGROUND))
                    .border_1()
                    .border_color(rgb(theme::CARD_BORDER))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme::DANGER))
                            .child(format!("Catalog failed to load: {error}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("Check your connection or add-on, then refresh catalogs."),
                    ),
            ),
            CatalogState::Empty => section.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::TEXT_MUTED))
                    .child("No titles in this catalog."),
            ),
            CatalogState::Ready(items) => {
                let mut row = div()
                    .id(SharedString::from(format!("catalog-row-{index}")))
                    .w_full()
                    .flex()
                    .gap_3()
                    .overflow_x_scroll()
                    .pb(px(6.0));
                for (item_index, item) in items.iter().enumerate() {
                    row = row.child(self.render_media_card(
                        format!("catalog-{index}-card-{item_index}"),
                        item.clone(),
                        cx,
                    ));
                }
                section.child(row)
            }
        }
    }

    fn render_home(&self, cx: &mut Context<Self>) -> Div {
        if let Some(error) = &self.startup_error {
            return div()
                .w_full()
                .p(px(24.0))
                .rounded_lg()
                .bg(rgb(theme::CARD_BACKGROUND))
                .border_1()
                .border_color(rgb(theme::DANGER))
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::DANGER))
                        .child("SENZO services could not start"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme::TEXT_SECONDARY))
                        .child(error.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme::TEXT_MUTED))
                        .child("The existing SENZO database and core runtime are required to load real data. Fix the error above and relaunch the application."),
                );
        }

        let snapshot = &self.snapshot;
        let mut content = div().w_full().flex().flex_col().gap_6();

        if let Some(hero) = snapshot.hero() {
            content = content.child(self.render_hero(hero, cx));
        }

        if !snapshot.continue_watching.is_empty() {
            let mut row = div()
                .id("continue-watching-row")
                .w_full()
                .flex()
                .gap_3()
                .overflow_x_scroll()
                .pb(px(6.0));
            for (index, item) in snapshot.continue_watching.iter().enumerate() {
                row = row.child(self.render_media_card(
                    format!("continue-watching-{index}"),
                    item.clone(),
                    cx,
                ));
            }
            content = content.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child("Continue watching"),
                    )
                    .child(row),
            );
        }

        if snapshot.catalogs.is_empty() {
            if snapshot.board_loading {
                content = content.child(self.render_card_skeletons());
            } else {
                content = content.child(
                    div()
                        .w_full()
                        .p(px(24.0))
                        .rounded_lg()
                        .bg(rgb(theme::CARD_BACKGROUND))
                        .border_1()
                        .border_color(rgb(theme::CARD_BORDER))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme::TEXT_PRIMARY))
                                .child("No catalogs are available yet"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(theme::TEXT_SECONDARY))
                                .child("Install or enable an add-on with catalogs, then refresh. Your local database was opened successfully."),
                        ),
                );
            }
        } else {
            for (index, catalog) in snapshot.catalogs.iter().enumerate() {
                content = content.child(self.render_catalog_section(index, catalog, cx));
            }
        }

        content
    }

    fn render_details(&self, item: &MediaCard, cx: &mut Context<Self>) -> Div {
        let poster: Div = if let Some(url) = item.background.clone().or_else(|| item.poster.clone())
        {
            div()
                .w(px(240.0))
                .h(px(340.0))
                .flex_none()
                .rounded_lg()
                .overflow_hidden()
                .bg(rgb(theme::SURFACE_RAISED))
                .child(img(url).size_full().object_fit(ObjectFit::Cover))
        } else {
            div()
                .w(px(240.0))
                .h(px(340.0))
                .flex_none()
                .rounded_lg()
                .bg(rgb(theme::SURFACE_RAISED))
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(rgb(theme::TEXT_MUTED))
                .child("No artwork")
        };

        let mut meta = div().flex().items_center().gap_3();
        if let Some(release) = &item.release_info {
            meta = meta.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(release.clone()),
            );
        }
        if let Some(rating) = &item.imdb_rating {
            meta = meta.child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(theme::SURFACE_RAISED))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::WARNING))
                    .child(format!("IMDb {rating}")),
            );
        }

        let mut info = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::ACCENT))
                    .child(match item.media_type.as_str() {
                        "movie" => "MOVIE".to_owned(),
                        "series" => "SERIES".to_owned(),
                        other => other.to_uppercase(),
                    }),
            )
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::TEXT_PRIMARY))
                    .child(item.name.clone()),
            )
            .child(meta)
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme::TEXT_MUTED))
                    .child(format!("{} · {}", item.media_type, item.id)),
            );
        if let Some(description) = &item.description {
            info = info.child(
                div()
                    .text_sm()
                    .truncate()
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child(description.clone()),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .id("details-back")
                    .self_start()
                    .px_4()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(theme::SURFACE_RAISED))
                    .border_1()
                    .border_color(rgb(theme::CARD_BORDER))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::CARD_BACKGROUND)))
                    .text_sm()
                    .text_color(rgb(theme::TEXT_PRIMARY))
                    .child("← Back")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selected = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap_6()
                    .p(px(24.0))
                    .rounded_lg()
                    .bg(rgb(theme::CARD_BACKGROUND))
                    .border_1()
                    .border_color(rgb(theme::CARD_BORDER))
                    .child(poster)
                    .child(info),
            )
            .child(
                div()
                    .w_full()
                    .p(px(16.0))
                    .rounded_lg()
                    .bg(rgb(theme::SECONDARY_BACKGROUND))
                    .border_1()
                    .border_color(rgb(theme::CARD_BORDER))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child("Stream selection and playback are not connected in GPUI yet."),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("This details view shows real catalog metadata from the SENZO core runtime. Episodes, library actions and playback arrive in later migration milestones."),
                    ),
            )
    }

    fn render_placeholder(&self, cx: &mut Context<Self>) -> Div {
        let section = self.section;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .w_full()
                    .p(px(28.0))
                    .rounded_lg()
                    .bg(rgb(theme::CARD_BACKGROUND))
                    .border_1()
                    .border_color(rgb(theme::CARD_BORDER))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::ACCENT))
                            .child("WINDOWS · GPUI MIGRATION"),
                    )
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child(section.label()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme::TEXT_SECONDARY))
                            .child(section.description()),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .p(px(24.0))
                    .rounded_lg()
                    .bg(rgb(theme::SECONDARY_BACKGROUND))
                    .border_1()
                    .border_color(rgb(theme::CARD_BORDER))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child("This screen is still on the migration roadmap."),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme::TEXT_SECONDARY))
                            .child(format!(
                                "Planned milestone: {}. The existing Slint client remains the reference until this section is ported; no placeholder data is shown here.",
                                section.milestone()
                            )),
                    )
                    .ch                            .child(
                                div()
                                    .id("placeholder-back-home")
                                    .self_start()
                                    .mt_2()
                            .px_4()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(theme::SURFACE_RAISED))
                            .border_1()
                            .border_color(rgb(theme::CARD_BORDER))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(theme::CARD_BACKGROUND)))
                            .text_sm()
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child("Back to Home")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.section = Section::Home;
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_content(&self, cx: &mut Context<Self>) -> Div {
        if let Some(selected) = self.selected.clone() {
            return self.render_details(&selected, cx);
        }
        match self.section {
            Section::Home => self.render_home(cx),
            _ => self.render_placeholder(cx),
        }
    }
}

impl Render for SenzoApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut navigation = div().w_full().flex().flex_col().gap_2();
        for section in Section::ALL {
            navigation = navigation.child(self.navigation_item(section, cx));
        }

        let sidebar = div()
            .w(px(theme::SIDEBAR_WIDTH))
            .h_full()
            .flex_none()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap_4()
            .bg(rgb(theme::SECONDARY_BACKGROUND))
            .border_1()
            .border_color(rgb(theme::CARD_BORDER))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::ACCENT))
                            .child("SENZO"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("NATIVE MEDIA CENTER"),
                    ),
            )
            .child(navigation)
            .child(div().flex_1())
            .child(self.render_status_card());

        let refresh_button = div()
            .id("refresh-catalogs")
            .px_4()
            .py_2()
            .rounded_md()
            .bg(rgb(theme::SURFACE_RAISED))
            .border_1()
            .border_color(rgb(theme::CARD_BORDER))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme::CARD_BACKGROUND)))
            .text_sm()
            .text_color(rgb(theme::TEXT_PRIMARY))
            .child("Refresh catalogs")
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(backend) = &this.backend {
                    backend.reload_board();
                }
                cx.notify();
            }));

        let header = div()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("YOUR ENTERTAINMENT SPACE"),
                    )
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child(self.section.label()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .when(self.backend.is_some(), |row| row.child(refresh_button))
                    .child(
                        div()
                            .px_4()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(theme::SECONDARY_BACKGROUND))
                            .border_1()
                            .border_color(rgb(theme::CARD_BORDER))
                            .text_xs()
                            .text_color(rgb(theme::TEXT_MUTED))
                            .child("Search · next milestone"),
                    ),
            );

        let content = div()
            .id("main-content-scroll")
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .child(self.render_content(cx));

        div()
            .size_full()
            .flex()
            .bg(rgb(theme::BACKGROUND))
            .text_color(rgb(theme::TEXT_PRIMARY))
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(header)
                    .child(content),
            )
    }
}

fn main() {
    let (backend, startup_error) = match backend::start() {
        Ok(backend) => (Some(backend), None),
        Err(error) => (None, Some(format!("{error:#}"))),
    };

    application()
        .with_http_client(http_client::shared_client())
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                move |_, cx| cx.new(|cx| SenzoApp::new(cx, backend, startup_error)),
            )
            .detach_and_log_err(cx);

            cx.activate(true);
        });
}
