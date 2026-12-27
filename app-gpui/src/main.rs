#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui::{
    App, Bounds, Context, Div, Render, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    rgb, size,
};
use gpui_platform::application;

mod backend;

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
}

struct SenzoApp {
    section: Section,
}

impl Default for SenzoApp {
    fn default() -> Self {
        Self {
            section: Section::Home,
        }
    }
}

impl SenzoApp {
    fn navigation_item(&self, section: Section, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.section == section;
        div()
            .id(section.label())
            .w_full()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_3()
            .rounded_lg()
            .bg(if active { rgb(0x202a43) } else { rgb(0x101725) })
            .border_1()
            .border_color(if active { rgb(0x39496b) } else { rgb(0x101725) })
            .cursor_pointer()
            .child(
                div()
                    .size(px(28.0))
                    .rounded_md()
                    .bg(if active { rgb(0x8b78e6) } else { rgb(0x202b3d) })
                    .text_color(rgb(0xffffff))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(section.glyph()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(if active { rgb(0xf4f5ff) } else { rgb(0xa2aec3) })
                    .child(section.label()),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.section = section;
                cx.notify();
            }))
    }

    fn render_home(&self, cx: &mut Context<Self>) -> Div {
        let discover_action = div()
            .id("home-discover-action")
            .px_4()
            .py_3()
            .rounded_md()
            .bg(rgb(0x927cf0))
            .text_color(rgb(0x090d17))
            .cursor_pointer()
            .child("Explore discovery")
            .on_click(cx.listener(|this, _, _, cx| {
                this.section = Section::Discover;
                cx.notify();
            }));

        let addons_action = div()
            .id("home-addons-action")
            .px_4()
            .py_3()
            .rounded_md()
            .bg(rgb(0x26334b))
            .border_1()
            .border_color(rgb(0x3a4965))
            .text_color(rgb(0xe4e9f5))
            .cursor_pointer()
            .child("Set up add-ons")
            .on_click(cx.listener(|this, _, _, cx| {
                this.section = Section::Addons;
                cx.notify();
            }));

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_6()
                    .p(px(30.0))
                    .rounded_lg()
                    .bg(rgb(0x18233a))
                    .border_1()
                    .border_color(rgb(0x2b3a58))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(div().text_sm().text_color(rgb(0xb3a5ff)).child("THE WINDOWS GPUI EDITION"))
                            .child(div().text_xl().text_color(rgb(0xf5f6ff)).child("Your media, in a better frame."))
                            .child(div().text_color(rgb(0xa9b5ca)).child("A new native interface for discovering, organizing and watching."))
                            .child(div().flex().gap_3().child(discover_action).child(addons_action)),
                    )
                    .child(
                        div()
                            .size(px(142.0))
                            .rounded_lg()
                            .bg(rgb(0x293858))
                            .border_1()
                            .border_color(rgb(0x465a85))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(px(76.0))
                                    .rounded_lg()
                                    .bg(rgb(0x8b78e6))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(rgb(0x101321))
                                    .text_xl()
                                    .child("S"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_lg().text_color(rgb(0xf0f2fa)).child("The foundation"))
                    .child(div().text_sm().text_color(rgb(0x7f8ca4)).child("PHASE 01 · WINDOWS")),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap_3()
                    .child(info_card(
                        "01  NATIVE SHELL",
                        "A standalone GPUI window and interactive navigation are in place.",
                        "GPUI",
                        0x8b78e6,
                    ))
                    .child(info_card(
                        "02  SENZO SERVICES",
                        "Next: connect catalogs, search, metadata, add-ons and local storage.",
                        "NEXT",
                        0x57c9aa,
                    ))
                    .child(info_card(
                        "03  PLAYBACK",
                        "Next: validate the existing libmpv experience inside the Windows shell.",
                        "MPV",
                        0xe6ad66,
                    )),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0x77849b))
                    .child("This is the new Windows UI track. The existing Slint client remains unchanged while the GPUI frontend is built out."),
            )
    }

    fn render_section(&self, cx: &mut Context<Self>) -> Div {
        if self.section == Section::Home {
            return self.render_home(cx);
        }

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
                    .bg(rgb(0x151e2e))
                    .border_1()
                    .border_color(rgb(0x2a3850))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_sm().text_color(rgb(0xb3a5ff)).child("WINDOWS · GPUI MIGRATION"))
                    .child(div().text_xl().text_color(rgb(0xf5f6ff)).child(self.section.label()))
                    .child(div().text_color(rgb(0xa8b4c9)).child(self.section.description())),
            )
            .child(
                div()
                    .w_full()
                    .p(px(24.0))
                    .rounded_lg()
                    .bg(rgb(0x101725))
                    .border_1()
                    .border_color(rgb(0x253148))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_lg().text_color(rgb(0xe6eafa)).child("This screen is ready for its service layer."))
                    .child(div().text_color(rgb(0x95a2b8)).child("The GPUI navigation shell is working. Existing SENZO models, data flows and player controls will be connected in dedicated migration steps; this placeholder does not simulate live data.")),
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
            .w(px(236.0))
            .h_full()
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap_6()
            .bg(rgb(0x0d131f))
            .border_1()
            .border_color(rgb(0x202a3c))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(8.0))
                    .child(div().text_xl().text_color(rgb(0xf3f3ff)).child("SENZO"))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0x8390a7))
                            .child("NATIVE MEDIA CENTER"),
                    ),
            )
            .child(navigation)
            .child(
                div().flex_1().child(
                    div()
                        .w_full()
                        .p(px(14.0))
                        .rounded_lg()
                        .bg(rgb(0x141e2d))
                        .border_1()
                        .border_color(rgb(0x263650))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_sm().text_color(rgb(0x9c8df2)).child("RENDERER"))
                        .child(div().text_color(rgb(0xe7eaf4)).child("GPUI · Windows"))
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(0x78869d))
                                .child("Migration build")
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(0x57c9aa))
                                    .child(
                                        backend::summary()
                                            .map(|summary| format!("Profile: {}", summary.name))
                                            .unwrap_or_else(|| "Local database unavailable".to_owned()),
                                    ),
                            ),
                        ),
                ),
            );

        let header = div()
            .w_full()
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
                            .text_sm()
                            .text_color(rgb(0x8f9bb0))
                            .child("YOUR ENTERTAINMENT SPACE"),
                    )
                    .child(
                        div()
                            .text_xl()
                            .text_color(rgb(0xf4f5fb))
                            .child(self.section.label()),
                    ),
            )
            .child(
                div()
                    .px_4()
                    .py_2()
                    .rounded_lg()
                    .bg(rgb(0x141d2c))
                    .border_1()
                    .border_color(rgb(0x29364b))
                    .text_sm()
                    .text_color(rgb(0x8996ab))
                    .child("⌕    Search will connect next"),
            );

        let content = self.render_section(cx);

        div()
            .size_full()
            .flex()
            .bg(rgb(0x080c14))
            .text_color(rgb(0xf2f4fb))
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .p(px(28.0))
                    .flex()
                    .flex_col()
                    .gap_6()
                    .child(header)
                    .child(content),
            )
    }
}

fn info_card(
    eyebrow: &'static str,
    description: &'static str,
    tag: &'static str,
    accent: u32,
) -> impl IntoElement {
    div()
        .flex_1()
        .p(px(18.0))
        .rounded_lg()
        .bg(rgb(0x111a28))
        .border_1()
        .border_color(rgb(0x263248))
        .flex()
        .flex_col()
        .gap_3()
        .child(div().text_sm().text_color(rgb(accent)).child(eyebrow))
        .child(div().text_color(rgb(0xe7ebf5)).child(description))
        .child(div().text_sm().text_color(rgb(0x75839a)).child(tag))
}

fn main() {
    if let Err(error) = backend::start() {
        eprintln!("SENZO local storage could not be initialized: {error}");
    }

    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| SenzoApp::default()),
        )
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
