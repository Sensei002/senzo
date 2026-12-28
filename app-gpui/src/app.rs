//! Root GPUI application entity: shell layout, route history, header search,
//! toasts, modals, and keyboard shortcuts. Pages live in `pages/` and only
//! render snapshots plus dispatch typed service commands.

use std::time::{Duration, Instant};

use gpui::{
    Context, Div, FocusHandle, Focusable, FontWeight, KeyDownEvent, SharedString, Subscription,
    Task, Window, div, prelude::*, px, rgb, rgba,
};

use crate::{
    backend::{BackendHandle, ServiceCommand},
    components, logging,
    services::{events::TopicFilter, snapshot::AppSnapshot},
    startup::StartupContext,
    theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Board,
    Discover,
    Library,
    Calendar,
    Addons,
    Plugins,
    Downloads,
    Settings,
}

impl Tab {
    pub const ALL: [Self; 8] = [
        Self::Board,
        Self::Discover,
        Self::Library,
        Self::Calendar,
        Self::Addons,
        Self::Plugins,
        Self::Downloads,
        Self::Settings,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Board => "Board",
            Self::Discover => "Discover",
            Self::Library => "Library",
            Self::Calendar => "Calendar",
            Self::Addons => "Add-ons",
            Self::Plugins => "Plugins",
            Self::Downloads => "Downloads",
            Self::Settings => "Settings",
        }
    }

    pub const fn compact_label(self) -> &'static str {
        match self {
            Self::Board => "Board",
            Self::Discover => "Discover",
            Self::Library => "Library",
            Self::Calendar => "Cal",
            Self::Addons => "Add-ons",
            Self::Plugins => "Plugins",
            Self::Downloads => "Files",
            Self::Settings => "Prefs",
        }
    }

    pub const fn eyebrow(self) -> &'static str {
        match self {
            Self::Board => "HOME",
            Self::Discover => "BROWSE",
            Self::Library => "YOUR LIBRARY",
            Self::Calendar => "SCHEDULE",
            Self::Addons => "EXTENSIONS",
            Self::Plugins => "EXTENSIONS",
            Self::Downloads => "DOWNLOADS",
            Self::Settings => "SYSTEM",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Board => "Continue watching and the latest from your connected add-ons.",
            Self::Discover => "Browse every catalog connected to your add-ons.",
            Self::Library => "Your saved movies, series, and watch progress in one place.",
            Self::Calendar => "Track upcoming episodes and releases from your library.",
            Self::Addons => "Install add-ons and curate where your catalogs come from.",
            Self::Plugins => "Manage provider extensions and their sources.",
            Self::Downloads => "Manage media and background transfers.",
            Self::Settings => "Tune playback, interface, streaming, and system behaviour.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoverCategory {
    All,
    Movies,
    Shows,
    Anime,
    Kids,
}

impl DiscoverCategory {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Movies,
        Self::Shows,
        Self::Anime,
        Self::Kids,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Movies => "Movies",
            Self::Shows => "Shows",
            Self::Anime => "Anime",
            Self::Kids => "Kids",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Tab(Tab),
    Search {
        query: String,
    },
    Details {
        id: String,
        media_type: String,
        video_id: Option<String>,
    },
    Player,
}

