#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui::{
    App, Bounds, Context, Div, FocusHandle, Focusable, FontWeight, Render, SharedString, Task,
    Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
};
use gpui_platform::application;

mod backend;
mod components;
mod http_client;
mod pages;
mod services;
mod theme;

use backend::{BackendHandle, ServiceCommand};
use services::snapshot::AppSnapshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Home,
    Discover,
    Library,
    Calendar,
    Addons,
    Plugins,
    Downloads,
    Settings,
    Movies,
    Shows,
    Anime,
    Kids,
    Search,
    Details,
}

impl Section {
    const ALL: [Self; 13] = [
        Self::Home,
        Self::Discover,
        Self::Library,
        Self::Calendar,
        Self::Addons,
        Self::Plugins,
        Self::Downloads,
        Self::Settings,
        Self::Movies,
        Self::Shows,
        Self::Anime,
        Self::Kids,
        Self::Search,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Discover => "Discover",
            Self::Library => "Library",
            Self::Calendar => "Calendar",
            Self::Addons => "Add-ons",
            Self::Plugins => "Plugins",
            Self::Downloads => "Downloads",
            Self::Settings => "Settings",
            Self::Movies => "Movies",
            Self::Shows => "Shows",
            Self::Anime => "Anime",
            Self::Kids => "Kids",
            Self::Search => "Search",
            Self::Details => "Details",
        }
    }

    const fn glyph(self) -> &'static str {
        match self {
            Self::Home => "H",
            Self::Discover => "D",
            Self::Library => "L",
            Self::Calendar => "C",
            Self::Addons => "A",
            Self::Plugins => "P",
            Self::Downloads => "↓",
            Self::Settings => "S",
            Self::Movies => "M",
            Self::Shows => "T",
            Self::Anime => "A",
            Self::Kids => "K",
            Self::Search => "⌕",
            Self::Details => "i",
        }
    }

    const fn description(self) -> &'static str {
        match self {
            Self::Home => "Your entertainment space.",
            Self::Discover => "Explore catalogs and find something worth watching.",
            Self::Library => "Keep your local collection and watch progress together.",
            Self::Calendar => "Track upcoming episodes and releases from your library.",
            Self::Addons => "Connect Stremio-compatible catalogs and streams.",
            Self::Plugins => "Manage provider extensions and their sources.",
            Self::Downloads => "Manage media and background transfers.",
            Self::Settings => "Make SENZO feel and behave the way you prefer.",
            Self::Movies => "Browse movies across connected catalogs.",
            Self::Shows => "Browse series across connected catalogs.",
            Self::Anime => "Browse anime across connected catalogs.",
            Self::Kids => "Family-friendly movies and shows.",
            Self::Search => "Search across your connected catalogs.",
            Self::Details => "Inspect metadata, episodes, streams and library actions.",
        }
    }

    const fn milestone(self) -> &'static str {
        match self {
            Self::Home => "M5 · Board shelves and Continue Watching",
            Self::Discover | Self::Movies | Self::Shows | Self::Anime | Self::Kids => {
                "M6 · Discover filters and catalog pagination"
            }
            Self::Library => "M7 · library management and local media",
            Self::Calendar => "M7 · calendar and upcoming episodes",
            Self::Search => "M6 · global and local search",
            Self::Details => "M7 · media metadata and actions",
            Self::Addons => "M8 · add-on installation and configuration",
            Self::Plugins => "M8 · provider plugin management",
            Self::Downloads => "M9 · download manager and local media",
            Self::Settings => "M11 · settings, profiles and Windows integrations",
        }
    }

    const fn discover_type(self) -> Option<&'static str> {
        match self {
            Self::Movies => Some("movie"),
            Self::Shows => Some("series"),
            Self::Anime => Some("anime"),
            _ => None,
        }
    }
}

pub(crate) struct SenzoApp {
    pub(crate) section: Section,
    pub(crate) previous_section: Section,
    pub(crate) snapshot: AppSnapshot,
    pub(crate) startup_error: Option<String>,
    pub(crate) backend: Option<BackendHandle>,
    pub(crate) search_query: String,
    pub(crate) search_focused: bool,
    pub(crate) active_season: u32,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) _snapshot_task: Option<Task<()>>,
}

impl Focusable for SenzoApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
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
            previous_section: Section::Home,
            snapshot,
            startup_error,
            backend,
            search_query: String::new(),
            search_focused: false,
            active_season: 0,
            focus_handle: cx.focus_handle(),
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

    pub(crate) fn send(&self, command: ServiceCommand) {
        if let Some(backend) = &self.backend {
            backend.send(command);
        }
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
                this.previous_section = this.section;
                this.section = section;
                if let Some(value) = section.discover_type() {
                    this.send(ServiceCommand::SelectDiscoverTypeByValue(value.to_owned()));
                }
                if section == Section::Kids {
                    this.send(ServiceCommand::SelectDiscoverGenre("Family".to_owned()));
                }
                if section == Section::Calendar {
                    this.send(ServiceCommand::CalendarOpen);
                }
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

        let refresh_button =
            components::action_button("refresh-catalogs", "Refresh catalogs", false).on_click(
                cx.listener(|this, _, _, cx| {
                    this.send(ServiceCommand::ReloadBoard);
                    cx.notify();
                }),
            );
        let open_search = components::action_button("open-search", "Search", false).on_click(
            cx.listener(|this, _, _, cx| {
                this.section = Section::Search;
                cx.notify();
            }),
        );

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
                    .when(
                        self.backend.is_some() && self.section == Section::Home,
                        |row| row.child(refresh_button),
                    )
                    .when(self.section != Section::Search, |row| {
                        row.child(open_search)
                    }),
            );

        let subtitle = div()
            .text_xs()
            .text_color(rgb(theme::TEXT_MUTED))
            .child(self.section.description());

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
                    .child(subtitle)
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
