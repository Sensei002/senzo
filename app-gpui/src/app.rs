//! Root GPUI application entity: shell layout, route history, header search,
//! toasts, modals, and keyboard shortcuts. Pages live in `pages/` and only
//! render snapshots plus dispatch typed service commands.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, Context, Div, FocusHandle, Focusable, FontWeight, KeyDownEvent,
    SharedString, Subscription, Task, Window, div, prelude::*, px, rgb, rgba,
};

use crate::{
    backend::{BackendHandle, ServiceCommand},
    components, logging,
    services::{events::TopicFilter, snapshot::AppSnapshot},
    single_instance::AppCommand,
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
            Self::Addons => "Addons",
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
            Self::Calendar => "Calendar",
            Self::Addons => "Addons",
            Self::Plugins => "Plugins",
            Self::Downloads => "Downloads",
            Self::Settings => "Settings",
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
    CommandPalette,
    Onboarding,
    ProfilePin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilePinAction {
    Switch,
    Set,
    Clear,
    UnlockAdultDirectory,
}

#[derive(Clone, Debug)]
enum PaletteAction {
    GoTab(Tab),
    OpenProfiles,
    OpenShortcuts,
    ReloadBoard,
    ReloadAddons,
    ReloadLibrary,
    ReloadCalendar,
    ToggleFullscreen,
    ClosePlayer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddonTab {
    Installed,
    Browse,
    Directory,
}

impl AddonTab {
    pub const ALL: [Self; 3] = [Self::Installed, Self::Browse, Self::Directory];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Installed => "Installed",
            Self::Browse => "Browse catalog",
            Self::Directory => "Add-on Directory",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Playback,
    Appearance,
    Profiles,
    Shortcuts,
    About,
}

impl SettingsSection {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Playback,
        Self::Appearance,
        Self::Profiles,
        Self::Shortcuts,
        Self::About,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Playback => "Player",
            Self::Appearance => "Appearance",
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
    pub(crate) addon_directory_sort: crate::community_addons::AddonSort,
    pub(crate) addon_directory_category: String,
    pub(crate) addon_directory_type: String,
    pub(crate) addon_directory_page: u32,
    pub(crate) addon_directory_loaded: bool,
    // Plugins and Direct Sources
    pub(crate) plugin_repo_input: String,
    pub(crate) plugin_repo_focused: bool,
    pub(crate) plugin_repo_focus: FocusHandle,
    pub(crate) plugin_repos_open: bool,
    pub(crate) plugin_settings_key: Option<String>,
    pub(crate) plugin_settings_input: String,
    pub(crate) plugin_settings_focused: bool,
    pub(crate) plugin_settings_focus: FocusHandle,
    pub(crate) plugin_provider_search: String,
    pub(crate) plugin_provider_search_focused: bool,
    pub(crate) plugin_provider_search_focus: FocusHandle,
    pub(crate) plugin_filter_type: String,
    pub(crate) plugin_filter_enabled: String,
    pub(crate) plugin_filter_repo: String,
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
    pub(crate) profile_pin_input: String,
    pub(crate) profile_pin_focused: bool,
    pub(crate) profile_pin_focus: FocusHandle,
    pub(crate) profile_pin_target: Option<String>,
    pub(crate) profile_pin_action: Option<ProfilePinAction>,
    // Command palette / onboarding
    pub(crate) palette_query: String,
    pub(crate) palette_focused: bool,
    pub(crate) palette_focus: FocusHandle,
    pub(crate) onboarding_seen: bool,
    // Shortcut editor
    pub(crate) shortcut_edit_action: Option<String>,
    pub(crate) shortcut_input: String,
    pub(crate) shortcut_input_focused: bool,
    pub(crate) shortcut_input_focus: FocusHandle,
    // Appearance editor
    pub(crate) theme_editor_token: String,
    pub(crate) theme_editor_hex: String,
    pub(crate) theme_editor_focused: bool,
    pub(crate) theme_editor_focus: FocusHandle,
    // Board hero carousel and lazy shelf loading
    pub(crate) hero_index: usize,
    pub(crate) hero_hovered: bool,
    pub(crate) board_range_inflight: Option<usize>,
    // Player / details sources
    pub(crate) stream_filter: Option<String>,
    pub(crate) details_sources_open: bool,
    pub(crate) sources_ranking_mode: String,
    pub(crate) sources_show_filtered: bool,
    pub(crate) player_surface: Option<crate::platform::win32::ChildWindow>,
    pub(crate) player_surface_bounds: (i32, i32, i32, i32),
    pub(crate) player_parent_hwnd: Option<isize>,
    pub(crate) player_fullscreen: bool,
    pub(crate) player_controls_visible: bool,
    pub(crate) player_last_activity: std::time::Instant,
    pub(crate) player_last_cursor_pos: Option<(i32, i32)>,
    pub(crate) player_controls_task: Option<gpui::Task<()>>,
    pub(crate) player_seek_dragging: bool,
    pub(crate) player_volume_dragging: bool,
    pub(crate) player_volume_drag_start_x: f32,
    pub(crate) player_volume_drag_start_value: f64,
    pub(crate) player_exit_fullscreen_requested: bool,
    pub(crate) player_seek_hover_ratio: Option<f32>,
    pub(crate) player_seek_hover_seconds: Option<u64>,
    pub(crate) player_seek_hover_last_sent_ms: u64,
    pub(crate) player_panel: PlayerPanelTab,
    // Update
    pub(crate) updater: Arc<crate::updater::Updater>,
    pub(crate) update_status: crate::updater::UpdateStatus,
    pub(crate) installer_launcher: Arc<std::sync::Mutex<Option<crate::updater::InstallerLauncher>>>,
    // Background tasks
    pub(crate) _snapshot_task: Option<Task<()>>,
    pub(crate) _notice_task: Option<Task<()>>,
    pub(crate) _timer_task: Option<Task<()>>,
    pub(crate) _taskbar_task: Option<Task<()>>,
    pub(crate) media_session: Option<crate::platform::media_session::MediaSession>,
    pub(crate) last_media_session_key: Option<(String, bool, u64, Option<String>)>,
    pub(crate) _command_task: Option<Task<()>>,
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
        mut startup_context: Option<StartupContext>,
    ) -> Self {
        let snapshot = backend
            .as_ref()
            .map(|backend| backend.snapshots.borrow().clone())
            .unwrap_or_default();
        let (installer_request, installer_launcher) = crate::updater::installer_handoff();
        let installer_launcher = Arc::new(std::sync::Mutex::new(Some(installer_launcher)));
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
            addon_directory_sort: crate::community_addons::AddonSort::Rising,
            addon_directory_category: "All categories".to_owned(),
            addon_directory_type: "All".to_owned(),
            addon_directory_page: 1,
            addon_directory_loaded: false,
            plugin_repo_input: String::new(),
            plugin_repo_focused: false,
            plugin_repo_focus: cx.focus_handle(),
            plugin_repos_open: false,
            plugin_settings_key: None,
            plugin_settings_input: String::new(),
            plugin_settings_focused: false,
            plugin_settings_focus: cx.focus_handle(),
            plugin_provider_search: String::new(),
            plugin_provider_search_focused: false,
            plugin_provider_search_focus: cx.focus_handle(),
            plugin_filter_type: "all".to_owned(),
            plugin_filter_enabled: "all".to_owned(),
            plugin_filter_repo: "all".to_owned(),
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
            profile_pin_input: String::new(),
            profile_pin_focused: false,
            profile_pin_focus: cx.focus_handle(),
            profile_pin_target: None,
            profile_pin_action: None,
            palette_query: String::new(),
            palette_focused: false,
            palette_focus: cx.focus_handle(),
            onboarding_seen: false,
            shortcut_edit_action: None,
            shortcut_input: String::new(),
            shortcut_input_focused: false,
            shortcut_input_focus: cx.focus_handle(),
            theme_editor_token: "accent".to_owned(),
            theme_editor_hex: "#3AD7F2".to_owned(),
            theme_editor_focused: false,
            theme_editor_focus: cx.focus_handle(),
            hero_index: 0,
            hero_hovered: false,
            board_range_inflight: None,
            stream_filter: None,
            details_sources_open: false,
            sources_ranking_mode: "Smart".to_owned(),
            sources_show_filtered: false,
            player_surface: None,
            player_surface_bounds: (0, 0, 0, 0),
            player_parent_hwnd: None,
            player_fullscreen: false,
            player_controls_visible: true,
            player_last_activity: std::time::Instant::now(),
            player_last_cursor_pos: None,
            player_controls_task: None,
            player_seek_dragging: false,
            player_volume_dragging: false,
            player_volume_drag_start_x: 0.0,
            player_volume_drag_start_value: 1.0,
            player_exit_fullscreen_requested: false,
            player_seek_hover_ratio: None,
            player_seek_hover_seconds: None,
            player_seek_hover_last_sent_ms: 0,
            player_panel: PlayerPanelTab::None,
            updater: Arc::new(crate::updater::Updater::new(installer_request)),
            update_status: crate::updater::UpdateStatus::default(),
            installer_launcher,
            _snapshot_task: None,
            _notice_task: None,
            _timer_task: None,
            _taskbar_task: None,
            media_session: Some(crate::platform::media_session::MediaSession::new()),
            last_media_session_key: None,
            _command_task: None,
            _quit_subscription: None,
            _startup: None,
        };

        let (initial_command, forwarded_commands, start_hidden) =
            if let Some(mut ctx) = startup_context.take() {
                let initial = ctx.initial_command.take();
                let commands = ctx.forwarded_commands.take();
                let hidden = ctx.start_hidden;
                app._startup = Some(ctx);
                (initial, commands, hidden)
            } else {
                (None, None, false)
            };
        let _ = start_hidden; // hidden/tray startup is not fully wired in GPUI yet.

        // Graceful shutdown: abort background work, close subscriptions and
        // checkpoint the shared SENZO database before the process exits.
        let quit_backend = app.backend.clone();
        let quit_installer = app.installer_launcher.clone();
        app._quit_subscription = Some(cx.on_app_quit(move |_this, _cx| {
            let backend = quit_backend.clone();
            let installer_launcher = quit_installer.clone();
            async move {
                if let Some(backend) = backend {
                    backend.shutdown().await;
                }
                if let Some(launcher) = installer_launcher
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
                {
                    if let Err(error) = launcher.launch_pending() {
                        logging::warn(&format!("failed to launch staged installer: {error:#}"));
                    }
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
                            #[cfg(target_os = "windows")]
                            {
                                if app.snapshot.player.active {
                                    let state = if app.snapshot.player.paused {
                                        crate::platform::taskbar_media::ButtonState::Paused
                                    } else {
                                        crate::platform::taskbar_media::ButtonState::Playing
                                    };
                                    crate::platform::taskbar_media::set_state(state);
                                    crate::platform::taskbar_media::set_progress(
                                        (app.snapshot.player.position_ms / 1000) as i64,
                                        (app.snapshot.player.duration_ms / 1000) as i64,
                                    );
                                } else {
                                    crate::platform::taskbar_media::set_state(
                                        crate::platform::taskbar_media::ButtonState::Hidden,
                                    );
                                }
                            }
                            if let Some(session) = app.media_session.clone() {
                                if app.snapshot.player.active {
                                    let title = app.snapshot.player.title.clone();
                                    let subtitle = app.snapshot.player.subtitle.clone();
                                    let poster = app.snapshot.player.poster.clone();
                                    let playing = !app.snapshot.player.paused;
                                    let position_secs =
                                        (app.snapshot.player.position_ms / 1000) as i64;
                                    let duration_secs =
                                        (app.snapshot.player.duration_ms / 1000) as i64;
                                    let key = (
                                        title.clone(),
                                        playing,
                                        (app.snapshot.player.position_ms / 5000),
                                        poster.clone(),
                                    );
                                    if app.last_media_session_key.as_ref() != Some(&key) {
                                        session.set_metadata(
                                            &title,
                                            Some(subtitle.as_str()),
                                            poster.as_deref(),
                                            duration_secs,
                                        );
                                        session.set_playback(playing, position_secs);
                                        app.last_media_session_key = Some(key);
                                    }
                                } else if app.last_media_session_key.take().is_some() {
                                    session.clear();
                                }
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
                                theme::danger()
                            } else {
                                theme::accent()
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

        #[cfg(target_os = "windows")]
        {
            let media_session = app.media_session.clone();
            app._taskbar_task = Some(cx.spawn(async move |_this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(800))
                    .await;
                if let Some(hwnd) = crate::platform::taskbar_media::find_main_window_hwnd() {
                    crate::platform::taskbar_media::init(hwnd);
                    if let Some(session) = media_session {
                        session.attach(Some(hwnd));
                    }
                    crate::logging::info(&format!(
                        "taskbar/media controls attached (hwnd={hwnd:#x})"
                    ));
                } else {
                    crate::logging::warn("taskbar/media controls: could not find main window HWND");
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

        app.onboarding_seen = onboarding_marker_path()
            .map(|p| p.exists())
            .unwrap_or(false);
        if !app.onboarding_seen && app.startup_error.is_none() && !start_hidden {
            app.modal = Some(Modal::Onboarding);
        }

        Self::maybe_upload_pending_crash_report();

        if let Some(command) = initial_command {
            app.handle_app_command(command, cx);
        }
        if let Some(receiver) = forwarded_commands {
            app._command_task = Some(cx.spawn(async move |this, cx| {
                loop {
                    match receiver.try_recv() {
                        Ok(command) => {
                            let updated = this.update(cx, |app, cx| {
                                app.handle_app_command(command, cx);
                                cx.notify();
                            });
                            if updated.is_err() {
                                break;
                            }
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            cx.background_executor()
                                .timer(Duration::from_millis(250))
                                .await;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                    }
                }
            }));
        }

        app
    }

    pub(crate) fn handle_app_command(&mut self, command: AppCommand, cx: &mut Context<Self>) {
        match command {
            AppCommand::Activate => {
                cx.activate(true);
                self.push_notice("SENZO is already running.".to_owned());
            }
            AppCommand::Quit => {
                cx.quit();
            }
            AppCommand::PlayerToggle => {
                if self.snapshot.player.active {
                    self.send(ServiceCommand::TogglePause);
                }
            }
            AppCommand::PlayerPlay => {
                if self.snapshot.player.active && self.snapshot.player.paused {
                    self.send(ServiceCommand::TogglePause);
                }
            }
            AppCommand::PlayerPause => {
                if self.snapshot.player.active && !self.snapshot.player.paused {
                    self.send(ServiceCommand::TogglePause);
                }
            }
            AppCommand::PlayerStop => {
                if self.snapshot.player.active {
                    self.send(ServiceCommand::StopPlayback);
                }
            }
            AppCommand::PlayerNext => {
                if self.snapshot.player.active {
                    self.send(ServiceCommand::PlayNextEpisode);
                }
            }
            AppCommand::PlayerSeekRelativeSecs(delta) => {
                if self.snapshot.player.active {
                    self.send(ServiceCommand::SeekRelative {
                        delta_ms: delta.saturating_mul(1000),
                    });
                }
            }
            AppCommand::PlayerSeekFraction(fraction_bits) => {
                if self.snapshot.player.active {
                    let duration = self.snapshot.player.duration_ms as f64;
                    if duration > 0.0 {
                        let fraction = f32::from_bits(fraction_bits).clamp(0.0, 1.0);
                        let position_ms = (duration * f64::from(fraction))
                            .round()
                            .clamp(0.0, duration) as u64;
                        self.send(ServiceCommand::SeekAbsolute { position_ms });
                    }
                }
            }
            AppCommand::Open(value) => {
                let lower = value.to_ascii_lowercase();
                if lower.starts_with("magnet:")
                    || lower.ends_with(".torrent")
                    || lower.starts_with("http://")
                    || lower.starts_with("https://")
                {
                    let is_torrent = lower.starts_with("magnet:") || lower.ends_with(".torrent");
                    self.send(ServiceCommand::PlayExternalStream {
                        url: value.clone(),
                        headers: Vec::new(),
                        title: if is_torrent {
                            "Torrent stream".to_owned()
                        } else {
                            "External stream".to_owned()
                        },
                        subtitle: value.clone(),
                    });
                    self.navigate(Route::Player, cx);
                    return;
                }
                match parse_stremio_deep_link(&value) {
                    Some(DeepLinkAction::Details {
                        media_type,
                        id,
                        video_id,
                    }) => {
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
                    Some(DeepLinkAction::Search(query)) => {
                        self.search_input = query.clone();
                        self.navigate(
                            Route::Search {
                                query: query.clone(),
                            },
                            cx,
                        );
                        self.send(ServiceCommand::SubmitSearch(query.clone()));
                    }
                    None => {
                        self.push_notice(format!("Unsupported deep link: {value}"));
                        logging::warn(&format!("unsupported deep link: {value}"));
                    }
                }
            }
        }
    }

    pub(crate) fn push_notice(&mut self, message: String) {
        let tone = if message.to_lowercase().contains("fail")
            || message.to_lowercase().contains("could not")
            || message.to_lowercase().contains("cannot")
            || message.to_lowercase().contains("unsupported")
            || message.to_lowercase().contains("not wired")
        {
            theme::danger()
        } else {
            theme::accent()
        };
        self.toasts.push(Toast {
            message,
            tone,
            expires_at: Instant::now() + Duration::from_millis(theme::TOAST_DURATION_MS),
        });
    }

    fn maybe_upload_pending_crash_report() {
        let Some(endpoint) = crate::pages::settings::crash_report_endpoint() else {
            return;
        };
        if !crate::logging::has_pending_crash_marker() {
            return;
        }
        // Consume the marker before upload attempt to avoid repeated startup loops.
        let marker = crate::logging::take_pending_crash_marker();
        std::thread::spawn(move || {
            match crate::pages::settings::upload_diagnostics_bundle(&endpoint) {
                Ok(message) => {
                    crate::logging::info(&format!("automatic crash report upload: {message}"));
                }
                Err(error) => {
                    crate::logging::warn(&format!("automatic crash report upload failed: {error}"));
                    // Preserve a marker for a later manual/next-start retry.
                    if let Some(marker) = marker {
                        let retry_path = senzo_storage::paths::get()
                            .logs()
                            .join("crash-report.pending.txt");
                        let _ = std::fs::write(retry_path, marker);
                    }
                }
            }
        });
    }

    pub(crate) fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.update_status.checking || self.update_status.installing {
            return;
        }
        self.update_status.checking = true;
        self.update_status.last_error = None;
        self.push_notice("Checking for updates...".to_owned());
        cx.notify();
        let updater = self.updater.clone();
        cx.spawn(async move |this, cx| {
            let result = std::thread::spawn(move || updater.check())
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("update check thread panicked")));
            let _ = this.update(cx, |app, cx| {
                app.update_status.checking = false;
                match result {
                    Ok(Some(update)) => {
                        app.update_status.available_version = Some(update.version.clone());
                        app.update_status.release_url = Some(update.release_url.clone());
                        app.update_status.release_notes = Some(update.release_notes.clone());
                        app.update_status.can_install = update.can_install;
                        app.update_status.download_size = update.download_size;
                        app.update_status.up_to_date = false;
                        app.update_status.last_error = None;
                        app.push_notice(format!(
                            "Update available: v{} (current v{}).",
                            update.version,
                            env!("CARGO_PKG_VERSION")
                        ));
                    }
                    Ok(None) => {
                        app.update_status.available_version = None;
                        app.update_status.release_url = None;
                        app.update_status.release_notes = None;
                        app.update_status.can_install = false;
                        app.update_status.download_size = None;
                        app.update_status.up_to_date = true;
                        app.update_status.last_error = None;
                        app.push_notice(format!(
                            "SENZO is up to date (v{}).",
                            env!("CARGO_PKG_VERSION")
                        ));
                    }
                    Err(error) => {
                        app.update_status.last_error = Some(format!("{error:#}"));
                        app.push_notice(format!("Update check failed: {error:#}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn install_update(&mut self, cx: &mut Context<Self>) {
        if self.update_status.checking || self.update_status.installing {
            return;
        }
        if self.update_status.available_version.is_none() {
            self.push_notice("No update is available to install.".to_owned());
            cx.notify();
            return;
        }
        self.update_status.installing = true;
        self.update_status.last_error = None;
        self.push_notice("Downloading update...".to_owned());
        cx.notify();
        let updater = self.updater.clone();
        cx.spawn(async move |this, cx| {
            let result = std::thread::spawn(move || updater.install())
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("update install thread panicked")));
            let _ = this.update(cx, |app, cx| {
                app.update_status.installing = false;
                match result {
                    Ok(true) => {
                        app.push_notice(
                            "Update downloaded and verified. Restarting to install...".to_owned(),
                        );
                        cx.notify();
                        // Quit; the staged installer is launched by the quit handler.
                        cx.quit();
                    }
                    Ok(false) => {
                        app.push_notice("Opened release page for this update.".to_owned());
                        cx.notify();
                    }
                    Err(error) => {
                        app.update_status.last_error = Some(format!("{error:#}"));
                        app.push_notice(format!("Update install failed: {error:#}"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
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
        self.plugin_settings_focused = false;
        self.plugin_provider_search_focused = false;
        self.direct_source_name_focused = false;
        self.direct_source_url_focused = false;
        self.direct_discover_focused = false;
        self.local_root_focused = false;
        self.shortcut_input_focused = false;
        self.theme_editor_focused = false;
    }

    fn sync_discord_page(&self) {
        let (label, detail) = match &self.route {
            Route::Tab(Tab::Board) => ("Browsing".to_owned(), "Home".to_owned()),
            Route::Tab(Tab::Discover) => ("Browsing".to_owned(), "Discover".to_owned()),
            Route::Tab(Tab::Library) => ("Browsing".to_owned(), "Library".to_owned()),
            Route::Tab(Tab::Calendar) => ("Browsing".to_owned(), "Calendar".to_owned()),
            Route::Tab(Tab::Addons) => ("Browsing".to_owned(), "Add-ons".to_owned()),
            Route::Tab(Tab::Plugins) => ("Browsing".to_owned(), "Plugins".to_owned()),
            Route::Tab(Tab::Downloads) => ("Browsing".to_owned(), "Downloads".to_owned()),
            Route::Tab(Tab::Settings) => ("Browsing".to_owned(), "Settings".to_owned()),
            Route::Search { query } => ("Searching".to_owned(), query.clone()),
            Route::Details { .. } => ("Browsing".to_owned(), "Details".to_owned()),
            Route::Player => return,
        };
        self.send(ServiceCommand::SetDiscordPage { label, detail });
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
            self.details_sources_open = false;
        }
        self.history.truncate(self.history_index + 1);
        self.history.push(route.clone());
        self.history_index = self.history.len() - 1;
        self.route = route;
        self.blur_inputs();
        self.sync_discord_page();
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
        self.sync_discord_page();
        cx.notify();
    }

    /// Stops playback when leaving the player route. The child video surface
    /// is dropped on the GPUI thread once the service host reports playback
    /// inactive, so MPV never renders into a destroyed window.
    pub(crate) fn leave_player(&mut self) {
        self.send(ServiceCommand::StopPlayback);
        self.player_fullscreen = false;
        self.player_exit_fullscreen_requested = true;
        self.player_controls_visible = true;
        self.player_last_cursor_pos = None;
        self.player_controls_task = None;
        self.player_seek_dragging = false;
        self.player_volume_dragging = false;
        self.player_volume_drag_start_x = 0.0;
        self.player_volume_drag_start_value = 1.0;
    }

    pub(crate) fn note_player_activity(&mut self, cx: &mut Context<Self>) {
        self.player_last_activity = std::time::Instant::now();
        if !self.player_controls_visible {
            self.player_controls_visible = true;
            cx.notify();
        }
    }

    pub(crate) fn ensure_player_controls_task(&mut self, cx: &mut Context<Self>) {
        if self.player_controls_task.is_some() || self.route != Route::Player {
            return;
        }
        self.player_controls_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(250))
                    .await;
                let keep_running = this
                    .update(cx, |app, cx| {
                        if app.route != Route::Player {
                            app.player_controls_task = None;
                            return false;
                        }
                        let Some((cxp, cyp)) = crate::platform::win32::cursor_screen_pos() else {
                            return true;
                        };
                        let moved = app.player_last_cursor_pos != Some((cxp, cyp));
                        app.player_last_cursor_pos = Some((cxp, cyp));

                        let in_window = app
                            .player_parent_hwnd
                            .map(crate::platform::win32::cursor_in_window)
                            .unwrap_or(false);
                        let in_video = app
                            .player_surface
                            .as_ref()
                            .map(|child| crate::platform::win32::cursor_in_window(child.raw()))
                            .unwrap_or(false);

                        // Mouse movement over the video HWND doesn't reach GPUI; the
                        // global cursor poll is the only signal for that region.
                        if moved && (in_video || in_window) {
                            app.player_last_activity = std::time::Instant::now();
                            if !app.player_controls_visible {
                                app.player_controls_visible = true;
                                cx.notify();
                            }
                            return true;
                        }

                        let playing = app.snapshot.player.active
                            && !app.snapshot.player.paused
                            && !app.snapshot.player.loading
                            && !app.snapshot.player.buffering
                            && app.snapshot.player.error.is_none();
                        let idle = app.player_last_activity.elapsed().as_millis() >= 3000;
                        if playing
                            && idle
                            && app.player_controls_visible
                            && app.player_panel == crate::app::PlayerPanelTab::None
                        {
                            app.player_controls_visible = false;
                            cx.notify();
                        }
                        true
                    })
                    .ok()
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        }));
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
            self.details_sources_open = false;
        }
        if self.route == Route::Player && route != Route::Player {
            self.leave_player();
        }
        self.route = route;
        self.blur_inputs();
        self.sync_discord_page();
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
        let lower = query.to_ascii_lowercase();
        if lower.starts_with("magnet:")
            || lower.ends_with(".torrent")
            || lower.starts_with("stremio:")
            || lower.starts_with("http://")
            || lower.starts_with("https://")
        {
            self.search_focused = false;
            window.focus(&self.root_focus, cx);
            self.handle_app_command(AppCommand::Open(query), cx);
            return;
        }
        self.send(ServiceCommand::SubmitSearch(query.clone()));
        self.search_focused = false;
        window.focus(&self.root_focus, cx);
        self.navigate(Route::Search { query }, cx);
    }

    pub(crate) fn handle_palette_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        match key {
            "enter" => {
                cx.stop_propagation();
                self.run_palette_selection(cx);
            }
            "escape" => {
                cx.stop_propagation();
                self.close_modal(cx);
            }
            "backspace" => {
                cx.stop_propagation();
                self.palette_query.pop();
                cx.notify();
            }
            _ => {
                if let Some(ch) = event.keystroke.key_char.as_deref()
                    && !ch.is_empty()
                    && !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.platform
                    && !event.keystroke.modifiers.alt
                {
                    if self.palette_query.chars().count() < 80 {
                        self.palette_query.push_str(ch);
                    }
                    cx.stop_propagation();
                    cx.notify();
                } else if key == "tab" {
                    // let focus move naturally
                }
            }
        }
        let _ = window;
    }

    pub(crate) fn dismiss_onboarding(&mut self, cx: &mut Context<Self>) {
        self.onboarding_seen = true;
        if let Ok(path) = onboarding_marker_path() {
            let _ =
                std::fs::create_dir_all(path.parent().unwrap_or_else(|| std::path::Path::new(".")));
            let _ = std::fs::write(path, b"1");
        }
        self.close_modal(cx);
    }

    pub(crate) fn handle_theme_editor_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        match key {
            "enter" => {
                cx.stop_propagation();
                crate::pages::settings::apply_theme_token_hex(
                    &self.theme_editor_token,
                    &self.theme_editor_hex,
                );
                let _ = crate::pages::settings::save_current_theme_config(
                    &self.theme_editor_token,
                    &self.theme_editor_hex,
                );
                self.push_notice(format!("Applied token {}.", self.theme_editor_token));
                cx.notify();
            }
            "escape" => {
                cx.stop_propagation();
                self.theme_editor_focused = false;
                window.focus(&self.root_focus, cx);
                cx.notify();
            }
            "backspace" => {
                cx.stop_propagation();
                self.theme_editor_hex.pop();
                cx.notify();
            }
            _ => {
                if let Some(ch) = event.keystroke.key_char.as_deref()
                    && !ch.is_empty()
                    && !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.platform
                    && !event.keystroke.modifiers.alt
                {
                    if self.theme_editor_hex.chars().count() < 16 {
                        self.theme_editor_hex.push_str(ch);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }
            }
        }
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

    fn shortcut_matches(event: &KeyDownEvent, binding: &str) -> bool {
        let binding = binding.trim().to_ascii_lowercase();
        if binding.is_empty() {
            return false;
        }
        let mut want_ctrl = false;
        let mut want_alt = false;
        let mut want_shift = false;
        let mut key = String::new();
        for part in binding.split('+') {
            match part.trim() {
                "ctrl" | "control" | "cmd" | "command" => want_ctrl = true,
                "alt" | "option" => want_alt = true,
                "shift" => want_shift = true,
                other => key = other.to_owned(),
            }
        }
        if key.is_empty() {
            return false;
        }
        let mods = &event.keystroke.modifiers;
        let has_ctrl = mods.control || mods.platform;
        has_ctrl == want_ctrl
            && mods.alt == want_alt
            && mods.shift == want_shift
            && event.keystroke.key.to_ascii_lowercase() == key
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
                let window_fullscreen = window.is_fullscreen();
                if self.player_fullscreen || window_fullscreen {
                    if self.snapshot.settings.core.esc_exit_fullscreen || window_fullscreen {
                        self.set_player_fullscreen(false, window, cx);
                    } else {
                        self.leave_player();
                        self.back(cx);
                    }
                } else {
                    self.leave_player();
                    self.back(cx);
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
                return;
            }
            let palette_binding = self.snapshot.settings.app.shortcut_palette.clone();
            let is_palette =
                key == "k" || key == "p" || Self::shortcut_matches(event, &palette_binding);
            if is_palette {
                if self.modal == Some(Modal::CommandPalette) {
                    self.close_modal(cx);
                } else {
                    self.palette_query.clear();
                    self.palette_focused = true;
                    self.open_modal(Modal::CommandPalette, cx);
                }
                return;
            }
            return;
        }
        if Self::shortcut_matches(event, &self.snapshot.settings.app.shortcut_palette.clone()) {
            if self.modal == Some(Modal::CommandPalette) {
                self.close_modal(cx);
            } else {
                self.palette_query.clear();
                self.palette_focused = true;
                self.open_modal(Modal::CommandPalette, cx);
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
        if self.modal == Some(Modal::CommandPalette) {
            match key {
                "enter" => {
                    cx.stop_propagation();
                    self.run_palette_selection(cx);
                    return;
                }
                "backspace" => {
                    cx.stop_propagation();
                    self.palette_query.pop();
                    cx.notify();
                    return;
                }
                _ => {
                    if let Some(ch) = event.keystroke.key_char.as_deref()
                        && !ch.is_empty()
                        && !event.keystroke.modifiers.control
                        && !event.keystroke.modifiers.platform
                        && !event.keystroke.modifiers.alt
                    {
                        if self.palette_query.chars().count() < 80 {
                            self.palette_query.push_str(ch);
                        }
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                }
            }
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
        if self.modal == Some(Modal::CommandPalette) {
            self.palette_query.clear();
            self.palette_focused = false;
        }
        self.modal = None;
        self.blur_inputs();
        cx.notify();
    }

    fn render_top_bar(&self, cx: &mut Context<Self>, metrics: ShellMetrics) -> Div {
        let living_room = self.snapshot.settings.app.living_room_mode;

        let brand = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .flex_none()
            .child(
                senzo_brand_logo()
                    .w(px(132.0))
                    .h(px(42.0))
                    .object_fit(gpui::ObjectFit::Contain),
            )
            .child(div().w(px(1.0)).h(px(22.0)).bg(rgba(theme::divider())))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::text_muted()))
                    .child(if living_room {
                        "LIVING ROOM"
                    } else {
                        "LOCAL PROFILE"
                    }),
            );

        let search_placeholder = if metrics.narrow {
            "Search..."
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
                        .text_color(rgb(theme::text_muted()))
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
                .bg(rgb(theme::card_background()))
                .border_1()
                .border_color(rgb(theme::card_border()))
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
                        .focus_visible(|style| style.border_color(rgb(theme::focus_ring())))
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme::surface_raised())))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(13.0))
                        .text_color(rgb(theme::text_primary()))
                        .child(title)
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(theme::text_muted()))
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

        let fullscreen_button = div()
            .id("topbar-fullscreen")
            .w(px(36.0))
            .h(px(36.0))
            .rounded(px(10.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(px(16.0))
            .text_color(rgb(theme::text_muted()))
            .hover(|style| {
                style
                    .bg(rgba(theme::overlay()))
                    .text_color(rgb(theme::text_primary()))
            })
            .child("⛶")
            .on_click(cx.listener(|_this, _, window, _cx| {
                window.toggle_fullscreen();
            }));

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
                    .justify_end()
                    .w(px(132.0))
                    .flex_none()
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
        let show = match &self.route {
            Route::Tab(Tab::Board) => false,
            Route::Tab(Tab::Plugins) => false,
            Route::Tab(_) => true,
            Route::Search { .. } => true,
            Route::Details { .. } => false,
            Route::Player => false,
        };
        if !show {
            return div().w_full().h(px(0.0)).flex_none();
        }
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
                    format!("Results for \"{query}\" across your connected catalogs.")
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
                components::ghost_button("header-back", "< Back")
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            )
        } else {
            None
        };
        let forward_button = if self.history_index + 1 < self.history.len() {
            Some(
                components::ghost_button("header-forward", "Forward >")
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
                    .border_color(rgb(theme::card_border()))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::text_secondary()))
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
                            .text_color(rgb(theme::accent()))
                            .child(eyebrow),
                    )
                    .child(
                        div()
                            .text_size(px(metrics.page_title_size))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::text_primary()))
                            .truncate()
                            .child(title),
                    )
                    .children(if metrics.show_page_subtitle {
                        Some(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(theme::text_secondary()))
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
        for (index, toast) in self.toasts.iter().rev().enumerate() {
            let toast_id = SharedString::from(format!("toast-{index}-{}", toast.message));
            stack = stack.child(
                div()
                    .w_full()
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(rgb(theme::card_background()))
                    .border_1()
                    .border_color(rgb(theme::card_border()))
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
                            .text_color(rgb(theme::text_primary()))
                            .child(toast.message.clone()),
                    )
                    .with_animation(
                        toast_id,
                        Animation::new(Duration::from_millis(220))
                            .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                        |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 6.0)),
                    ),
            );
        }
        Some(stack)
    }

    fn palette_actions(&self) -> Vec<(String, String, PaletteAction)> {
        let mut actions = vec![
            (
                "Go to Board".to_owned(),
                "Navigate home".to_owned(),
                PaletteAction::GoTab(Tab::Board),
            ),
            (
                "Go to Discover".to_owned(),
                "Browse catalogs".to_owned(),
                PaletteAction::GoTab(Tab::Discover),
            ),
            (
                "Go to Library".to_owned(),
                "Saved media and local files".to_owned(),
                PaletteAction::GoTab(Tab::Library),
            ),
            (
                "Go to Calendar".to_owned(),
                "Upcoming episodes".to_owned(),
                PaletteAction::GoTab(Tab::Calendar),
            ),
            (
                "Go to Add-ons".to_owned(),
                "Manage add-ons".to_owned(),
                PaletteAction::GoTab(Tab::Addons),
            ),
            (
                "Go to Plugins".to_owned(),
                "Plugins and Direct Sources".to_owned(),
                PaletteAction::GoTab(Tab::Plugins),
            ),
            (
                "Go to Downloads".to_owned(),
                "Downloads and local media".to_owned(),
                PaletteAction::GoTab(Tab::Downloads),
            ),
            (
                "Go to Settings".to_owned(),
                "App settings".to_owned(),
                PaletteAction::GoTab(Tab::Settings),
            ),
            (
                "Open Profiles".to_owned(),
                "Switch or create profile".to_owned(),
                PaletteAction::OpenProfiles,
            ),
            (
                "Open Shortcuts".to_owned(),
                "Keyboard shortcuts".to_owned(),
                PaletteAction::OpenShortcuts,
            ),
            (
                "Reload Board".to_owned(),
                "Refresh home catalogs".to_owned(),
                PaletteAction::ReloadBoard,
            ),
            (
                "Reload Add-ons".to_owned(),
                "Refresh installed add-ons".to_owned(),
                PaletteAction::ReloadAddons,
            ),
            (
                "Reload Library".to_owned(),
                "Refresh library".to_owned(),
                PaletteAction::ReloadLibrary,
            ),
            (
                "Reload Calendar".to_owned(),
                "Refresh calendar".to_owned(),
                PaletteAction::ReloadCalendar,
            ),
        ];
        if matches!(self.route, Route::Player) {
            actions.push((
                "Toggle fullscreen".to_owned(),
                "Player fullscreen".to_owned(),
                PaletteAction::ToggleFullscreen,
            ));
            actions.push((
                "Close player".to_owned(),
                "Return to details".to_owned(),
                PaletteAction::ClosePlayer,
            ));
        }
        let query = self.palette_query.trim().to_lowercase();
        if query.is_empty() {
            return actions;
        }
        actions
            .into_iter()
            .filter(|(label, detail, _)| {
                label.to_lowercase().contains(&query) || detail.to_lowercase().contains(&query)
            })
            .collect()
    }

    fn run_palette_selection(&mut self, cx: &mut Context<Self>) {
        let actions = self.palette_actions();
        let Some((_, _, action)) = actions.into_iter().next() else {
            return;
        };
        self.close_modal(cx);
        match action {
            PaletteAction::GoTab(tab) => self.select_tab(tab, cx),
            PaletteAction::OpenProfiles => self.open_modal(Modal::Profiles, cx),
            PaletteAction::OpenShortcuts => {
                self.settings_section = SettingsSection::Shortcuts;
                self.select_tab(Tab::Settings, cx);
            }
            PaletteAction::ReloadBoard => self.send(ServiceCommand::ReloadBoard),
            PaletteAction::ReloadAddons => self.send(ServiceCommand::LoadRemoteAddons),
            PaletteAction::ReloadLibrary => {
                self.select_tab(Tab::Library, cx);
                return;
            }
            PaletteAction::ReloadCalendar => {
                self.select_tab(Tab::Calendar, cx);
                return;
            }
            PaletteAction::ToggleFullscreen => {
                // Window handle not available here; use key path.
                self.push_notice("Use F in the player to toggle fullscreen.".to_owned());
                cx.notify();
            }
            PaletteAction::ClosePlayer => {
                self.send(ServiceCommand::DetachPlayerSurface);
                self.back(cx);
            }
        }
    }

    pub(crate) fn begin_profile_pin_prompt(
        &mut self,
        profile_id: String,
        action: ProfilePinAction,
    ) {
        self.profile_pin_target = Some(profile_id);
        self.profile_pin_action = Some(action);
        self.profile_pin_input.clear();
        self.profile_pin_focused = true;
        self.modal = Some(Modal::ProfilePin);
    }

    pub(crate) fn submit_profile_pin_prompt(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.profile_pin_action else {
            return;
        };
        let pin = self.profile_pin_input.trim().to_owned();
        if pin.is_empty() {
            self.push_notice("Enter a profile PIN.".to_owned());
            cx.notify();
            return;
        }
        match action {
            ProfilePinAction::Switch => {
                let Some(profile_id) = self.profile_pin_target.clone() else {
                    return;
                };
                self.send(ServiceCommand::SwitchProfile {
                    profile_id,
                    pin: Some(pin),
                });
            }
            ProfilePinAction::Set => {
                let Some(profile_id) = self.profile_pin_target.clone() else {
                    return;
                };
                self.send(ServiceCommand::SetProfilePin { profile_id, pin });
            }
            ProfilePinAction::Clear => {
                let Some(profile_id) = self.profile_pin_target.clone() else {
                    return;
                };
                self.send(ServiceCommand::ClearProfilePin { profile_id, pin });
            }
            ProfilePinAction::UnlockAdultDirectory => {
                self.send(ServiceCommand::UnlockCommunityAdult { pin });
            }
        }
        self.profile_pin_input.clear();
        self.profile_pin_target = None;
        self.profile_pin_action = None;
        self.profile_pin_focused = false;
        self.close_modal(cx);
    }

    fn render_profile_pin_modal(&self, cx: &mut Context<Self>) -> Div {
        let action = self.profile_pin_action.unwrap_or(ProfilePinAction::Switch);
        let (title, description, submit_label) = match action {
            ProfilePinAction::Switch => (
                "Enter profile PIN",
                "This profile is protected. Enter its PIN to switch.",
                "Unlock and switch",
            ),
            ProfilePinAction::Set => (
                "Set profile PIN",
                "Choose a 4-12 digit PIN for this profile.",
                "Save PIN",
            ),
            ProfilePinAction::Clear => (
                "Remove profile PIN",
                "Enter the current PIN to remove protection from this profile.",
                "Remove PIN",
            ),
            ProfilePinAction::UnlockAdultDirectory => (
                "Owner PIN required",
                "Enter the owner PIN to show adult add-ons in the directory.",
                "Unlock adult add-ons",
            ),
        };
        let target_name = self
            .profile_pin_target
            .as_ref()
            .and_then(|id| {
                self.snapshot
                    .settings
                    .profiles
                    .iter()
                    .find(|profile| &profile.id == id)
                    .map(|profile| profile.name.clone())
            })
            .unwrap_or_else(|| "Profile".to_owned());

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::text_primary()))
                            .child(title),
                    )
                    .child(
                        components::ghost_button("profile-pin-close", "Close")
                            .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_secondary()))
                    .child(format!("{description} ({target_name})")),
            )
            .child(
                components::text_input_shell(
                    "profile-pin-input",
                    &self.profile_pin_input,
                    "PIN (4-12 digits)",
                    self.profile_pin_focused,
                    &self.profile_pin_focus,
                )
                .w_full()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.profile_pin_focused = true;
                    window.focus(&this.profile_pin_focus, cx);
                    cx.notify();
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    let key = event.keystroke.key.as_str();
                    match key {
                        "enter" => {
                            cx.stop_propagation();
                            this.submit_profile_pin_prompt(cx);
                        }
                        "backspace" => {
                            cx.stop_propagation();
                            this.profile_pin_input.pop();
                            cx.notify();
                        }
                        "escape" => {
                            cx.stop_propagation();
                            this.close_modal(cx);
                        }
                        _ => {
                            if let Some(ch) = event.keystroke.key_char.as_deref()
                                && ch.len() == 1
                                && ch.chars().all(|c| c.is_ascii_digit())
                                && !event.keystroke.modifiers.control
                                && !event.keystroke.modifiers.platform
                                && !event.keystroke.modifiers.alt
                                && this.profile_pin_input.chars().count() < 12
                            {
                                cx.stop_propagation();
                                this.profile_pin_input.push_str(ch);
                                cx.notify();
                            }
                        }
                    }
                })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        components::primary_button("profile-pin-submit", submit_label).on_click(
                            cx.listener(|this, _, _, cx| this.submit_profile_pin_prompt(cx)),
                        ),
                    )
                    .child(
                        components::ghost_button("profile-pin-cancel", "Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))),
                    ),
            )
    }

    fn render_command_palette_modal(&self, cx: &mut Context<Self>) -> Div {
        let actions = self.palette_actions();
        let mut list = div().flex().flex_col().gap(px(4.0));
        if actions.is_empty() {
            list = list.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_muted()))
                    .child("No matching command."),
            );
        } else {
            for (index, (label, detail, action)) in actions.into_iter().take(10).enumerate() {
                let action = action.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("palette-action-{index}")))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(12.0))
                        .py(px(10.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme::surface_raised())))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(theme::text_primary()))
                                .child(label),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(theme::text_muted()))
                                .child(detail),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_modal(cx);
                            match action.clone() {
                                PaletteAction::GoTab(tab) => this.select_tab(tab, cx),
                                PaletteAction::OpenProfiles => this.open_modal(Modal::Profiles, cx),
                                PaletteAction::OpenShortcuts => {
                                    this.settings_section = SettingsSection::Shortcuts;
                                    this.select_tab(Tab::Settings, cx);
                                }
                                PaletteAction::ReloadBoard => {
                                    this.send(ServiceCommand::ReloadBoard)
                                }
                                PaletteAction::ReloadAddons => {
                                    this.send(ServiceCommand::LoadRemoteAddons)
                                }
                                PaletteAction::ReloadLibrary => {
                                    this.select_tab(Tab::Library, cx);
                                }
                                PaletteAction::ReloadCalendar => {
                                    this.select_tab(Tab::Calendar, cx);
                                }
                                PaletteAction::ToggleFullscreen => {
                                    this.push_notice(
                                        "Use F in the player to toggle fullscreen.".to_owned(),
                                    );
                                    cx.notify();
                                }
                                PaletteAction::ClosePlayer => {
                                    this.send(ServiceCommand::DetachPlayerSurface);
                                    this.back(cx);
                                }
                            }
                        })),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::text_primary()))
                            .child("Command palette"),
                    )
                    .child(
                        components::ghost_button("palette-close", "Close")
                            .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))),
                    ),
            )
            .child(
                components::text_input_shell(
                    "palette-query",
                    &self.palette_query,
                    "Type a command...",
                    self.palette_focused,
                    &self.palette_focus,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.palette_focused = true;
                    window.focus(&this.palette_focus, cx);
                    cx.notify();
                }))
                .on_key_down(cx.listener(
                    |this, event: &KeyDownEvent, window, cx| {
                        this.handle_palette_key(event, window, cx);
                    },
                )),
            )
            .child(list)
    }

    fn render_onboarding_modal(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .text_size(px(24.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::text_primary()))
                    .child("Welcome to SENZO"),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(theme::text_secondary()))
                    .child("This is the Windows GPUI build. Your profiles, library, settings, and add-ons use the same SENZO data as the existing desktop app."),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(components::primary_button("onboarding-addons", "Open Add-ons").on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_onboarding(cx);
                        this.select_tab(Tab::Addons, cx);
                    })))
                    .child(components::secondary_button("onboarding-settings", "Open Settings").on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_onboarding(cx);
                        this.select_tab(Tab::Settings, cx);
                    })))
                    .child(components::ghost_button("onboarding-close", "Start exploring").on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_onboarding(cx);
                    }))),
            )
    }

    fn render_modal(
        &self,
        cx: &mut Context<Self>,
        metrics: ShellMetrics,
    ) -> Option<gpui::AnyElement> {
        let modal = self.modal?;
        let body = match modal {
            Modal::Profiles => self.render_profiles_modal(cx),
            Modal::AddonDetails => self.render_addon_details_modal(cx),
            Modal::CommandPalette => self.render_command_palette_modal(cx),
            Modal::Onboarding => self.render_onboarding_modal(cx),
            Modal::ProfilePin => self.render_profile_pin_modal(cx),
        };
        Some(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .bg(rgba(theme::scrim()))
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
                .with_animation(
                    "modal-backdrop-enter",
                    Animation::new(Duration::from_millis(160)).with_easing(|t| t),
                    |el, delta| el.opacity(delta),
                )
                .child(
                    div()
                        .id("modal-scroll")
                        .w(px(metrics.modal_width))
                        .max_h(px(metrics.modal_max_height))
                        .overflow_y_scroll()
                        .rounded(px(16.0))
                        .bg(rgb(theme::card_background()))
                        .border_1()
                        .border_color(rgb(theme::card_border()))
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
                        .child(body)
                        .with_animation(
                            "modal-card-enter",
                            Animation::new(Duration::from_millis(180))
                                .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                            |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 10.0)),
                        ),
                )
                .into_any_element(),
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
                .bg(rgb(theme::background()))
                .p(px(40.0))
                .child(components::state_panel(
                    "SENZO services could not start",
                    &format!(
                        "{error}. The existing SENZO database and core runtime are required to load real data. Fix the error above and relaunch the application."
                    ),
                    theme::danger(),
                ));
        }
        if self.route != Route::Player
            && (self.player_fullscreen || self.player_exit_fullscreen_requested)
        {
            let actual = window.is_fullscreen();
            if actual {
                window.toggle_fullscreen();
            }
            self.player_fullscreen = window.is_fullscreen();
            self.player_exit_fullscreen_requested = false;
        } else if self.player_exit_fullscreen_requested {
            let actual = window.is_fullscreen();
            if actual {
                window.toggle_fullscreen();
            }
            self.player_fullscreen = window.is_fullscreen();
            self.player_exit_fullscreen_requested = false;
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
        let page_anim_id = SharedString::from(format!("page-enter-{}", self.route.key()));
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::background()))
            .text_color(rgb(theme::text_primary()))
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
                    .child(
                        div()
                            .w_full()
                            .child(self.render_content(cx))
                            .with_animation(
                                page_anim_id,
                                Animation::new(Duration::from_millis(180))
                                    .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                                |el, delta| el.opacity(delta),
                            ),
                    ),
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
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
enum DeepLinkAction {
    Details {
        media_type: String,
        id: String,
        video_id: Option<String>,
    },
    Search(String),
}

