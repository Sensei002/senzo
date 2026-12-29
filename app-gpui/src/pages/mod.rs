//! Page renderers. Every page renders immutable `AppSnapshot` data and
//! dispatches typed `ServiceCommand` intents through the root app.

mod addons;
mod board;
mod calendar;
mod details;
mod discover;
mod library;
mod player;
mod search;
pub(crate) mod settings;

use gpui::{Context, Div, div};

use crate::{Route, Tab, app::SenzoApp};

impl SenzoApp {
    pub(crate) fn render_content(&mut self, cx: &mut Context<Self>) -> Div {
        match &self.route {
            Route::Tab(Tab::Board) => self.render_board(cx),
            Route::Tab(Tab::Discover) => self.render_discover(cx),
            Route::Tab(Tab::Library) => self.render_library(cx),
            Route::Tab(Tab::Calendar) => self.render_calendar(cx),
            Route::Tab(Tab::Addons) => self.render_addons(cx),
            Route::Tab(Tab::Plugins) => self.render_plugins(cx),
            Route::Tab(Tab::Downloads) => self.render_downloads(cx),
            Route::Tab(Tab::Settings) => self.render_settings(cx),
            Route::Search { .. } => self.render_search(cx),
            Route::Details { .. } => self.render_details(cx),
            Route::Player => div(),
        }
    }
}