impl Route {
    pub fn key(&self) -> String {
        match self {
            Self::Tab(tab) => format!("tab-{}", tab.label()),
            Self::Search { query } => format!("search-{query}"),
            Self::Details { id, video_id, .. } => {
                format!("details-{id}-{}", video_id.as_deref().unwrap_or("default"))
            }
            Self::Player => "player".to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modal {
    Profiles,
    AddonDetails,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddonTab {
    Installed,
    Browse,
}

impl AddonTab {
    pub const ALL: [Self; 2] = [Self::Installed, Self::Browse];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Installed => "Installed",
            Self::Browse => "Browse catalog",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Playback,
    Profiles,
    Shortcuts,
    About,
}

impl SettingsSection {
    pub const ALL: [Self; 5] = [
        Self::General,
        Self::Playback,
        Self::Profiles,
        Self::Shortcuts,
        Self::About,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Playback => "Player",
            Self::Profiles => "Profiles",
            Self::Shortcuts => "Shortcuts",
            Self::About => "About",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayerPanelTab {
    #[default]
    None,
    Chapters,
    Tracks,
    Video,
    Stats,
    Stream,
}

impl PlayerPanelTab {
    pub const ALL: [Self; 5] = [
        Self::Chapters,
        Self::Tracks,
        Self::Video,
        Self::Stats,
        Self::Stream,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Chapters => "Chapters",
            Self::Tracks => "Tracks",
            Self::Video => "Video",
            Self::Stats => "Stats",
            Self::Stream => "Stream",
        }
    }
}

pub struct Toast {
    pub message: String,
    pub tone: u32,
    pub expires_at: Instant,
}

/// Layout metrics derived from the live GPUI viewport. All measurements are
/// logical pixels so the shell follows Windows DPI scaling automatically.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ShellMetrics {
    narrow: bool,
    compact: bool,
    horizontal_padding: f32,
    topbar_gap: f32,
    topbar_height: f32,
    search_width: f32,
    nav_gap: f32,
    tab_font_compact: bool,
    page_title_size: f32,
    show_page_subtitle: bool,
    toast_width: f32,
    modal_width: f32,
    modal_max_height: f32,
}

impl ShellMetrics {
    fn from_viewport(width: f32, height: f32) -> Self {
        let width = if width.is_finite() {
            width.max(320.0)
        } else {
            1280.0
        };
        let height = if height.is_finite() {
            height.max(240.0)
        } else {
            720.0
        };
        let narrow = width < 700.0;
        let compact = width < 960.0;
        let horizontal_padding = if narrow {
            12.0
        } else if compact {
            18.0
        } else {
            24.0
        };
        let search_width = if width < 540.0 {
            150.0
        } else if narrow {
            180.0
        } else if width < 900.0 {
            240.0
        } else if width < 1120.0 {
            320.0
        } else {
            440.0
        };
        Self {
            narrow,
            compact,
            horizontal_padding,
            topbar_gap: if narrow {
                8.0
            } else if compact {
                12.0
            } else {
                16.0
            },
            topbar_height: if narrow { 56.0 } else { theme::TOPBAR_HEIGHT },
            search_width,
            nav_gap: if narrow { 4.0 } else { 8.0 },
            tab_font_compact: width < 700.0,
            page_title_size: if narrow {
                22.0
            } else if compact {
                25.0
            } else {
                28.0
            },
            show_page_subtitle: !narrow,
            toast_width: (width - horizontal_padding * 2.0 - 12.0).clamp(220.0, 360.0),
            modal_width: (width - horizontal_padding * 2.0).clamp(280.0, 720.0),
            modal_max_height: (height - horizontal_padding * 2.0).clamp(220.0, 640.0),
        }
    }
}

pub struct SenzoApp {
    pub(crate) route: Route,
    pub(crate) history: Vec<Route>,
    pub(crate) history_index: usize,
    pub(crate) snapshot: AppSnapshot,
    pub(crate) startup_error: Option<String>,
    pub(crate) backend: Option<BackendHandle>,
    pub(crate) modal: Option<Modal>,
    pub(crate) toasts: Vec<Toast>,
    pub(crate) root_focus: FocusHandle,
    pub(crate) initial_focus_applied: bool,
    // Header search
    pub(crate) search_input: String,
    pub(crate) search_focused: bool,
    pub(crate) search_focus: FocusHandle,
    // Discover
    pub(crate) discover_category: DiscoverCategory,
    // Details
    pub(crate) active_season: u32,
    pub(crate) episode_query: String,
    pub(crate) episode_query_focused: bool,
    pub(crate) episode_focus: FocusHandle,
    // Add-ons
    pub(crate) addon_url_input: String,
    pub(crate) addon_url_focused: bool,
    pub(crate) addon_url_focus: FocusHandle,
    pub(crate) addon_search: String,
    pub(crate) addon_search_focused: bool,
    pub(crate) addon_search_focus: FocusHandle,
    pub(crate) addon_show_url_form: bool,
    pub(crate) addon_tab: AddonTab,
    // Plugins and Direct Sources
    pub(crate) plugin_repo_input: String,
    pub(crate) plugin_repo_focused: bool,
    pub(crate) plugin_repo_focus: FocusHandle,
    pub(crate) plugin_settings_key: Option<String>,
    pub(crate) plugin_settings_input: String,
    pub(crate) plugin_settings_focused: bool,
    pub(crate) plugin_settings_focus: FocusHandle,
    pub(crate) direct_source_name_input: String,
    pub(crate) direct_source_edit_id: Option<String>,
    pub(crate) direct_source_name_focused: bool,
    pub(crate) direct_source_name_focus: FocusHandle,
    pub(crate) direct_source_url_input: String,
    pub(crate) direct_source_url_focused: bool,
    pub(crate) direct_source_url_focus: FocusHandle,
    pub(crate) direct_discover_input: String,
    pub(crate) direct_discover_focused: bool,
    pub(crate) direct_discover_focus: FocusHandle,
    pub(crate) local_root_input: String,
    pub(crate) local_root_focused: bool,
    pub(crate) local_root_focus: FocusHandle,
    pub(crate) direct_source_kind: crate::direct_sources::types::CustomSourceKind,
    // Settings
    pub(crate) settings_section: SettingsSection,
    pub(crate) profile_name_input: String,
    pub(crate) profile_role: &'static str,
    pub(crate) profile_name_focused: bool,
    pub(crate) profile_name_focus: FocusHandle,
    // Board hero carousel and lazy shelf loading
    pub(crate) hero_index: usize,
    pub(crate) hero_hovered: bool,
    pub(crate) board_range_inflight: Option<usize>,
    // Player
    pub(crate) stream_filter: Option<String>,
    pub(crate) player_surface: Option<crate::platform::win32::ChildWindow>,
    pub(crate) player_surface_bounds: (i32, i32, i32, i32),
    pub(crate) player_fullscreen: bool,
    pub(crate) player_panel: PlayerPanelTab,
    // Background tasks
    pub(crate) _snapshot_task: Option<Task<()>>,
    pub(crate) _notice_task: Option<Task<()>>,
    pub(crate) _timer_task: Option<Task<()>>,
    pub(crate) _quit_subscription: Option<Subscription>,
    pub(crate) _startup: Option<StartupContext>,
}

impl Focusable for SenzoApp {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.root_focus.clone()
    }
}

impl SenzoApp {
    pub fn new(
        cx: &mut Context<Self>,
        backend: Option<BackendHandle>,
        startup_error: Option<String>,
        startup_context: Option<StartupContext>,
    ) -> Self {
        let snapshot = backend
            .as_ref()
            .map(|backend| backend.snapshots.borrow().clone())
            .unwrap_or_default();
        let mut app = Self {
            route: Route::Tab(Tab::Board),
            history: vec![Route::Tab(Tab::Board)],
            history_index: 0,
            snapshot,
            startup_error,
            backend,
            modal: None,
            toasts: Vec::new(),
            root_focus: cx.focus_handle(),
            initial_focus_applied: false,
            search_input: String::new(),
            search_focused: false,
            search_focus: cx.focus_handle(),
            discover_category: DiscoverCategory::All,
            active_season: 0,
            episode_query: String::new(),
            episode_query_focused: false,
            episode_focus: cx.focus_handle(),
            addon_url_input: String::new(),
            addon_url_focused: false,
            addon_url_focus: cx.focus_handle(),
            addon_search: String::new(),
            addon_search_focused: false,
            addon_search_focus: cx.focus_handle(),
            addon_show_url_form: false,
            addon_tab: AddonTab::Installed,
            plugin_repo_input: String::new(),
            plugin_repo_focused: false,
            plugin_repo_focus: cx.focus_handle(),
            plugin_settings_key: None,
            plugin_settings_input: String::new(),
            plugin_settings_focused: false,
            plugin_settings_focus: cx.focus_handle(),
            direct_source_name_input: String::new(),
            direct_source_edit_id: None,
            direct_source_name_focused: false,
            direct_source_name_focus: cx.focus_handle(),
            direct_source_url_input: String::new(),
            direct_source_url_focused: false,
            direct_source_url_focus: cx.focus_handle(),
            direct_discover_input: String::new(),
            direct_discover_focused: false,
            direct_discover_focus: cx.focus_handle(),
            local_root_input: String::new(),
            local_root_focused: false,
            local_root_focus: cx.focus_handle(),
            direct_source_kind: crate::direct_sources::types::CustomSourceKind::M3u,
            settings_section: SettingsSection::General,
            profile_name_input: String::new(),
            profile_role: "standard",
            profile_name_focused: false,
            profile_name_focus: cx.focus_handle(),
            hero_index: 0,
            hero_hovered: false,
            board_range_inflight: None,
            stream_filter: None,
            player_surface: None,
            player_surface_bounds: (0, 0, 0, 0),
            player_fullscreen: false,
            player_panel: PlayerPanelTab::None,
            _snapshot_task: None,
            _notice_task: None,
            _timer_task: None,
            _quit_subscription: None,
            _startup: startup_context,
        };

        // Graceful shutdown: abort background work, close subscriptions and
        // checkpoint the shared SENZO database before the process exits.
        let quit_backend = app.backend.clone();
        app._quit_subscription = Some(cx.on_app_quit(move |_this, _cx| {
            let backend = quit_backend.clone();
            async move {
                if let Some(backend) = backend {
                    backend.shutdown().await;
                }
                logging::info("application: quit complete");
            }
        }));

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
                            let hero_len = snapshot.hero_slides.len();
                            app.snapshot = snapshot;
                            if hero_len > 0 && app.hero_index >= hero_len {
                                app.hero_index = 0;
                            }
                            if let Some(index) = app.board_range_inflight
                                && app
                                    .snapshot
                                    .catalogs
                                    .get(index)
                                    .is_none_or(|catalog| !catalog.is_unloaded)
                            {
                                app.board_range_inflight = None;
                            }
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }

        // Notices (install feedback, deep-link rejection, errors) arrive from
        // the service event hub and surface as transient toasts.
        if let Some(backend) = app.backend.as_ref() {
            let mut subscription = backend.subscribe(TopicFilter::all());
            app._notice_task = Some(cx.spawn(async move |this, cx| {
                while let Some(event) = subscription.recv().await {
                    let Some(message) = event.notice() else {
                        continue;
                    };
                    let message = message.to_owned();
                    if this
                        .update(cx, |app, cx| {
                            let tone = if message.to_lowercase().contains("fail")
                                || message.to_lowercase().contains("could not")
                                || message.to_lowercase().contains("cannot")
                                || message.to_lowercase().contains("not available")
                            {
                                theme::DANGER
                            } else {
                                theme::ACCENT
                            };
                            app.toasts.push(Toast {
                                message,
                                tone,
                                expires_at: Instant::now()
                                    + Duration::from_millis(theme::TOAST_DURATION_MS),
                            });
                            if app.toasts.len() > 5 {
                                let overflow = app.toasts.len() - 5;
                                app.toasts.drain(0..overflow);
                            }
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }

        // Periodic timer: hero carousel rotation and toast expiry.
        app._timer_task = Some(cx.spawn(async move |this, cx| {
            let mut hero_ticks: u64 = 0;
            let rotation_ticks = (theme::HERO_ROTATION_MS / 250).max(1);
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                hero_ticks += 1;
                let rotate = hero_ticks >= rotation_ticks;
                if rotate {
                    hero_ticks = 0;
                }
                if this
                    .update(cx, |app, cx| {
                        let mut changed = false;
                        let now = Instant::now();
                        let before = app.toasts.len();
                        app.toasts.retain(|toast| toast.expires_at > now);
                        if app.toasts.len() != before {
                            changed = true;
                        }
                        if rotate
                            && app.route == Route::Tab(Tab::Board)
                            && !app.hero_hovered
                            && app.snapshot.hero_slides.len() > 1
                        {
                            app.hero_index = (app.hero_index + 1) % app.snapshot.hero_slides.len();
                            changed = true;
                        }
                        if changed {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));

        app
    }

    pub(crate) fn send(&self, command: ServiceCommand) {
        if let Some(backend) = &self.backend {
            backend.send(command);
        }
    }

    pub(crate) fn active_tab(&self) -> Option<Tab> {
        match &self.route {
            Route::Tab(tab) => Some(*tab),
            _ => None,
        }
    }

    pub(crate) fn blur_inputs(&mut self) {
        self.search_focused = false;
        self.episode_query_focused = false;
        self.addon_url_focused = false;
        self.addon_search_focused = false;
        self.profile_name_focused = false;
        self.plugin_repo_focused = false;
        self.direct_source_name_focused = false;
        self.direct_source_url_focused = false;
        self.direct_discover_focused = false;
        self.local_root_focused = false;
    }

    pub(crate) fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route == route {
            cx.notify();
            return;
        }
        let leaving_player = self.route == Route::Player && route != Route::Player;
        if leaving_player {
            self.leave_player();
        }
        if let Route::Details { .. } = route {
            self.episode_query.clear();
            self.episode_query_focused = false;
            self.active_season = 0;
            self.stream_filter = None;
        }
        self.history.truncate(self.history_index + 1);
        self.history.push(route.clone());
        self.history_index = self.history.len() - 1;
        self.route = route;
        self.blur_inputs();
        cx.notify();
    }

    pub(crate) fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.modal = None;
        match tab {
            Tab::Calendar => self.send(ServiceCommand::CalendarOpen),
            Tab::Addons => self.send(ServiceCommand::LoadRemoteAddons),
            _ => {}
        }
        self.navigate(Route::Tab(tab), cx);
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if self.history_index == 0 {
            return;
        }
        self.history_index -= 1;
        let route = self.history[self.history_index].clone();
        if self.route == Route::Player && route != Route::Player {
            self.leave_player();
        }
        self.route = route;
        self.blur_inputs();
        cx.notify();
    }

    /// Stops playback when leaving the player route. The child video surface
    /// is dropped on the GPUI thread once the service host reports playback
    /// inactive, so MPV never renders into a destroyed window.
    pub(crate) fn leave_player(&mut self) {
        self.send(ServiceCommand::StopPlayback);
        self.player_fullscreen = false;
    }

    pub(crate) fn forward(&mut self, cx: &mut Context<Self>) {
        if self.history_index + 1 >= self.history.len() {
            return;
        }
        self.history_index += 1;
        let route = self.history[self.history_index].clone();
        if let Route::Details { .. } = route {
            self.episode_query.clear();
            self.episode_query_focused = false;
            self.active_season = 0;
            self.stream_filter = None;
        }
        self.route = route;
        self.blur_inputs();
        cx.notify();
    }

    pub(crate) fn open_details(
        &mut self,
        id: String,
        media_type: String,
        video_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.send(ServiceCommand::OpenDetails {
            id: id.clone(),
            media_type: media_type.clone(),
            video_id: video_id.clone(),
        });
        self.navigate(
            Route::Details {
                id,
                media_type,
                video_id,
            },
            cx,
        );
    }

    pub(crate) fn submit_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search_input.trim().to_owned();
        if query.is_empty() {
            return;
        }
        self.send(ServiceCommand::SubmitSearch(query.clone()));
        self.search_focused = false;
        window.focus(&self.root_focus, cx);
        self.navigate(Route::Search { query }, cx);
    }

    pub(crate) fn handle_search_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        match key {
            "enter" => {
                cx.stop_propagation();
                self.submit_search(window, cx);
            }
            "escape" => {
                cx.stop_propagation();
                self.search_input.clear();
                self.search_focused = false;
                self.send(ServiceCommand::ClearSearch);
                window.focus(&self.root_focus, cx);
                cx.notify();
            }
            "backspace" => {
                cx.stop_propagation();
                self.search_input.pop();
                let query = self.search_input.clone();
                self.send(ServiceCommand::LocalSearchChanged(query));
                cx.notify();
            }
            _ => {
                if let Some(ch) = event.keystroke.key_char.as_deref()
                    && !ch.is_empty()
                    && !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.platform
                    && !event.keystroke.modifiers.alt
                {
                    if self.search_input.chars().count() < 120 {
                        self.search_input.push_str(ch);
                    }
                    cx.stop_propagation();
                    let query = self.search_input.clone();
                    self.send(ServiceCommand::LocalSearchChanged(query));
                    cx.notify();
                }
            }
        }
    }

    fn handle_root_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        if key == "tab" {
            if modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            cx.stop_propagation();
            return;
        }
        if key == "escape" {
            if self.modal.is_some() {
                self.close_modal(cx);
            } else if self.route == Route::Player {
                if self.snapshot.settings.core.esc_exit_fullscreen && self.player_fullscreen {
                    self.toggle_player_fullscreen(window, cx);
                }
            } else if self.history_index > 0 {
                self.back(cx);
            }
            return;
        }
        if key == "backspace" && !modifiers.control && !modifiers.platform && !modifiers.alt {
            if self.modal.is_none() && self.history_index > 0 {
                self.back(cx);
            }
            return;
        }
        if modifiers.control || modifiers.platform {
            if key == "backspace" {
                self.forward(cx);
            }
            return;
        }
        if modifiers.alt {
            if key == "left" || key == "arrowleft" {
                self.back(cx);
            } else if key == "right" || key == "arrowright" {
                self.forward(cx);
            }
            return;
        }
        if self.route == Route::Player {
            self.handle_player_key(key, window, cx);
            return;
        }
        if self.modal.is_some() {
            return;
        }
        // 1..8 switch primary tabs, matching the Slint key bindings.
        if let Ok(index) = key.parse::<usize>()
            && (1..=Tab::ALL.len()).contains(&index)
        {
            let tab = Tab::ALL[index - 1];
            self.select_tab(tab, cx);
        }
    }

    pub(crate) fn open_modal(&mut self, modal: Modal, cx: &mut Context<Self>) {
        self.blur_inputs();
        self.modal = Some(modal);
        if modal == Modal::Profiles {
            self.send(ServiceCommand::LoadProfiles);
        }
        cx.notify();
    }

    pub(crate) fn close_modal(&mut self, cx: &mut Context<Self>) {
        if self.modal == Some(Modal::AddonDetails) {
            self.send(ServiceCommand::CloseAddonDetails);
        }
        self.modal = None;
        self.blur_inputs();
        cx.notify();
    }

    fn render_top_bar(&self, cx: &mut Context<Self>, metrics: ShellMetrics) -> Div {
        let living_room = self.snapshot.settings.app.living_room_mode;
        let profile_label = if self.snapshot.profile_name.is_empty() {
            "Local Profile".to_owned()
        } else {
            self.snapshot.profile_name.clone()
        };

        let brand_meta = if metrics.narrow {
            None
        } else {
            Some(div().w(px(1.0)).h(px(22.0)).bg(rgba(theme::DIVIDER)))
        };
        let profile_meta = if metrics.narrow {
            None
        } else {
            Some(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::TEXT_MUTED))
                    .child(if living_room {
                        "LIVING ROOM".to_owned()
                    } else {
                        profile_label.clone()
                    }),
            )
        };

        let brand = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .flex_none()
            .child(
                div()
                    .text_size(px(24.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::ACCENT))
                    .child("SENZO"),
            )
            .children(brand_meta)
            .children(profile_meta);

        let search_placeholder = if metrics.narrow {
            "Search…"
        } else {
            "Search or paste link"
        };
        let search = div()
            .relative()
            .w(px(metrics.search_width))
            .flex_none()
            .child(
                components::text_input_shell(
                    "global-search",
                    &self.search_input,
                    search_placeholder,
                    self.search_focused,
                    &self.search_focus,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.search_focused = true;
                    window.focus(&this.search_focus, cx);
                    cx.notify();
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.handle_search_key(event, window, cx);
                }))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(15.0))
                        .text_color(rgb(theme::TEXT_MUTED))
                        .child("⌕"),
                ),
            );

        let suggestions = if self.search_focused
            && !self.snapshot.search.suggestions.is_empty()
            && !matches!(self.route, Route::Search { .. })
        {
            let mut panel = div()
                .absolute()
                .top(px(46.0))
                .left(px(0.0))
                .w(px(metrics.search_width))
                .p(px(6.0))
                .rounded(px(theme::RADIUS_CARD))
                .bg(rgb(theme::CARD_BACKGROUND))
                .border_1()
                .border_color(rgb(theme::CARD_BORDER))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .occlude();
            for (index, suggestion) in self.snapshot.search.suggestions.iter().take(5).enumerate() {
                let title = suggestion.name.clone();
                let query = suggestion.name.clone();
                panel = panel.child(
                    div()
                        .id(SharedString::from(format!("header-suggestion-{index}")))
                        .tab_index(0)
                        .aria_label(format!("Search suggestion: {title}"))
                        .focus_visible(|style| style.border_color(rgb(theme::FOCUS_RING)))
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme::SURFACE_RAISED)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(13.0))
                        .text_color(rgb(theme::TEXT_PRIMARY))
                        .child(title)
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(theme::TEXT_MUTED))
                                .child(suggestion.media_type.clone()),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.search_input = query.clone();
                            this.submit_search(window, cx);
                        })),
                );
            }
            Some(panel)
        } else {
            None
        };

        let profile_button_label = if metrics.compact {
            "Profile".to_owned()
        } else {
            format!(
                "{} · {}",
                profile_label,
                self.snapshot.settings.profiles.len().max(1)
            )
        };
        let profile_button = components::secondary_button("topbar-profile", profile_button_label)
            .on_click(cx.listener(|this, _, _, cx| this.open_modal(Modal::Profiles, cx)));

        let fullscreen_button = components::ghost_button("topbar-fullscreen", "⛶").on_click(
            cx.listener(|_this, _, window, _cx| {
                window.toggle_fullscreen();
            }),
        );

        div()
            .w_full()
            .flex_none()
            .h(px(metrics.topbar_height))
            .px(px(metrics.horizontal_padding))
            .flex()
            .items_center()
            .gap(px(metrics.topbar_gap))
            .child(brand)
            .child(div().flex_1().min_w(px(0.0)))
            .child(search.children(suggestions))
            .child(div().flex_1().min_w(px(0.0)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_none()
                    .child(profile_button)
                    .child(fullscreen_button),
            )
    }

    fn render_tab_rail(&self, cx: &mut Context<Self>, metrics: ShellMetrics) -> Div {
        let active = self.active_tab();
        div()
            .w_full()
            .flex_none()
            .px(px(metrics.horizontal_padding))
            .pb(px(if metrics.narrow { 8.0 } else { 10.0 }))
            .flex()
            .items_center()
            .gap(px(metrics.nav_gap))
            .children(Tab::ALL.iter().map(|tab| {
                let tab = *tab;
                components::tab_pill(
                    SharedString::from(format!("tab-{}", tab.label())),
                    if metrics.tab_font_compact {
                        tab.compact_label()
                    } else {
                        tab.label()
                    },
                    tab.label(),
                    active == Some(tab),
                    metrics.tab_font_compact,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.focus(&this.root_focus, cx);
                    this.select_tab(tab, cx);
                }))
            }))
    }

    fn render_page_header(&self, cx: &mut Context<Self>, metrics: ShellMetrics) -> Div {
        let (eyebrow, title, subtitle) = match &self.route {
            Route::Tab(tab) => (
                tab.eyebrow().to_owned(),
                tab.label().to_owned(),
                tab.subtitle().to_owned(),
            ),
            Route::Search { query } => (
                "SEARCH".to_owned(),
                "Search".to_owned(),
                if query.is_empty() {
                    "Search across all connected catalogs from one place.".to_owned()
                } else {
                    format!("Results for “{query}” across your connected catalogs.")
                },
            ),
            Route::Details { id, media_type, .. } => {
                let name = self
                    .snapshot
                    .details
                    .as_ref()
                    .filter(|details| &details.id == id)
                    .map(|details| details.name.clone())
                    .unwrap_or_else(|| id.clone());
                (
                    media_type.to_uppercase(),
                    name,
                    "Metadata, episodes, streams, and library actions.".to_owned(),
                )
            }
            Route::Player => ("NOW PLAYING".to_owned(), "Player".to_owned(), String::new()),
        };

        let back_button = if self.history_index > 0 {
            Some(
                components::ghost_button("header-back", "← Back")
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            )
        } else {
            None
        };
        let forward_button = if self.history_index + 1 < self.history.len() {
            Some(
                components::ghost_button("header-forward", "→")
                    .on_click(cx.listener(|this, _, _, cx| this.forward(cx))),
            )
        } else {
            None
        };

        let console_pill = if self.snapshot.settings.app.living_room_mode {
            Some(
                div()
                    .px(px(12.0))
                    .py(px(5.0))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(theme::CARD_BORDER))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::TEXT_SECONDARY))
                    .child("LIVING ROOM CONSOLE"),
            )
        } else {
            None
        };

        div()
            .w_full()
            .flex_none()
            .px(px(metrics.horizontal_padding))
            .pb(px(if metrics.narrow { 10.0 } else { 14.0 }))
            .flex()
            .items_end()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::ACCENT))
                            .child(eyebrow),
                    )
                    .child(
                        div()
                            .text_size(px(metrics.page_title_size))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .truncate()
                            .child(title),
                    )
                    .children(if metrics.show_page_subtitle {
                        Some(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(theme::TEXT_SECONDARY))
                                .truncate()
                                .child(subtitle),
                        )
                    } else {
                        None
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(if metrics.narrow { 4.0 } else { 8.0 }))
                    .flex_none()
                    .flex_wrap()
                    .children(back_button)
                    .children(forward_button)
                    .children(console_pill),
            )
    }

    fn render_toasts(&self, metrics: ShellMetrics) -> Option<Div> {
        if self.toasts.is_empty() {
            return None;
        }
        let mut stack = div()
            .absolute()
            .bottom(px(metrics.horizontal_padding))
            .right(px(metrics.horizontal_padding))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .w(px(metrics.toast_width));
        for toast in self.toasts.iter().rev() {
            stack = stack.child(
                div()
                    .w_full()
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(rgb(theme::CARD_BACKGROUND))
                    .border_1()
                    .border_color(rgb(theme::CARD_BORDER))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .occlude()
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(18.0))
                            .flex_none()
                            .rounded_full()
                            .bg(rgb(toast.tone)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::TEXT_PRIMARY))
                            .child(toast.message.clone()),
                    ),
            );
        }
        Some(stack)
    }

    fn render_modal(&self, cx: &mut Context<Self>, metrics: ShellMetrics) -> Option<Div> {
        let modal = self.modal?;
        let body = match modal {
            Modal::Profiles => self.render_profiles_modal(cx),
            Modal::AddonDetails => self.render_addon_details_modal(cx),
        };
        Some(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .bg(rgba(theme::SCRIM))
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.close_modal(cx);
                    }),
                )
                .child(
                    div()
                        .id("modal-scroll")
                        .w(px(metrics.modal_width))
                        .max_h(px(metrics.modal_max_height))
                        .overflow_y_scroll()
                        .rounded(px(16.0))
                        .bg(rgb(theme::CARD_BACKGROUND))
                        .border_1()
                        .border_color(rgb(theme::CARD_BORDER))
                        .p(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .occlude()
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(|_this, _, _, cx| {
                                cx.stop_propagation();
                            }),
                        )
                        .child(body),
                ),
        )
    }
}