fn senzo_brand_logo() -> gpui::Img {
    static LOGO: std::sync::OnceLock<std::sync::Arc<gpui::Image>> = std::sync::OnceLock::new();
    let image = LOGO.get_or_init(|| {
        std::sync::Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../assets/images/senzo-logo.png").to_vec(),
        ))
    });
    gpui::img(image.clone())
}

fn parse_stremio_deep_link(raw: &str) -> Option<DeepLinkAction> {
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "stremio" {
        return None;
    }
    // stremio URLs can be `stremio:///detail/...` or `stremio://detail/...`
    let mut segments: Vec<String> = Vec::new();
    if let Some(host) = url.host_str() {
        if !host.is_empty() {
            segments.push(host.to_string());
        }
    }
    for seg in url.path_segments().into_iter().flatten() {
        if !seg.is_empty() {
            segments.push(percent_decode(seg));
        }
    }
    if segments.is_empty() {
        return None;
    }
    match segments[0].as_str() {
        "detail" => {
            let media_type = segments.get(1)?.clone();
            let id = segments.get(2)?.clone();
            let video_id = segments.get(3).cloned();
            if media_type.is_empty() || id.is_empty() {
                return None;
            }
            Some(DeepLinkAction::Details {
                media_type,
                id,
                video_id,
            })
        }
        "search" => {
            let query = url
                .query_pairs()
                .find_map(|(k, v)| (k == "search" || k == "query").then(|| v.to_string()))
                .or_else(|| segments.get(1).cloned())
                .unwrap_or_default();
            if query.trim().is_empty() {
                None
            } else {
                Some(DeepLinkAction::Search(query))
            }
        }
        _ => None,
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
fn onboarding_marker_path() -> Result<std::path::PathBuf, String> {
    Ok(senzo_storage::paths::get()
        .root()
        .join("gpui-onboarding-seen"))
}
