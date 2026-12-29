#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui::{
    App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px,
    size,
};
use gpui_platform::application;

mod app;
mod backend;
mod backup;
mod community_addons;
mod components;
mod direct_sources;
mod discord;
mod downloads;
mod http_client;
mod local_library;
mod logging;
mod pages;
mod platform;
mod player_features;
mod plugin_runtime;
mod plugins;
mod services;
mod single_instance;
mod startup;
mod theme;
mod updater;

use app::SenzoApp;
pub use app::{Route, Tab};
use startup::StartupOutcome;

fn main() {
    let (startup_context, startup_stage_error) = match startup::initialize() {
        Ok(StartupOutcome::Primary(context)) => (Some(context), None),
        Ok(StartupOutcome::AlreadyRunning) => {
            logging::info("another SENZO GPUI instance is already running; exiting");
            return;
        }
        Err(error) => (None, Some(format!("{error:#}"))),
    };

    let start_hidden = startup_context
        .as_ref()
        .map(|context| context.start_hidden)
        .unwrap_or(false);

    let window_chrome = if startup_context.is_some() {
        pages::settings::apply_saved_theme_config();
        pages::settings::window_chrome_mode()
    } else {
        "system".to_owned()
    };

    let (backend, backend_error) = if startup_stage_error.is_none() {
        match backend::start() {
            Ok(backend) => (Some(backend), None),
            Err(error) => {
                logging::error(&format!("startup: core services failed: {error:#}"));
                (None, Some(format!("{error:#}")))
            }
        }
    } else {
        (None, None)
    };
    let startup_error = startup_stage_error.or(backend_error);

    platform::tray::start();

    application()
        .with_http_client(http_client::shared_client())
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
            let compact_chrome = window_chrome == "compact";
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("SENZO".into()),
                        appears_transparent: compact_chrome,
                        traffic_light_position: None,
                    }),
                    ..Default::default()
                },
                move |_, cx| {
                    cx.new(|cx| SenzoApp::new(cx, backend, startup_error, startup_context))
                },
            )
            .detach_and_log_err(cx);

            if !start_hidden {
                cx.activate(true);
            }
        });
}