impl Render for SenzoApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let metrics =
            ShellMetrics::from_viewport(viewport.width.as_f32(), viewport.height.as_f32());
        if !self.initial_focus_applied {
            self.initial_focus_applied = true;
            window.focus(&self.root_focus, cx);
        }
        if let Some(error) = &self.startup_error {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(theme::BACKGROUND))
                .p(px(40.0))
                .child(components::state_panel(
                    "SENZO services could not start",
                    &format!(
                        "{error}. The existing SENZO database and core runtime are required to load real data. Fix the error above and relaunch the application."
                    ),
                    theme::DANGER,
                ));
        }
        if self.route != Route::Player && self.player_fullscreen {
            window.toggle_fullscreen();
            self.player_fullscreen = false;
        }
        if self.route != Route::Player
            && !self.snapshot.player.active
            && self.player_surface.is_some()
        {
            self.player_surface = None;
            self.send(ServiceCommand::DetachPlayerSurface);
        }
        if self.route == Route::Player {
            return self.render_player(window, cx);
        }

        let scroll_id = SharedString::from(format!("content-scroll-{}", self.route.key()));
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::BACKGROUND))
            .text_color(rgb(theme::TEXT_PRIMARY))
            .track_focus(&self.root_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.handle_root_key(event, window, cx);
            }))
            .child(self.render_top_bar(cx, metrics))
            .child(self.render_tab_rail(cx, metrics))
            .child(self.render_page_header(cx, metrics))
            .child(
                div()
                    .id(scroll_id)
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_y_scroll()
                    .px(px(metrics.horizontal_padding))
                    .pb(px(32.0))
                    .child(self.render_content(cx)),
            )
            .children(self.render_toasts(metrics))
            .children(self.render_modal(cx, metrics))
    }
}

#[cfg(test)]
mod responsive_layout_tests {
    use super::ShellMetrics;

    #[test]
    fn desktop_viewports_keep_the_full_shell_layout() {
        for (width, height) in [(1280.0, 720.0), (1366.0, 768.0), (1920.0, 1080.0)] {
            let metrics = ShellMetrics::from_viewport(width, height);
            assert!(!metrics.narrow);
            assert!(!metrics.tab_font_compact);
            assert!(metrics.show_page_subtitle);
            assert_eq!(metrics.horizontal_padding, 24.0);
            assert_eq!(metrics.search_width, 440.0);
        }
    }

    #[test]
    fn compact_viewports_reduce_header_and_modal_dimensions() {
        let metrics = ShellMetrics::from_viewport(640.0, 480.0);
        assert!(metrics.narrow);
        assert!(metrics.compact);
        assert!(metrics.tab_font_compact);
        assert!(!metrics.show_page_subtitle);
        assert_eq!(metrics.horizontal_padding, 12.0);
        assert_eq!(metrics.search_width, 180.0);
        assert!(metrics.modal_width < 720.0);
        assert!(metrics.modal_max_height < 640.0);

        // The compact header has no room for page subtitles below 700px.
        assert!(!ShellMetrics::from_viewport(699.0, 480.0).show_page_subtitle);
        assert!(ShellMetrics::from_viewport(700.0, 480.0).show_page_subtitle);
    }

    #[test]
    fn invalid_viewport_values_fall_back_to_safe_dimensions() {
        let metrics = ShellMetrics::from_viewport(f32::NAN, f32::INFINITY);
        assert!(!metrics.narrow);
        assert_eq!(metrics.search_width, 440.0);
        assert_eq!(metrics.modal_width, 720.0);
    }
}
