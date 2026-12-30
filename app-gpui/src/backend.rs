//! GPUI-facing service host.
//!
//! Owns the Tokio runtime, opens SENZO's existing local database, hydrates the
//! real Stremio core buckets, constructs the same `AppModel` used by the Slint
//! frontend, and projects immutable snapshots to the GPUI entity.
//!
//! Views dispatch typed [`ServiceCommand`] values; the host executes them on
//! the Tokio runtime, publishes field-filtered snapshot/notice events through
//! the [`EventHub`], and updates a `watch` channel consumed by the GPUI app.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use crate::player_features;
use anyhow::Context as _;
use chrono::Datelike;
use core_env::DesktopEnv;
use futures::{FutureExt as _, StreamExt as _};
use playback_mpv::{
    EndReason, PlaybackCommand, PlaybackController, PlaybackEvent, PlaybackRuntime, PlaybackState,
    PlayerConfig,
};
use stremio_core::{
    constants::{
        DISMISSED_EVENTS_STORAGE_KEY, LIBRARY_RECENT_STORAGE_KEY, LIBRARY_STORAGE_KEY,
        NOTIFICATIONS_STORAGE_KEY, PROFILE_STORAGE_KEY, SEARCH_HISTORY_STORAGE_KEY,
        STREAMING_SERVER_URLS_STORAGE_KEY, STREAMS_STORAGE_KEY,
    },
    models::{
        addon_details::Selected as AddonDetailsSelected,
        calendar::Calendar,
        catalog_with_filters::{CatalogWithFilters, Selected as CatalogWithFiltersSelected},
        catalogs_with_extra::{CatalogsWithExtra, Selected as CatalogsWithExtraSelected},
        common::Loadable,
        continue_watching_preview::ContinueWatchingPreview,
        ctx::Ctx,
        installed_addons_with_filters::{
            InstalledAddonsRequest, InstalledAddonsWithFilters, Selected as InstalledSelected,
        },
        library_with_filters::{
            ContinueWatchingFilter, LibraryRequest, LibraryWithFilters, NotRemovedFilter,
            Selected as LibrarySelected, Sort,
        },
        local_search::LocalSearch,
        meta_details::Selected as MetaDetailsSelected,
        player::{Player, Selected as PlayerSelected},
        streaming_server::StreamingServer,
    },
    runtime::{
        Env as _, Runtime as CoreRuntime, RuntimeAction, RuntimeEvent,
        msg::{
            Action, ActionCatalogWithFilters, ActionCatalogsWithExtra, ActionCtx,
            ActionLibraryWithFilters, ActionLoad, ActionPlayer, ActionSearch,
            ActionStreamingServer,
        },
    },
    types::{
        addon::{Descriptor, ExtraValue, Manifest, ResourcePath, ResourceRequest},
        events::DismissedEventsBucket,
        library::LibraryBucket,
        notifications::NotificationsBucket,
        profile::{Profile, Settings as ProfileSettings},
        resource::{MetaItemPreview, StreamSource},
        search_history::SearchHistoryBucket,
        server_urls::ServerUrlsBucket,
        streams::StreamsBucket,
    },
};
use tokio::{
    runtime::{Builder, Runtime as TokioRuntime},
    sync::watch,
    task::JoinHandle,
};

use crate::{
    direct_sources::{
        DirectSourcesService,
        net::SafeHttp,
        types::{CustomSourceKind, DirectRequest, DirectStream},
    },
    downloads::{self, DownloadManager, DownloadSource, DownloadSourceKind, DownloadState},
    local_library::{self, LocalLibraryManager, LocalMediaType, ScanProgress},
    logging,
    plugin_runtime::{PluginStream, ProviderQuery},
    plugins::PluginsService,
    services::{
        debounce::DebouncedTask,
        events::{EventHub, SnapshotTopic, Subscription, TopicFilter, changed_topics},
        model::{AppModel, AppModelField},
        pagination::{PaginationIdentity, PaginationScope, gate},
        snapshot::{
            AppSettingsView, AppSnapshot, DownloadJobView, DownloadsSnapshot, LocalLibrarySnapshot,
            LocalMediaView, LocalRootView, LocalScanView, PlayerChapterView, PlayerSnapshot,
            PlayerTrackView, ProfileView, SnapshotExtras, SnapshotView, build_snapshot_full,
        },
    },
};

static SERVICE_RUNTIME: OnceLock<TokioRuntime> = OnceLock::new();

/// Number of Board shelves requested on the first page and per lazy preload
/// window. Core's `LoadRange` end is inclusive, so a window of four shelves
/// spans `start..=start + 3`.
const BOARD_PRELOAD_ROWS: usize = 4;
const LOCAL_SEARCH_DEBOUNCE: Duration = Duration::from_millis(250);

/// Page opened by the streaming-server warning's install action.
pub const STREAMING_SERVER_DOWNLOAD_URL: &str = "https://www.stremio.com/download-service";
/// Visible notice shown when a deep link cannot be resolved.
pub const DEEP_LINK_NOTICE: &str =
    "This link could not be opened. Use a direct HTTP(S) stream, magnet, or Stremio link.";

/// Typed user intents dispatched from GPUI views to the real core runtime.
#[derive(Clone, Debug)]
pub enum ServiceCommand {
    // Home / Board
    ReloadBoard,
    LoadBoardRange {
        start: usize,
        end: usize,
    },
    RemoveContinueWatching {
        id: String,
    },
    PostponeServerWarning,
    NeverShowServerWarning,
    ReloadStreamingServer,

    // Discover
    SelectDiscoverType(usize),
    SelectDiscoverTypeByValue(String),
    SelectDiscoverCatalog(usize),
    SelectDiscoverGenre(String),
    SelectDiscoverExtra {
        extra: String,
        value: String,
    },
    ResetDiscoverFilters,
    ReloadDiscover,
    DiscoverNextPage,
    SelectDiscoverPreview {
        id: String,
        media_type: String,
        video_id: Option<String>,
    },
    InstallSelectedDiscoverAddon,

    // Search
    LocalSearchChanged(String),
    SubmitSearch(String),
    SearchNextPage {
        index: usize,
    },
    ClearSearch,

    // Details
    OpenDetails {
        id: String,
        media_type: String,
        video_id: Option<String>,
    },

    // Library and shared media actions
    ToggleLibrary {
        id: String,
        media_type: String,
        name: String,
        poster: Option<String>,
    },
    ToggleWatched {
        id: String,
        watched: bool,
    },
    RemoveFromLibrary {
        id: String,
    },
    SelectLibraryType(usize),
    SelectLibrarySort(usize),
    LibraryNextPage,

    // Calendar
    CalendarOpen,
    CalendarPrev,
    CalendarNext,

    // Add-ons
    LoadRemoteAddons,
    RemoteAddonsNextPage,
    InstallAddonFromUrl(String),
    InstallRemoteAddon {
        transport_url: String,
    },
    InstallDirectoryAddon {
        manifest_url: String,
    },
    OpenAddonConfiguration {
        manifest_url: String,
        configuration_url: Option<String>,
    },
    LoadCommunityDirectory {
        sort: crate::community_addons::AddonSort,
        category: Option<String>,
        query: Option<String>,
        page: u32,
        append: bool,
    },
    UnlockCommunityAdult {
        pin: String,
    },
    UninstallAddon {
        transport_url: String,
    },
    OpenAddonDetails {
        transport_url: String,
    },
    CloseAddonDetails,
    UpgradeInstalledAddon {
        transport_url: String,
    },
    MoveAddon {
        transport_url: String,
        delta: i32,
    },

    // Nuvio-compatible plugins and independent Direct Sources
    PluginSetMaster(bool),
    PluginSetGrouped(bool),
    PluginAddRepository(String),
    PluginRefreshRepository(String),
    PluginRefreshAll,
    PluginRemoveRepository(String),
    PluginSetRepositoryEnabled {
        url: String,
        enabled: bool,
    },
    PluginSetRepositoryProvidersEnabled {
        url: String,
        enabled: bool,
    },
    PluginSetAllProvidersEnabled {
        enabled: bool,
    },
    PluginSetProviderEnabled {
        key: String,
        enabled: bool,
    },
    PluginSetProviderSettings {
        key: String,
        json: String,
    },
    PluginTestProvider(String),
    DirectSetMaster(bool),
    DirectToggleProvider {
        id: String,
        enabled: bool,
    },
    DirectSaveCustom {
        id: Option<String>,
        name: String,
        url: String,
        kind: CustomSourceKind,
        content_types: Vec<String>,
        formats: Vec<String>,
        enabled: bool,
    },
    DirectRemoveCustom(String),
    DirectValidate(String),
    DirectDiscover(String),
    DirectAddDiscovery(String),

    // Persistent downloads and local media
    DownloadsReload,
    DownloadPause(String),
    DownloadResume(String),
    DownloadCancel(String),
    DownloadDelete(String),
    DownloadEnqueue {
        url: String,
        title: String,
        headers: Vec<(String, String)>,
    },
    DownloadPlay(String),
    SetDownloadBandwidthLimit {
        bytes_per_second: u64,
    },
    LocalAddRoot(String),
    LocalScanRoot(String),
    LocalSetRootEnabled {
        id: String,
        enabled: bool,
    },
    LocalRemoveRoot(String),
    LocalPlay(String),

    // Settings, profiles and search history
    ApplyCoreSettings(ProfileSettings),
    ClearSearchHistory,
    SetLivingRoomMode(bool),
    SetDiscordRpcEnabled(bool),
    SetDiscordPage {
        label: String,
        detail: String,
    },
    SetShortcut {
        action: String,
        value: String,
    },
    SwitchProfile {
        profile_id: String,
        pin: Option<String>,
    },
    CreateProfile {
        name: String,
        role: String,
    },
    DeleteProfile {
        profile_id: String,
    },
    SetProfilePin {
        profile_id: String,
        pin: String,
    },
    ClearProfilePin {
        profile_id: String,
        pin: String,
    },
    LoadProfiles,
    ExportBackup {
        path: String,
        include_secrets: bool,
        passphrase: Option<String>,
    },
    RestoreBackup {
        path: String,
        passphrase: Option<String>,
    },

    // Playback
    PlayStream {
        stream_index: usize,
    },
    PlayExternalStream {
        url: String,
        headers: Vec<(String, String)>,
        title: String,
        subtitle: String,
    },
    PlayTorrentStream {
        info_hash: String,
        file_idx: Option<u16>,
        title: String,
        subtitle: String,
    },
    AttachPlayerSurface {
        hwnd: isize,
    },
    DetachPlayerSurface,
    TogglePause,
    SeekAbsolute {
        position_ms: u64,
    },
    SeekRelative {
        delta_ms: i64,
    },
    RequestPlayerThumbnail {
        seconds: f64,
    },
    ClearPlayerThumbnail,
    SetVolume {
        volume: f64,
    },
    ToggleMute,
    CycleSpeed,
    CycleAudioTrack,
    CycleSubtitleTrack,
    SetAudioTrack {
        track_id: Option<String>,
    },
    SetSubtitleTrack {
        track_id: Option<String>,
    },
    SetSecondarySubtitleTrack {
        track_id: Option<String>,
    },
    SetSubtitleDelay {
        delay_ms: i64,
    },
    SetAudioDelay {
        delay_ms: i64,
    },
    SetSubtitleScale {
        scale: f64,
    },
    SetSubtitleOffset {
        offset_percent: f32,
    },
    SetSubtitleBold {
        enabled: bool,
    },
    SetAudioPassthrough {
        enabled: bool,
    },
    SetHdrMode {
        mode: playback_mpv::HdrMode,
    },
    SetSpatialAudioMode {
        mode: playback_mpv::SpatialAudioMode,
    },
    SetShaderPreset {
        preset: i32,
    },
    SetAbLoopA,
    SetAbLoopB,
    ClearAbLoop,
    SeekChapter {
        index: usize,
    },
    PlayNextEpisode,
    StopPlayback,
}

/// GPUI-owned preference keys stored in the shared `settings` table.
pub const SETTING_LIVING_ROOM: &str = "gpui.living_room_mode";
pub const SETTING_DOWNLOAD_BANDWIDTH: &str = "gpui.download_bandwidth_limit_bps";
pub const SETTING_SHORTCUT_PALETTE: &str = "gpui.shortcut.palette";
pub const SETTING_SHORTCUT_FULLSCREEN: &str = "gpui.shortcut.fullscreen";
pub const SETTING_SHORTCUT_MUTE: &str = "gpui.shortcut.mute";
pub const SETTING_SHORTCUT_PLAY_PAUSE: &str = "gpui.shortcut.play_pause";
pub const SETTING_DISCORD_RPC: &str = "gpui.discord_rpc_enabled";

/// Parses a stored download bandwidth limit (`0` means unlimited).
pub fn parse_download_bandwidth_limit(raw: Option<&str>) -> u64 {
    raw.and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

/// How a submitted search field value should be handled.
#[derive(Debug, PartialEq, Eq)]
pub enum SearchInput {
    Empty,
    DeepLink(String),
    Query(String),
}

/// Trims raw input and keeps magnet/stremio deep links out of the catalog
/// search path. Stremio detail/search links are routed by the app layer; magnet
/// links have no bundled torrent engine in the GPUI build.
pub fn classify_search_input(raw: &str) -> SearchInput {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty() {
        SearchInput::Empty
    } else if lower.starts_with("magnet:")
        || lower.starts_with("stremio:")
        || lower.ends_with(".torrent")
    {
        SearchInput::DeepLink(trimmed.to_owned())
    } else {
        SearchInput::Query(trimmed.to_owned())
    }
}

/// Builds the core `MetaDetails` selection used by both the details route and
/// the Discover preview panel. An explicit video opens that video's streams;
/// metadata-only selection lets Core guess the default video.
pub fn details_selection(meta_path: ResourcePath, video_id: Option<String>) -> MetaDetailsSelected {
    let stream_path = video_id
        .filter(|value| !value.is_empty())
        .map(|id| ResourcePath {
            resource: "stream".to_owned(),
            r#type: meta_path.r#type.clone(),
            id,
            extra: vec![],
        });
    MetaDetailsSelected {
        meta_path,
        stream_path,
        guess_stream: true,
    }
}

/// Cancellation/shutdown state shared by the host and the snapshot task.
/// Kept separate so shutdown semantics can be unit tested without starting
/// the real database-backed runtime.
struct ShutdownGate {
    hub: Arc<EventHub>,
    debounce: Arc<DebouncedTask>,
    snapshot_task: Mutex<Option<JoinHandle<()>>>,
    closed: AtomicBool,
}

impl ShutdownGate {
    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Returns `true` for the first caller only.
    fn begin(&self) -> bool {
        !self.closed.swap(true, Ordering::AcqRel)
    }

    fn cancel_local(&self) {
        self.debounce.cancel();
        self.hub.close();
        let task = self
            .snapshot_task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(task) = task {
            task.abort();
        }
    }
}

struct ServiceHost {
    runtime: tokio::runtime::Handle,
    core: Mutex<Option<CoreRuntime<DesktopEnv, AppModel>>>,
    shutdown: ShutdownGate,
    view: Mutex<SnapshotView>,
    search_generation: AtomicU64,
    profile_name: Mutex<String>,
    profile_count: Mutex<usize>,
    extras: Mutex<SnapshotExtras>,
    plugins: Mutex<PluginsService>,
    direct_sources: Mutex<DirectSourcesService>,
    downloads: DownloadManager,
    credentials: Arc<dyn credential_store::CredentialStore>,
    local_library: LocalLibraryManager,
    download_snapshot: Mutex<DownloadsSnapshot>,
    local_library_snapshot: Mutex<LocalLibrarySnapshot>,
    external_sources: Mutex<ExternalSourceResults>,
    external_source_task: Mutex<Option<JoinHandle<()>>>,
    addon_order: Mutex<Vec<String>>,
    snapshot_tx: watch::Sender<AppSnapshot>,
    last_snapshot: Mutex<AppSnapshot>,
    playback: Mutex<Option<PlaybackSession>>,
    pending_playback: Mutex<Option<PendingPlayback>>,
    player_hwnd: Mutex<Option<isize>>,
    omniphony_unavailable: AtomicBool,
    discord: crate::discord::DiscordRpc,
    stream_server: Mutex<Option<stream_server::ServerHandle>>,
    addons_adult_unlocked: AtomicBool,
}

#[derive(Clone, Default)]
struct ExternalSourceResults {
    query_key: String,
    loading: bool,
    plugin_streams: Vec<PluginStream>,
    direct_streams: Vec<DirectStream>,
    error: Option<String>,
}

#[derive(Clone, Default)]
struct PendingPlayback {
    url: String,
    start_at: Option<f64>,
    title: String,
    subtitle: String,
    poster: Option<String>,
    headers: Vec<(String, String)>,
    core: CoreStreamContext,
    stream_source: String,
    stream_details: String,
    awaiting_streaming_server: bool,
}

#[derive(Clone, Default)]
struct CoreStreamContext {
    active: bool,
    stream: Option<stremio_core::types::resource::Stream>,
    stream_request: Option<ResourceRequest>,
    meta_request: Option<ResourceRequest>,
    subtitles_path: Option<ResourcePath>,
}

#[derive(Clone)]
struct PlayerMeta {
    title: String,
    subtitle: String,
    poster: Option<String>,
    core: CoreStreamContext,
    subtitle_delay_ms: i64,
    audio_delay_ms: i64,
    subtitle_scale_percent: u32,
    subtitle_offset_percent: f32,
    subtitle_bold: bool,
    audio_passthrough: bool,
    hdr_mode: playback_mpv::HdrMode,
    spatial_audio_requested: playback_mpv::SpatialAudioMode,
    spatial_audio_applied: playback_mpv::SpatialAudioMode,
    spatial_audio_status: String,
    shader_tracker: crate::player_features::ShaderTracker,
    status_message: String,
    next_episode_title: Option<String>,
    can_play_next: bool,
    stream_source: String,
    stream_details: String,
}

impl Default for PlayerMeta {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            poster: None,
            core: CoreStreamContext::default(),
            subtitle_delay_ms: 0,
            audio_delay_ms: 0,
            subtitle_scale_percent: 100,
            subtitle_offset_percent: 5.0,
            subtitle_bold: false,
            audio_passthrough: false,
            hdr_mode: playback_mpv::HdrMode::Auto,
            spatial_audio_requested: playback_mpv::SpatialAudioMode::Disabled,
            spatial_audio_applied: playback_mpv::SpatialAudioMode::Disabled,
            spatial_audio_status: String::new(),
            shader_tracker: crate::player_features::ShaderTracker::default(),
            status_message: String::new(),
            next_episode_title: None,
            can_play_next: false,
            stream_source: String::new(),
            stream_details: String::new(),
        }
    }
}

struct ThumbnailSession {
    controller: playback_mpv::ThumbnailController,
    _runtime: playback_mpv::ThumbnailRuntime,
    request_id: AtomicU64,
}

struct PlaybackSession {
    runtime: PlaybackRuntime,
    controller: PlaybackController,
    meta: Arc<Mutex<PlayerMeta>>,
    state: Arc<Mutex<PlaybackState>>,
    thumbnail: Option<ThumbnailSession>,
}

#[derive(Default)]
struct ProgressTracker {
    last_paused: Option<bool>,
    last_time: u64,
    last_time_dispatch: Option<Instant>,
}

impl ServiceHost {
    fn is_closed(&self) -> bool {
        self.shutdown.is_closed()
    }

    fn spatial_omniphony_unavailable(&self) -> bool {
        self.omniphony_unavailable.load(Ordering::Acquire)
    }

    fn set_omniphony_unavailable(&self, unavailable: bool) {
        self.omniphony_unavailable
            .store(unavailable, Ordering::Release);
    }

    fn addons_adult_unlocked(&self) -> bool {
        self.addons_adult_unlocked.load(Ordering::Acquire)
    }

    fn set_addons_adult_unlocked(&self, unlocked: bool) {
        self.addons_adult_unlocked
            .store(unlocked, Ordering::Release);
    }

    fn core(&self) -> Option<CoreRuntime<DesktopEnv, AppModel>> {
        self.core
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn view(&self) -> SnapshotView {
        self.view
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_view(&self, view: SnapshotView) {
        *self.view.lock().unwrap_or_else(PoisonError::into_inner) = view;
    }

    fn bump_search_generation(&self) -> u64 {
        self.search_generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn extras(&self) -> SnapshotExtras {
        self.extras
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn plugins(&self) -> PluginsService {
        self.plugins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn direct_sources(&self) -> DirectSourcesService {
        self.direct_sources
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn download_snapshot(&self) -> DownloadsSnapshot {
        self.download_snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn addon_order(&self) -> Vec<String> {
        self.addon_order
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_addon_order(&self, order: Vec<String>) {
        *self
            .addon_order
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = order;
    }

    fn external_sources(&self) -> ExternalSourceResults {
        self.external_sources
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_external_sources(&self, snapshot: ExternalSourceResults) {
        *self
            .external_sources
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = snapshot;
    }

    fn local_library_snapshot(&self) -> LocalLibrarySnapshot {
        self.local_library_snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_download_snapshot(&self, snapshot: DownloadsSnapshot) {
        *self
            .download_snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = snapshot;
    }

    fn set_local_library_snapshot(&self, snapshot: LocalLibrarySnapshot) {
        *self
            .local_library_snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = snapshot;
    }

    fn update_extras(&self, update: impl FnOnce(&mut SnapshotExtras)) {
        update(&mut self.extras.lock().unwrap_or_else(PoisonError::into_inner));
    }

    fn profile_name(&self) -> String {
        self.profile_name
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn profile_count(&self) -> usize {
        *self
            .profile_count
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends a fresh snapshot to the GPUI watch channel and publishes
    /// field-filtered events for every topic that changed since the last one.
    fn publish(&self, snapshot: AppSnapshot) {
        let mut last = self
            .last_snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if snapshot == *last {
            return;
        }
        let topics = changed_topics(&last, &snapshot);
        *last = snapshot.clone();
        drop(last);
        if !topics.is_empty() {
            self.shutdown
                .hub
                .publish_snapshot(Arc::new(snapshot.clone()), &topics);
        }
        let _ = self.snapshot_tx.send(snapshot);
    }

    /// Re-projects the live core model and publishes the result. Used for
    /// host-owned state (settings, profiles, player) that does not emit core
    /// events by itself.
    fn refresh(&self) {
        let Some(core) = self.core() else {
            return;
        };
        let snapshot = project_snapshot(&core, self);
        self.publish(snapshot);
    }

    fn notice(&self, topic: SnapshotTopic, message: impl Into<String>) {
        self.shutdown.hub.publish_notice(topic, message);
    }

    async fn shutdown(&self) {
        if !self.shutdown.begin() {
            return;
        }
        if let Some(task) = self
            .external_source_task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            task.abort();
        }
        logging::info("services: shutdown requested");
        let active_profile = self.extras().active_profile_id;
        if let Err(error) = self.downloads.pause_profile(&active_profile).await {
            logging::warn(&format!(
                "downloads: could not pause active profile during shutdown: {error}"
            ));
        }
        self.shutdown.cancel_local();
        // Drop the core runtime handle so no further effects are scheduled.
        drop(
            self.core
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );

        let stream_server = self
            .stream_server
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(server) = stream_server {
            if let Err(error) = server.shutdown() {
                logging::warn(&format!("stream-server was already stopped: {error}"));
            }
            match server.join() {
                Ok(Some(source)) => logging::info(&format!("stream-server stopped: {source:?}")),
                Ok(None) => logging::info("stream-server stopped"),
                Err(error) => logging::warn(&format!("stream-server join failed: {error}")),
            }
        }

        let runtime = self.runtime.clone();
        let join = runtime.spawn(async {
            senzo_storage::db::close_and_checkpoint_db().await;
        });
        let _ = join.await;
        logging::info("services: shutdown complete; database closed and checkpointed");
    }
}

#[derive(Clone)]
pub struct BackendHandle {
    host: Arc<ServiceHost>,
    pub snapshots: watch::Receiver<AppSnapshot>,
}

impl BackendHandle {
    /// Dispatches a typed UI intent on the service runtime so the GPUI render
    /// thread never performs model updates or core I/O.
    pub fn send(&self, command: ServiceCommand) {
        if self.host.is_closed() {
            logging::debug("services: command ignored after shutdown");
            return;
        }
        let host = Arc::clone(&self.host);
        self.host.runtime.spawn(async move {
            dispatch_command(&host, command).await;
        });
    }

    /// Subscribes to field-filtered snapshot and notice events.
    pub fn subscribe(&self, filter: TopicFilter) -> Subscription {
        self.host.shutdown.hub.subscribe(filter)
    }

    /// Aborts background work, closes event subscriptions, drops the core
    /// runtime handle and checkpoint-closes the shared SENZO database.
    /// Idempotent; safe to call from the GPUI quit hook.
    pub async fn shutdown(&self) {
        self.host.shutdown().await;
    }
}

fn dispatch(
    core: &CoreRuntime<DesktopEnv, AppModel>,
    field: Option<AppModelField>,
    action: Action,
) {
    core.dispatch(RuntimeAction { field, action });
}

fn dispatch_load_meta_details(
    core: &CoreRuntime<DesktopEnv, AppModel>,
    id: &str,
    media_type: &str,
    video_id: Option<String>,
) {
    let meta_path = ResourcePath {
        resource: "meta".to_owned(),
        r#type: media_type.to_owned(),
        id: id.to_owned(),
        extra: vec![],
    };
    dispatch(
        core,
        Some(AppModelField::MetaDetails),
        Action::Load(ActionLoad::MetaDetails(details_selection(
            meta_path, video_id,
        ))),
    );
}

fn select_discover_request(
    core: &CoreRuntime<DesktopEnv, AppModel>,
    request: stremio_core::types::addon::ResourceRequest,
    reason: &str,
) {
    gate().reset(PaginationScope::Discover);
    logging::debug(&format!("discover filter change ({reason})"));
    dispatch(
        core,
        Some(AppModelField::Discover),
        Action::Load(ActionLoad::CatalogWithFilters(Some(
            CatalogWithFiltersSelected { request },
        ))),
    );
}

fn select_discover_type(core: &CoreRuntime<DesktopEnv, AppModel>, index: usize) {
    let request = core.model().ok().and_then(|model| {
        model
            .discover
            .selectable
            .types
            .get(index)
            .map(|option| option.request.clone())
    });
    if let Some(request) = request {
        select_discover_request(core, request, "type");
    }
}

fn select_discover_extra(core: &CoreRuntime<DesktopEnv, AppModel>, extra_name: &str, value: &str) {
    let request = core.model().ok().and_then(|model| {
        model
            .discover
            .selectable
            .extra
            .iter()
            .find(|extra| extra.name == extra_name)
            .and_then(|extra| {
                extra
                    .options
                    .iter()
                    .find(|option| option.value.as_deref().unwrap_or_default() == value)
                    .map(|option| option.request.clone())
            })
    });
    if let Some(request) = request {
        select_discover_request(core, request, extra_name);
    } else {
        logging::warn(&format!(
            "discover extra '{extra_name}' has no option matching '{value}'"
        ));
    }
}

/// Resolves a full metadata preview for `id` from any model that already holds
/// it. Used by library/watched actions so Core receives real metadata rather
/// than UI-fabricated fields when a loaded preview exists.
fn find_preview(model: &AppModel, id: &str) -> Option<MetaItemPreview> {
    if let Some(preview) = model
        .meta_details
        .meta_items
        .iter()
        .find_map(|resource| resource.content.as_ref().and_then(Loadable::ready))
        .filter(|meta| meta.preview.id == id)
        .map(|meta| meta.preview.clone())
    {
        return Some(preview);
    }
    let from_pages =
        |pages: &[stremio_core::models::catalogs_with_extra::CatalogPage<MetaItemPreview>]| {
            pages.iter().find_map(|page| {
                page.content
                    .as_ref()
                    .and_then(Loadable::ready)
                    .and_then(|items| items.iter().find(|item| item.id == id))
                    .cloned()
            })
        };
    if let Some(preview) = from_pages(&model.discover.catalog) {
        return Some(preview);
    }
    for catalog in model
        .search
        .catalogs
        .iter()
        .chain(model.board.catalogs.iter())
    {
        if let Some(preview) = from_pages(catalog) {
            return Some(preview);
        }
    }
    None
}

fn update_profile_settings(
    core: &CoreRuntime<DesktopEnv, AppModel>,
    update: impl FnOnce(&mut stremio_core::types::profile::Settings),
) {
    let Ok(model) = core.model() else {
        return;
    };
    let mut settings = model.ctx.profile.settings.clone();
    drop(model);
    update(&mut settings);
    dispatch(
        core,
        Some(AppModelField::Ctx),
        Action::Ctx(ActionCtx::UpdateSettings(settings)),
    );
}

fn search_catalog_identity(model: &AppModel, index: usize) -> Option<PaginationIdentity> {
    let catalog = model.search.catalogs.get(index)?;
    let last = catalog.last()?;
    PaginationIdentity::new(
        PaginationScope::SearchCatalog(index),
        model.search.selected.as_ref(),
        &last.request,
    )
}

fn discover_next_page_identity(model: &AppModel) -> Option<PaginationIdentity> {
    model
        .discover
        .selectable
        .next_page
        .as_ref()
        .and_then(|next_page| {
            PaginationIdentity::new(
                PaginationScope::Discover,
                model
                    .discover
                    .selected
                    .as_ref()
                    .map(|selected| &selected.request),
                &next_page.request,
            )
        })
}

fn library_next_page_identity(model: &AppModel) -> Option<PaginationIdentity> {
    model
        .library
        .selectable
        .next_page
        .as_ref()
        .and_then(|next_page| {
            PaginationIdentity::new(
                PaginationScope::Library,
                model.library.selected.as_ref(),
                &next_page.request,
            )
        })
}

/// Mirrors the Slint sync loop: observe the current next-page identity for
/// every paginated model so the gate re-arms as soon as Core advances a page
/// or a filter changes.
fn observe_pagination(model: &AppModel) {
    gate().observe(
        PaginationScope::Discover,
        discover_next_page_identity(model),
    );
    gate().observe(PaginationScope::Library, library_next_page_identity(model));
    for index in 0..model.search.catalogs.len() {
        gate().observe(
            PaginationScope::SearchCatalog(index),
            search_catalog_identity(model, index),
        );
    }
}

fn reset_search_gates(core: &CoreRuntime<DesktopEnv, AppModel>) {
    if let Ok(model) = core.model() {
        for index in 0..model.search.catalogs.len() {
            gate().reset(PaginationScope::SearchCatalog(index));
        }
    }
    gate().reset(PaginationScope::Search);
}

fn discover_has_item(model: &AppModel, id: &str, media_type: &str) -> bool {
    model.discover.catalog.iter().any(|page| {
        page.content
            .as_ref()
            .and_then(Loadable::ready)
            .is_some_and(|items| {
                items
                    .iter()
                    .any(|item| item.id == id && item.r#type == media_type)
            })
    })
}

fn first_discover_item(core: &CoreRuntime<DesktopEnv, AppModel>) -> Option<(String, String)> {
    let model = core.model().ok()?;
    if model.meta_details.selected.is_some() {
        return None;
    }
    model.discover.catalog.iter().find_map(|page| {
        page.content
            .as_ref()
            .and_then(Loadable::ready)?
            .first()
            .map(|item| (item.id.clone(), item.r#type.clone()))
    })
}

async fn dispatch_command(host: &Arc<ServiceHost>, command: ServiceCommand) {
    if host.is_closed() {
        return;
    }
    let Some(core) = host.core() else {
        return;
    };
    match command {
        ServiceCommand::ReloadBoard => {
            dispatch(&core, Some(AppModelField::Board), Action::Unload);
            dispatch(
                &core,
                Some(AppModelField::Board),
                Action::Load(ActionLoad::CatalogsWithExtra(CatalogsWithExtraSelected {
                    r#type: None,
                    extra: vec![],
                })),
            );
            // Catalogs start as content: None and only fetch once a range is
            // requested. Load the first four shelves immediately; the rest are
            // requested lazily as the Home page scrolls.
            dispatch(
                &core,
                Some(AppModelField::Board),
                Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(
                    0..BOARD_PRELOAD_ROWS - 1,
                )),
            );
        }
        ServiceCommand::LoadBoardRange { start, end } => {
            let end = end.max(start);
            let in_range = core
                .model()
                .ok()
                .is_some_and(|model| start < model.board.catalogs.len());
            if in_range {
                logging::debug(&format!("board lazy range request {start}..={end}"));
                dispatch(
                    &core,
                    Some(AppModelField::Board),
                    Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(start..end)),
                );
            }
        }
        ServiceCommand::RemoveContinueWatching { id } => {
            dispatch(
                &core,
                None,
                Action::Ctx(ActionCtx::RewindLibraryItem(id.clone())),
            );
            dispatch(
                &core,
                None,
                Action::Ctx(ActionCtx::DismissNotificationItem(id)),
            );
        }
        ServiceCommand::PostponeServerWarning => {
            let dismissed_until = chrono::Utc::now()
                .checked_add_months(chrono::Months::new(1))
                .unwrap_or_else(chrono::Utc::now);
            update_profile_settings(&core, |settings| {
                settings.streaming_server_warning_dismissed = Some(dismissed_until);
            });
        }
        ServiceCommand::NeverShowServerWarning => {
            let dismissed_until = chrono::Utc::now()
                .checked_add_months(chrono::Months::new(600))
                .unwrap_or_else(chrono::Utc::now);
            update_profile_settings(&core, |settings| {
                settings.streaming_server_warning_dismissed = Some(dismissed_until);
            });
        }
        ServiceCommand::ReloadStreamingServer => {
            dispatch(
                &core,
                Some(AppModelField::StreamingServer),
                Action::StreamingServer(ActionStreamingServer::Reload),
            );
        }
        ServiceCommand::SelectDiscoverType(index) => select_discover_type(&core, index),
        ServiceCommand::SelectDiscoverTypeByValue(value) => {
            let matched = core.model().ok().and_then(|model| {
                model
                    .discover
                    .selectable
                    .types
                    .iter()
                    .find(|option| option.r#type.eq_ignore_ascii_case(&value))
                    .map(|option| option.request.clone())
            });
            if let Some(request) = matched {
                select_discover_request(&core, request, "type");
            }
        }
        ServiceCommand::SelectDiscoverCatalog(index) => {
            let request = core.model().ok().and_then(|model| {
                model
                    .discover
                    .selectable
                    .catalogs
                    .get(index)
                    .map(|option| option.request.clone())
            });
            if let Some(request) = request {
                select_discover_request(&core, request, "catalog");
            }
        }
        ServiceCommand::SelectDiscoverGenre(value) => {
            let normalized = if value.is_empty()
                || value.eq_ignore_ascii_case("genre")
                || value.eq_ignore_ascii_case("all genres")
            {
                ""
            } else {
                value.as_str()
            };
            select_discover_extra(&core, "genre", normalized);
        }
        ServiceCommand::SelectDiscoverExtra { extra, value } => {
            select_discover_extra(&core, &extra, &value);
        }
        ServiceCommand::ResetDiscoverFilters => {
            // Re-selecting the active type's default request clears genre and
            // all extra filters while staying on the same content type.
            let request = core.model().ok().and_then(|model| {
                model
                    .discover
                    .selectable
                    .types
                    .iter()
                    .find(|option| option.selected)
                    .or_else(|| model.discover.selectable.types.first())
                    .map(|option| option.request.clone())
            });
            if let Some(request) = request {
                select_discover_request(&core, request, "reset");
            } else {
                dispatch(
                    &core,
                    Some(AppModelField::Discover),
                    Action::Load(ActionLoad::CatalogWithFilters(None)),
                );
            }
        }
        ServiceCommand::ReloadDiscover => {
            gate().reset(PaginationScope::Discover);
            host.set_view(SnapshotView::default());
            dispatch(&core, Some(AppModelField::Discover), Action::Unload);
            dispatch(
                &core,
                Some(AppModelField::Discover),
                Action::Load(ActionLoad::CatalogWithFilters(None)),
            );
        }
        ServiceCommand::DiscoverNextPage => {
            let identity = core
                .model()
                .ok()
                .and_then(|model| discover_next_page_identity(&model));
            if gate().try_begin(identity) {
                dispatch(
                    &core,
                    Some(AppModelField::Discover),
                    Action::CatalogWithFilters(ActionCatalogWithFilters::LoadNextPage),
                );
            } else {
                logging::debug("discover next page skipped (no next page or already pending)");
            }
        }
        ServiceCommand::SelectDiscoverPreview {
            id,
            media_type,
            video_id,
        } => {
            let current = host.view();
            let already_selected = current.selected_discover_preview.as_ref().is_some_and(
                |(current_id, current_type)| current_id == &id && current_type == &media_type,
            );
            let meta_loaded = core.model().ok().is_some_and(|model| {
                model
                    .meta_details
                    .selected
                    .as_ref()
                    .is_some_and(|selected| {
                        selected.meta_path.id == id
                            && selected.meta_path.r#type == media_type
                            && selected.stream_path.as_ref().map(|path| path.id.as_str())
                                == video_id.as_deref()
                    })
                    && model
                        .meta_details
                        .meta_items
                        .iter()
                        .any(|item| item.content.is_some())
            });
            if already_selected && meta_loaded {
                let expected_key = details_source_key(&id, &media_type, video_id.as_deref());
                if host.external_sources().query_key != expected_key {
                    schedule_external_source_query(host, &core, &id, &media_type, video_id);
                }
                return;
            }
            host.set_view(SnapshotView {
                selected_discover_preview: Some((id.clone(), media_type.clone())),
            });
            dispatch_load_meta_details(&core, &id, &media_type, video_id.clone());
            schedule_external_source_query(host, &core, &id, &media_type, video_id);
        }
        ServiceCommand::InstallSelectedDiscoverAddon => {
            let result = core.model().ok().map(|model| {
                let base = model
                    .discover
                    .selected
                    .as_ref()
                    .map(|selected| selected.request.base.clone());
                let descriptor = base.and_then(|base| {
                    model
                        .remote_addons
                        .catalog
                        .iter()
                        .filter_map(|page| page.content.as_ref().and_then(Loadable::ready))
                        .flatten()
                        .find(|addon| addon.transport_url == base)
                        .cloned()
                });
                let installed = model.discover.selected.as_ref().is_some_and(|selected| {
                    model
                        .ctx
                        .profile
                        .addons
                        .iter()
                        .any(|addon| addon.transport_url == selected.request.base)
                });
                (installed, descriptor)
            });
            match result {
                Some((true, _)) => {
                    logging::info("discover: selected add-on is already installed");
                }
                Some((false, Some(descriptor))) => {
                    logging::info(&format!(
                        "discover: installing add-on {}",
                        descriptor.manifest.name
                    ));
                    host.shutdown.hub.publish_notice(
                        SnapshotTopic::Discover,
                        format!("Installing add-on: {}", descriptor.manifest.name),
                    );
                    dispatch(
                        &core,
                        None,
                        Action::Ctx(ActionCtx::InstallAddon(descriptor)),
                    );
                }
                Some((false, None)) => {
                    host.shutdown.hub.publish_notice(
                        SnapshotTopic::Discover,
                        "The add-on providing this catalog is not loaded in the add-on directory yet. Open Add-ons to install it.",
                    );
                }
                None => {}
            }
        }
        ServiceCommand::LocalSearchChanged(query) => {
            let generation = host.bump_search_generation();
            let query = query.trim().to_owned();
            let host = Arc::clone(host);
            let debounce = Arc::clone(&host.shutdown.debounce);
            debounce.schedule(LOCAL_SEARCH_DEBOUNCE, async move {
                if host.is_closed() || host.search_generation.load(Ordering::Acquire) != generation
                {
                    return;
                }
                let Some(core) = host.core() else {
                    return;
                };
                dispatch(
                    &core,
                    Some(AppModelField::LocalSearch),
                    Action::Search(ActionSearch::Search {
                        search_query: query,
                        max_results: 5,
                    }),
                );
            });
        }
        ServiceCommand::SubmitSearch(raw) => match classify_search_input(&raw) {
            SearchInput::Empty => {}
            SearchInput::DeepLink(link) => {
                let lower = link.to_ascii_lowercase();
                if lower.starts_with("stremio:") {
                    // Stremio detail/search deep links are routed by the app layer.
                    // If one reaches the backend search path, keep the message honest.
                    host.shutdown.hub.publish_notice(
                        SnapshotTopic::Search,
                        "Stremio deep links are handled from the app command path. Use the address bar or OS link handler.",
                    );
                } else {
                    // Magnet/torrent links are playable through the embedded streaming server.
                    play_external_stream(
                        host,
                        &core,
                        link.clone(),
                        Vec::new(),
                        "Torrent stream".to_owned(),
                        link,
                    )
                    .await;
                }
            }
            SearchInput::Query(query) => {
                host.bump_search_generation();
                host.shutdown.debounce.cancel();
                reset_search_gates(&core);
                dispatch(&core, Some(AppModelField::Search), Action::Unload);
                dispatch(
                    &core,
                    Some(AppModelField::Search),
                    Action::Load(ActionLoad::CatalogsWithExtra(CatalogsWithExtraSelected {
                        r#type: None,
                        extra: vec![ExtraValue {
                            name: "search".to_owned(),
                            value: query.clone(),
                        }],
                    })),
                );
                // Request every planned catalog; Core reuses loaded pages and
                // only schedules the ones still missing content.
                dispatch(
                    &core,
                    Some(AppModelField::Search),
                    Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(0..usize::MAX)),
                );
                logging::info(&format!("search submitted: {query:?}"));
            }
        },
        ServiceCommand::SearchNextPage { index } => {
            let identity = core
                .model()
                .ok()
                .and_then(|model| search_catalog_identity(&model, index));
            if gate().try_begin(identity) {
                dispatch(
                    &core,
                    Some(AppModelField::Search),
                    Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadNextPage(index)),
                );
            } else {
                logging::debug(&format!(
                    "search next page skipped for catalog {index} (no next page or already pending)"
                ));
            }
        }
        ServiceCommand::ClearSearch => {
            host.bump_search_generation();
            host.shutdown.debounce.cancel();
            reset_search_gates(&core);
            dispatch(&core, Some(AppModelField::Search), Action::Unload);
            dispatch(
                &core,
                Some(AppModelField::LocalSearch),
                Action::Search(ActionSearch::Search {
                    search_query: String::new(),
                    max_results: 5,
                }),
            );
        }
        ServiceCommand::OpenDetails {
            id,
            media_type,
            video_id,
        } => {
            let in_discover = core
                .model()
                .ok()
                .is_some_and(|model| discover_has_item(&model, &id, &media_type));
            if in_discover {
                host.set_view(SnapshotView {
                    selected_discover_preview: Some((id.clone(), media_type.clone())),
                });
            }
            dispatch_load_meta_details(&core, &id, &media_type, video_id.clone());
            schedule_external_source_query(host, &core, &id, &media_type, video_id);
        }
        ServiceCommand::ToggleLibrary {
            id,
            media_type,
            name,
            poster,
        } => {
            enum Decision {
                Remove(String),
                Add(MetaItemPreview),
            }
            let decision = {
                let Ok(model) = core.model() else {
                    return;
                };
                if model
                    .ctx
                    .library
                    .items
                    .get(&id)
                    .is_some_and(|item| !item.removed)
                {
                    Some(Decision::Remove(id.clone()))
                } else {
                    find_preview(&model, &id).map(Decision::Add).or_else(|| {
                        // Fall back to a preview built from the card the
                        // user clicked when no full metadata is loaded.
                        serde_json::from_value::<MetaItemPreview>(serde_json::json!({
                            "id": id,
                            "type": media_type,
                            "name": name,
                            "poster": poster,
                        }))
                        .ok()
                        .map(Decision::Add)
                    })
                }
            };
            match decision {
                Some(Decision::Remove(id)) => {
                    dispatch(&core, None, Action::Ctx(ActionCtx::RemoveFromLibrary(id)));
                }
                Some(Decision::Add(preview)) => {
                    dispatch(&core, None, Action::Ctx(ActionCtx::AddToLibrary(preview)));
                }
                None => {}
            }
        }
        ServiceCommand::ToggleWatched { id, watched } => {
            let (in_library, selected_details, preview) = {
                let Ok(model) = core.model() else {
                    return;
                };
                let in_library = model
                    .ctx
                    .library
                    .items
                    .get(&id)
                    .is_some_and(|item| !item.removed)
                    || model
                        .meta_details
                        .selected
                        .as_ref()
                        .is_some_and(|selected| selected.meta_path.id == id)
                        && model.meta_details.library_item.is_some();
                let selected_details = model
                    .meta_details
                    .selected
                    .as_ref()
                    .is_some_and(|selected| selected.meta_path.id == id);
                let preview = find_preview(&model, &id);
                (in_library, selected_details, preview)
            };
            if in_library && selected_details {
                dispatch(
                    &core,
                    Some(AppModelField::MetaDetails),
                    Action::MetaDetails(
                        stremio_core::runtime::msg::ActionMetaDetails::MarkAsWatched(watched),
                    ),
                );
            } else if in_library {
                dispatch(
                    &core,
                    None,
                    Action::Ctx(ActionCtx::LibraryItemMarkAsWatched {
                        id,
                        is_watched: watched,
                    }),
                );
            } else if let Some(meta_item) = preview {
                dispatch(
                    &core,
                    None,
                    Action::Ctx(ActionCtx::MetaItemMarkAsWatched {
                        meta_item,
                        is_watched: watched,
                    }),
                );
            } else {
                logging::warn(&format!(
                    "cannot toggle watched for {id}: no loaded metadata preview"
                ));
            }
        }
        ServiceCommand::RemoveFromLibrary { id } => {
            dispatch(&core, None, Action::Ctx(ActionCtx::RemoveFromLibrary(id)));
        }
        ServiceCommand::SelectLibraryType(index) => {
            let request = core.model().ok().and_then(|model| {
                model
                    .library
                    .selectable
                    .types
                    .get(index)
                    .map(|option| option.request.clone())
            });
            if let Some(request) = request {
                gate().reset(PaginationScope::Library);
                dispatch(
                    &core,
                    Some(AppModelField::Library),
                    Action::Load(ActionLoad::LibraryWithFilters(LibrarySelected { request })),
                );
            }
        }
        ServiceCommand::SelectLibrarySort(index) => {
            let request = core.model().ok().and_then(|model| {
                model
                    .library
                    .selectable
                    .sorts
                    .get(index)
                    .map(|option| option.request.clone())
            });
            if let Some(request) = request {
                gate().reset(PaginationScope::Library);
                dispatch(
                    &core,
                    Some(AppModelField::Library),
                    Action::Load(ActionLoad::LibraryWithFilters(LibrarySelected { request })),
                );
            }
        }
        ServiceCommand::LibraryNextPage => {
            let identity = core
                .model()
                .ok()
                .and_then(|model| library_next_page_identity(&model));
            if gate().try_begin(identity) {
                dispatch(
                    &core,
                    Some(AppModelField::Library),
                    Action::LibraryWithFilters(ActionLibraryWithFilters::LoadNextPage),
                );
            } else {
                logging::debug("library next page skipped (no next page or already pending)");
            }
        }
        ServiceCommand::CalendarOpen => {
            dispatch(
                &core,
                Some(AppModelField::Calendar),
                Action::Load(ActionLoad::Calendar(None)),
            );
        }
        ServiceCommand::CalendarPrev => {
            let selected = core
                .model()
                .ok()
                .map(|model| model.calendar.selectable.prev.clone());
            dispatch(
                &core,
                Some(AppModelField::Calendar),
                Action::Load(ActionLoad::Calendar(selected)),
            );
        }
        ServiceCommand::CalendarNext => {
            let selected = core
                .model()
                .ok()
                .map(|model| model.calendar.selectable.next.clone());
            dispatch(
                &core,
                Some(AppModelField::Calendar),
                Action::Load(ActionLoad::Calendar(selected)),
            );
        }
        ServiceCommand::LoadRemoteAddons => {
            gate().reset(PaginationScope::Addons);
            dispatch(
                &core,
                Some(AppModelField::RemoteAddons),
                Action::Load(ActionLoad::CatalogWithFilters(None)),
            );
        }
        ServiceCommand::RemoteAddonsNextPage => {
            let identity = core
                .model()
                .ok()
                .and_then(|model| remote_addons_next_page_identity(&model));
            if gate().try_begin(identity) {
                dispatch(
                    &core,
                    Some(AppModelField::RemoteAddons),
                    Action::CatalogWithFilters(ActionCatalogWithFilters::LoadNextPage),
                );
            }
        }
        ServiceCommand::InstallAddonFromUrl(raw) => {
            install_addon_from_url(host, &core, raw).await;
        }
        ServiceCommand::InstallDirectoryAddon { manifest_url } => {
            install_addon_from_url(host, &core, manifest_url).await;
        }
        ServiceCommand::OpenAddonConfiguration {
            manifest_url,
            configuration_url,
        } => {
            let candidate = configuration_url
                .clone()
                .unwrap_or_else(|| manifest_url.replace("manifest.json", "configure"));
            match crate::community_addons::validate_configuration_url(&manifest_url, &candidate) {
                Ok(url) => {
                    if let Err(error) = open::that(url.as_str()) {
                        host.notice(
                            SnapshotTopic::Addons,
                            format!("Could not open configuration page: {error}"),
                        );
                    }
                }
                Err(error) => {
                    host.notice(
                        SnapshotTopic::Addons,
                        format!("Configuration URL was blocked: {error}"),
                    );
                }
            }
        }
        ServiceCommand::UnlockCommunityAdult { pin } => match authorize_owner_pin(&pin).await {
            Ok(()) => {
                host.set_addons_adult_unlocked(true);
                host.update_extras(|extras| {
                    extras.addon_directory_adult_unlocked = true;
                });
                host.notice(
                    SnapshotTopic::Addons,
                    "Adult add-ons unlocked for this session.".to_owned(),
                );
                host.refresh();
            }
            Err(error) => {
                host.notice(
                    SnapshotTopic::Addons,
                    format!("Could not unlock adult add-ons: {error:#}"),
                );
            }
        },
        ServiceCommand::LoadCommunityDirectory {
            sort,
            category,
            query,
            page,
            append,
        } => {
            let include_nsfw = host.addons_adult_unlocked();
            host.update_extras(|extras| {
                extras.addon_directory_loading = true;
                extras.addon_directory_error = None;
                if !append {
                    extras.addon_directory.clear();
                    extras.addon_directory_has_next = false;
                    extras.addon_directory_page = page;
                }
            });
            let filters = crate::community_addons::CommunityAddonFilters {
                sort,
                category,
                query,
                include_nsfw,
                page,
            };
            let result = crate::community_addons::default_client()
                .fetch(&filters)
                .await;
            match result {
                Ok(page_data) => {
                    let installed_urls: Vec<String> = core
                        .model()
                        .ok()
                        .map(|model| {
                            model
                                .ctx
                                .profile
                                .addons
                                .iter()
                                .map(|addon| addon.transport_url.to_string())
                                .collect()
                        })
                        .unwrap_or_default();
                    let mapped = page_data.addons.iter().map(|addon| {
                        let installed = installed_urls.iter().any(|url| {
                            crate::community_addons::addon_matches(url, &addon.manifest_url)
                        });
                        crate::services::snapshot::CommunityAddonView {
                            name: addon.name.clone(),
                            description: addon.description.clone(),
                            manifest_url: addon.manifest_url.clone(),
                            logo: addon.logo.clone(),
                            version: addon.version.clone(),
                            resource_types: addon.resource_types.clone(),
                            categories: addon.categories.clone(),
                            stars: addon.stars,
                            recent_stars: addon.recent_stars,
                            adult: addon.adult,
                            configurable: addon.configurable,
                            configuration_required: addon.configuration_required,
                            configuration_url: addon.configuration_url.clone(),
                            installed,
                        }
                    });
                    host.update_extras(|extras| {
                        if append {
                            extras.addon_directory.extend(mapped);
                        } else {
                            extras.addon_directory = mapped.collect();
                        }
                        extras.addon_directory_loading = false;
                        extras.addon_directory_has_next = page_data.has_next_page;
                        extras.addon_directory_error = None;
                        extras.addon_directory_page = filters.page;
                    });
                }
                Err(error) => {
                    host.update_extras(|extras| {
                        extras.addon_directory_loading = false;
                        extras.addon_directory_error =
                            Some(format!("The add-on directory is unavailable: {error}"));
                        if !append {
                            extras.addon_directory.clear();
                            extras.addon_directory_has_next = false;
                        }
                    });
                }
            }
        }
        ServiceCommand::InstallRemoteAddon { transport_url } => {
            let descriptor = core.model().ok().and_then(|model| {
                model
                    .remote_addons
                    .catalog
                    .iter()
                    .filter_map(|page| page.content.as_ref().and_then(Loadable::ready))
                    .flatten()
                    .find(|descriptor| descriptor.transport_url.as_str() == transport_url)
                    .cloned()
                    .or_else(|| {
                        let loadable = model.addon_details.remote_addon.as_ref()?;
                        let descriptor: &Descriptor = loadable.content.ready()?;
                        (descriptor.transport_url.as_str() == transport_url)
                            .then(|| descriptor.clone())
                    })
            });
            match descriptor {
                Some(descriptor) => {
                    let already = core.model().ok().is_some_and(|model| {
                        model.ctx.profile.addons.iter().any(|addon| {
                            crate::community_addons::addon_matches(
                                addon.transport_url.as_str(),
                                descriptor.transport_url.as_str(),
                            )
                        })
                    });
                    if already {
                        host.notice(
                            SnapshotTopic::Addons,
                            format!("{} is already installed.", descriptor.manifest.name),
                        );
                    } else if descriptor.manifest.behavior_hints.configuration_required {
                        let manifest_url = descriptor.transport_url.to_string();
                        let configuration_url = manifest_url.replace("manifest.json", "configure");
                        host.notice(
                            SnapshotTopic::Addons,
                            format!(
                                "{} requires configuration. Open Configure, finish setup, then install the configured manifest URL.",
                                descriptor.manifest.name
                            ),
                        );
                        // Best-effort: open config page directly when safe.
                        if let Ok(url) = crate::community_addons::validate_configuration_url(
                            &manifest_url,
                            &configuration_url,
                        ) {
                            let _ = open::that(url.as_str());
                        }
                    } else {
                        let name = descriptor.manifest.name.clone();
                        dispatch(
                            &core,
                            None,
                            Action::Ctx(ActionCtx::InstallAddon(descriptor)),
                        );
                        host.notice(SnapshotTopic::Addons, format!("Installed {name}."));
                    }
                }
                None => host.notice(
                    SnapshotTopic::Addons,
                    "This add-on is not in the loaded catalog. Refresh the catalog and try again.",
                ),
            }
        }
        ServiceCommand::UninstallAddon { transport_url } => {
            let descriptor = core.model().ok().and_then(|model| {
                model
                    .ctx
                    .profile
                    .addons
                    .iter()
                    .find(|addon| addon.transport_url.as_str() == transport_url)
                    .cloned()
            });
            match descriptor {
                Some(descriptor) if descriptor.flags.protected => host.notice(
                    SnapshotTopic::Addons,
                    format!(
                        "{} is a protected add-on and cannot be removed.",
                        descriptor.manifest.name
                    ),
                ),
                Some(descriptor) => {
                    let name = descriptor.manifest.name.clone();
                    dispatch(
                        &core,
                        None,
                        Action::Ctx(ActionCtx::UninstallAddon(descriptor)),
                    );
                    host.notice(SnapshotTopic::Addons, format!("Uninstalled {name}."));
                }
                None => host.notice(SnapshotTopic::Addons, "Add-on is not installed."),
            }
        }
        ServiceCommand::OpenAddonDetails { transport_url } => {
            match url::Url::parse(&transport_url) {
                Ok(transport_url) => dispatch(
                    &core,
                    Some(AppModelField::AddonDetails),
                    Action::Load(ActionLoad::AddonDetails(AddonDetailsSelected {
                        transport_url,
                    })),
                ),
                Err(error) => host.notice(
                    SnapshotTopic::Addons,
                    format!("Invalid add-on URL: {error}"),
                ),
            }
        }
        ServiceCommand::CloseAddonDetails => {
            dispatch(&core, Some(AppModelField::AddonDetails), Action::Unload);
        }
        ServiceCommand::UpgradeInstalledAddon { transport_url } => {
            let candidate = core.model().ok().and_then(|model| {
                let installed = model
                    .ctx
                    .profile
                    .addons
                    .iter()
                    .find(|addon| addon.transport_url.as_str() == transport_url)?;
                let selected = model.addon_details.selected.as_ref()?;
                if selected.transport_url.as_str() != transport_url {
                    return None;
                }
                let latest = model.addon_details.remote_addon.as_ref()?.content.ready()?;
                (latest.transport_url == installed.transport_url
                    && latest.manifest.id == installed.manifest.id
                    && latest.manifest.version > installed.manifest.version
                    && !latest.manifest.behavior_hints.configuration_required)
                    .then(|| latest.clone())
            });
            match candidate {
                Some(descriptor) => {
                    let name = descriptor.manifest.name.clone();
                    let version = descriptor.manifest.version.to_string();
                    dispatch(&core, None, Action::Ctx(ActionCtx::UpgradeAddon(descriptor)));
                    host.notice(SnapshotTopic::Addons, format!("Updated {name} to v{version}."));
                    host.refresh();
                }
                None => host.notice(
                    SnapshotTopic::Addons,
                    "No compatible newer manifest is loaded. Refresh the add-on details and try again.",
                ),
            }
        }
        ServiceCommand::MoveAddon {
            transport_url,
            delta,
        } => {
            let mut order = host.addon_order();
            let current_urls = core
                .model()
                .ok()
                .map(|model| {
                    model
                        .ctx
                        .profile
                        .addons
                        .iter()
                        .map(|addon| addon.transport_url.to_string())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            order.retain(|url| current_urls.contains(url));
            for url in &current_urls {
                if !order.contains(url) {
                    order.push(url.clone());
                }
            }
            let Some(from) = order.iter().position(|url| url == &transport_url) else {
                return;
            };
            let to = (from as i64 + i64::from(delta)).clamp(0, order.len().saturating_sub(1) as i64)
                as usize;
            if from == to {
                return;
            }
            order.swap(from, to);
            host.set_addon_order(order.clone());
            let key = format!("gpui.addon-order.{}", host.extras().active_profile_id);
            match serde_json::to_string(&order) {
                Ok(value) => {
                    if let Err(error) = senzo_storage::db::set_setting(&key, &value).await {
                        host.notice(
                            SnapshotTopic::Addons,
                            format!("Could not save add-on order: {error}"),
                        );
                    }
                }
                Err(error) => host.notice(
                    SnapshotTopic::Addons,
                    format!("Could not encode add-on order: {error}"),
                ),
            }
            host.refresh();
        }
        ServiceCommand::PluginSetMaster(enabled) => {
            let service = host.plugins();
            if let Err(error) = service.set_master(enabled).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not update plugins: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginSetGrouped(grouped) => {
            let service = host.plugins();
            if let Err(error) = service.set_grouped(grouped).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not update plugin grouping: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginAddRepository(url) => {
            let service = host.plugins();
            if let Err(error) = service.add_repository(&url).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not add repository: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginRefreshRepository(url) => {
            let service = host.plugins();
            if let Err(error) = service.refresh_repository(&url).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not refresh repository: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginRefreshAll => {
            let service = host.plugins();
            if let Err(error) = service.refresh_all().await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Some plugin repositories failed: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginRemoveRepository(url) => {
            let service = host.plugins();
            if let Err(error) = service.remove_repository(&url).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not remove repository: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginSetRepositoryEnabled { url, enabled } => {
            let service = host.plugins();
            if let Err(error) = service.set_repository_enabled(&url, enabled).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not update repository: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginSetRepositoryProvidersEnabled { url, enabled } => {
            let service = host.plugins();
            if let Err(error) = service
                .set_repository_providers_enabled(&url, enabled)
                .await
            {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not update repository providers: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginSetAllProvidersEnabled { enabled } => {
            let service = host.plugins();
            if let Err(error) = service.set_all_providers_enabled(enabled).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not update providers: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginSetProviderEnabled { key, enabled } => {
            let service = host.plugins();
            if let Err(error) = service.set_provider_enabled(&key, enabled).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not update provider: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginSetProviderSettings { key, json } => {
            let service = host.plugins();
            if let Err(error) = service.update_provider_settings(&key, &json).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Could not save provider settings: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::PluginTestProvider(key) => {
            let service = host.plugins();
            if let Err(error) = service.test_provider(&key).await {
                host.notice(
                    SnapshotTopic::Plugins,
                    format!("Plugin test failed: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::DirectSetMaster(enabled) => {
            let service = host.direct_sources();
            if let Err(error) = service.set_master(enabled).await {
                host.notice(
                    SnapshotTopic::DirectSources,
                    format!("Could not update Direct Sources: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::DirectToggleProvider { id, enabled } => {
            let service = host.direct_sources();
            if let Err(error) = service.toggle_provider(&id, enabled).await {
                host.notice(
                    SnapshotTopic::DirectSources,
                    format!("Could not update provider: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::DirectSaveCustom {
            id,
            name,
            url,
            kind,
            content_types,
            formats,
            enabled,
        } => {
            let service = host.direct_sources();
            if let Err(error) = service
                .save_custom(
                    id.as_deref(),
                    &name,
                    &url,
                    kind,
                    content_types,
                    formats,
                    enabled,
                )
                .await
            {
                host.notice(
                    SnapshotTopic::DirectSources,
                    format!("Could not save custom source: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::DirectRemoveCustom(id) => {
            let service = host.direct_sources();
            if let Err(error) = service.remove_custom(&id).await {
                host.notice(
                    SnapshotTopic::DirectSources,
                    format!("Could not remove custom source: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::DirectValidate(id) => {
            let service = host.direct_sources();
            if let Err(error) = service.validate_provider(&id).await {
                host.notice(
                    SnapshotTopic::DirectSources,
                    format!("Source validation failed: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::DirectDiscover(domain) => {
            let service = host.direct_sources();
            if let Err(error) = service.discover_domain(&domain).await {
                host.notice(
                    SnapshotTopic::DirectSources,
                    format!("Provider discovery failed: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::DirectAddDiscovery(id) => {
            let service = host.direct_sources();
            if let Err(error) = service.add_discovery(&id).await {
                host.notice(
                    SnapshotTopic::DirectSources,
                    format!("Could not add discovery: {error:#}"),
                );
            }
            host.refresh();
        }
        ServiceCommand::DownloadsReload => {
            refresh_download_snapshot(host).await;
        }
        ServiceCommand::DownloadPause(id) => {
            if let Err(error) = host.downloads.pause(&id).await {
                host.notice(
                    SnapshotTopic::Downloads,
                    format!("Could not pause download: {error}"),
                );
            }
            refresh_download_snapshot(host).await;
        }
        ServiceCommand::DownloadResume(id) => {
            if let Err(error) = host.downloads.resume(&id).await {
                host.notice(
                    SnapshotTopic::Downloads,
                    format!("Could not resume download: {error}"),
                );
            }
            refresh_download_snapshot(host).await;
        }
        ServiceCommand::DownloadCancel(id) => {
            if let Err(error) = host.downloads.cancel(&id).await {
                host.notice(
                    SnapshotTopic::Downloads,
                    format!("Could not cancel download: {error}"),
                );
            }
            refresh_download_snapshot(host).await;
        }
        ServiceCommand::DownloadDelete(id) => {
            if let Err(error) = host.downloads.delete(&id).await {
                host.notice(
                    SnapshotTopic::Downloads,
                    format!("Could not delete download: {error}"),
                );
            }
            refresh_download_snapshot(host).await;
        }
        ServiceCommand::DownloadEnqueue {
            url,
            title,
            headers,
        } => {
            let filename = url::Url::parse(&url)
                .ok()
                .and_then(|parsed| {
                    parsed.path_segments().and_then(|mut segments| {
                        segments
                            .rfind(|segment| !segment.is_empty())
                            .map(str::to_owned)
                    })
                })
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| format!("{}.mp4", title.chars().take(80).collect::<String>()));
            let profile_id = host.extras().active_profile_id;
            let source = DownloadSource {
                url,
                headers,
                kind: DownloadSourceKind::DirectHttp,
            };
            match host
                .downloads
                .enqueue(
                    &profile_id,
                    &title,
                    &filename,
                    senzo_storage::paths::get().downloads(),
                    source,
                )
                .await
            {
                Ok(job) => host.notice(
                    SnapshotTopic::Downloads,
                    format!("Queued {} for download.", job.title),
                ),
                Err(error) => host.notice(
                    SnapshotTopic::Downloads,
                    format!("Could not queue download: {error}"),
                ),
            }
            refresh_download_snapshot(host).await;
        }
        ServiceCommand::DownloadPlay(id) => match downloads::job(&id).await {
            Ok(job) if job.state == DownloadState::Completed && job.destination.is_file() => {
                play_local_path(host, &core, job.destination, job.title).await;
            }
            Ok(_) => host.notice(
                SnapshotTopic::Downloads,
                "This download is not complete yet.",
            ),
            Err(error) => host.notice(
                SnapshotTopic::Downloads,
                format!("Could not open downloaded file: {error}"),
            ),
        },
        ServiceCommand::SetDownloadBandwidthLimit { bytes_per_second } => {
            let bytes_per_second = bytes_per_second.min(10 * 1024 * 1024 * 1024);
            host.downloads
                .set_bandwidth_limit((bytes_per_second > 0).then_some(bytes_per_second));
            let stored_value = bytes_per_second.to_string();
            if let Err(error) =
                senzo_storage::db::set_setting(SETTING_DOWNLOAD_BANDWIDTH, &stored_value).await
            {
                logging::warn(&format!(
                    "could not persist download bandwidth limit: {error}"
                ));
            }
            host.update_extras(|extras| {
                extras.app_settings.download_bandwidth_limit_bps = bytes_per_second;
            });
            host.refresh();
        }
        ServiceCommand::LocalAddRoot(path) => {
            let manager = host.local_library.clone();
            let path = PathBuf::from(path);
            match manager.add_root(&path).await {
                Ok(root) => {
                    host.notice(
                        SnapshotTopic::LocalLibrary,
                        format!("Added media folder {}. Scanning...", root.path.display()),
                    );
                    if let Err(error) = manager.scan(root).await {
                        host.notice(
                            SnapshotTopic::LocalLibrary,
                            format!("Folder scan failed: {error}"),
                        );
                    } else {
                        host.notice(SnapshotTopic::LocalLibrary, "Local media scan completed.");
                    }
                    let progress = manager.subscribe().borrow().clone();
                    refresh_local_library_snapshot(host, progress).await;
                }
                Err(error) => host.notice(
                    SnapshotTopic::LocalLibrary,
                    format!("Could not add media folder: {error}"),
                ),
            }
        }
        ServiceCommand::LocalScanRoot(id) => {
            let manager = host.local_library.clone();
            if let Err(error) = manager.scan_by_id(&id).await {
                host.notice(
                    SnapshotTopic::LocalLibrary,
                    format!("Folder scan failed: {error}"),
                );
            } else {
                host.notice(SnapshotTopic::LocalLibrary, "Folder scan completed.");
            }
            let progress = manager.subscribe().borrow().clone();
            refresh_local_library_snapshot(host, progress).await;
        }
        ServiceCommand::LocalSetRootEnabled { id, enabled } => {
            let manager = host.local_library.clone();
            if let Err(error) = manager.set_root_enabled(&id, enabled).await {
                host.notice(
                    SnapshotTopic::LocalLibrary,
                    format!("Could not update folder: {error}"),
                );
            } else if enabled {
                if let Err(error) = manager.scan_by_id(&id).await {
                    host.notice(
                        SnapshotTopic::LocalLibrary,
                        format!("Folder re-scan failed: {error}"),
                    );
                }
            }
            let progress = manager.subscribe().borrow().clone();
            refresh_local_library_snapshot(host, progress).await;
        }
        ServiceCommand::LocalRemoveRoot(id) => {
            let manager = host.local_library.clone();
            if let Err(error) = manager.remove_root(&id).await {
                host.notice(
                    SnapshotTopic::LocalLibrary,
                    format!("Could not remove folder: {error}"),
                );
            } else {
                host.notice(SnapshotTopic::LocalLibrary, "Media folder removed.");
            }
            let progress = manager.subscribe().borrow().clone();
            refresh_local_library_snapshot(host, progress).await;
        }
        ServiceCommand::LocalPlay(id) => match local_library::item_by_id(&id).await {
            Ok(Some(item)) => play_local_path(host, &core, item.path, item.title).await,
            Ok(None) => host.notice(
                SnapshotTopic::LocalLibrary,
                "This local media item is no longer indexed.",
            ),
            Err(error) => host.notice(
                SnapshotTopic::LocalLibrary,
                format!("Could not open local media: {error}"),
            ),
        },
        ServiceCommand::ApplyCoreSettings(settings) => {
            let subtitles_size = settings.subtitles_size;
            let subtitles_bold = settings.subtitles_bold;
            let audio_passthrough = settings.audio_passthrough;
            let audio_language = settings.audio_language.clone();
            let subtitles_language = settings.subtitles_language.clone();
            let subtitles_auto_select = settings.subtitles_auto_select;
            dispatch(
                &core,
                None,
                Action::Ctx(ActionCtx::UpdateSettings(settings)),
            );
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session.controller.send(PlaybackCommand::SetSubtitleScale(
                    f64::from(subtitles_size) / 100.0,
                ));
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetSubtitleBold(subtitles_bold));
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetAudioPassthrough(audio_passthrough));
                if let Some(audio_lang) = audio_language {
                    let _ = session.controller.send(PlaybackCommand::SetAudioLanguage(
                        crate::player_features::expand_language_code(&audio_lang),
                    ));
                }
                if let Some(sub_lang) = subtitles_language {
                    if sub_lang != "none" && !sub_lang.is_empty() {
                        let _ = session
                            .controller
                            .send(PlaybackCommand::SetSubtitleLanguage(
                                crate::player_features::expand_language_code(&sub_lang),
                            ));
                    } else {
                        let _ = session
                            .controller
                            .send(PlaybackCommand::SetSubtitleTrack(None));
                    }
                } else if !subtitles_auto_select {
                    let _ = session
                        .controller
                        .send(PlaybackCommand::SetSubtitleTrack(None));
                }
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.subtitle_scale_percent = u32::from(subtitles_size);
                meta.subtitle_bold = subtitles_bold;
                meta.audio_passthrough = audio_passthrough;
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
            }
        }
        ServiceCommand::ClearSearchHistory => {
            dispatch(&core, None, Action::Ctx(ActionCtx::ClearSearchHistory));
            host.notice(SnapshotTopic::Settings, "Search history cleared.");
        }
        ServiceCommand::SetLivingRoomMode(enabled) => {
            let value = if enabled { "1" } else { "0" };
            if let Err(error) = senzo_storage::db::set_setting(SETTING_LIVING_ROOM, value).await {
                logging::warn(&format!("could not persist living-room mode: {error}"));
            }
            host.update_extras(|extras| extras.app_settings.living_room_mode = enabled);
            host.refresh();
        }
        ServiceCommand::SetDiscordRpcEnabled(enabled) => {
            let value = if enabled { "1" } else { "0" };
            if let Err(error) = senzo_storage::db::set_setting(SETTING_DISCORD_RPC, value).await {
                logging::warn(&format!("could not persist Discord RPC setting: {error}"));
            }
            host.update_extras(|extras| extras.app_settings.discord_rpc_enabled = enabled);
            if enabled {
                let _ = host.discord.connect();
                let _ = host.discord.set_page_activity("Browsing", "SENZO", None);
            } else {
                let _ = host.discord.disconnect();
            }
            host.refresh();
        }
        ServiceCommand::SetDiscordPage { label, detail } => {
            if host.extras().app_settings.discord_rpc_enabled {
                let _ = host.discord.set_page_activity(&label, &detail, None);
            }
        }
        ServiceCommand::SetShortcut { action, value } => {
            let key = match action.as_str() {
                "palette" => SETTING_SHORTCUT_PALETTE,
                "fullscreen" => SETTING_SHORTCUT_FULLSCREEN,
                "mute" => SETTING_SHORTCUT_MUTE,
                "play_pause" => SETTING_SHORTCUT_PLAY_PAUSE,
                _ => {
                    host.notice(
                        SnapshotTopic::Settings,
                        "Unknown shortcut action.".to_owned(),
                    );
                    return;
                }
            };
            let normalized = value.trim().to_ascii_lowercase();
            if normalized.is_empty() || normalized.len() > 40 {
                host.notice(
                    SnapshotTopic::Settings,
                    "Shortcut cannot be empty.".to_owned(),
                );
                return;
            }
            if let Err(error) = senzo_storage::db::set_setting(key, &normalized).await {
                host.notice(
                    SnapshotTopic::Settings,
                    format!("Could not save shortcut: {error}"),
                );
                return;
            }
            host.update_extras(|extras| match action.as_str() {
                "palette" => extras.app_settings.shortcut_palette = normalized.clone(),
                "fullscreen" => extras.app_settings.shortcut_fullscreen = normalized.clone(),
                "mute" => extras.app_settings.shortcut_mute = normalized.clone(),
                "play_pause" => extras.app_settings.shortcut_play_pause = normalized.clone(),
                _ => {}
            });
            host.refresh();
        }
        ServiceCommand::SwitchProfile { profile_id, pin } => {
            if let Err(error) = switch_profile(host, &profile_id, pin.as_deref()).await {
                logging::warn(&format!("profile switch failed: {error:#}"));
                let message = if error.to_string().contains("PIN_REQUIRED") {
                    "This profile is PIN-protected. Enter the PIN to switch.".to_owned()
                } else {
                    format!("Could not switch profile: {error:#}")
                };
                host.notice(SnapshotTopic::Settings, message);
            }
        }
        ServiceCommand::CreateProfile { name, role } => match create_profile(&name, &role).await {
            Ok(created) => {
                refresh_profiles(host).await;
                host.notice(
                    SnapshotTopic::Settings,
                    format!("Created profile {}.", created.name),
                );
            }
            Err(error) => host.notice(
                SnapshotTopic::Settings,
                format!("Could not create profile: {error:#}"),
            ),
        },
        ServiceCommand::LoadProfiles => {
            refresh_profiles(host).await;
        }
        ServiceCommand::PlayStream { stream_index } => {
            crate::logging::info(&format!("player: PlayStream command index={stream_index}"));
            play_stream(host, &core, stream_index).await;
        }
        ServiceCommand::PlayExternalStream {
            url,
            headers,
            title,
            subtitle,
        } => {
            play_external_stream(host, &core, url, headers, title, subtitle).await;
        }
        ServiceCommand::PlayTorrentStream {
            info_hash,
            file_idx,
            title,
            subtitle,
        } => {
            crate::logging::info(&format!(
                "player: PlayTorrentStream command hash={} file_idx={:?} title={:?}",
                info_hash, file_idx, title
            ));
            play_torrent_stream(host, &core, info_hash, file_idx, title, subtitle).await;
        }
        ServiceCommand::AttachPlayerSurface { hwnd } => {
            *host
                .player_hwnd
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(hwnd);
            let pending = host
                .pending_playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if let Some(pending) = pending {
                if pending.awaiting_streaming_server || pending.url.trim().is_empty() {
                    crate::logging::info(&format!(
                        "player: surface attached but playback still resolving title={:?} awaiting={} url_empty={}",
                        pending.title,
                        pending.awaiting_streaming_server,
                        pending.url.trim().is_empty()
                    ));
                } else {
                    *host
                        .pending_playback
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) = None;
                    let has_session = host
                        .playback
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .is_some();
                    if !has_session
                        && let Err(error) =
                            start_playback_session(host, &core, hwnd, pending.clone()).await
                    {
                        logging::error(&format!("player: could not start MPV: {error:#}"));
                        host.notice(
                            SnapshotTopic::Player,
                            format!("Playback could not start: {error:#}"),
                        );
                        publish_player_snapshot(
                            host,
                            PlayerSnapshot {
                                active: true,
                                title: pending.title,
                                subtitle: pending.subtitle,
                                error: Some(format!("{error:#}")),
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }
        ServiceCommand::DetachPlayerSurface => {
            *host
                .player_hwnd
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = None;
        }
        ServiceCommand::TogglePause => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session.controller.send(PlaybackCommand::TogglePaused);
            }
        }
        ServiceCommand::SeekAbsolute { position_ms } => {
            let seconds = position_ms as f64 / 1000.0;
            let (duration, paused) = {
                let session = host.playback.lock().unwrap_or_else(PoisonError::into_inner);
                match session.as_ref() {
                    Some(session) => {
                        let _ = session
                            .controller
                            .send(PlaybackCommand::SeekAbsolute(seconds));
                        let state = session_state(session);
                        (state.duration.max(0.0), state.paused)
                    }
                    None => (0.0, true),
                }
            };
            dispatch(
                &core,
                Some(AppModelField::Player),
                Action::Player(ActionPlayer::Seek {
                    time: position_ms / 1000,
                    duration: duration.round().max(0.0) as u64,
                    device: "senzo-gpui".to_owned(),
                }),
            );
            let _ = paused;
        }
        ServiceCommand::SeekRelative { delta_ms } => {
            let seconds = delta_ms as f64 / 1000.0;
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SeekRelative(seconds));
            }
        }
        ServiceCommand::RequestPlayerThumbnail { seconds } => {
            request_player_thumbnail(&host, seconds);
        }
        ServiceCommand::ClearPlayerThumbnail => {
            clear_player_thumbnail(&host);
        }
        ServiceCommand::SetVolume { volume } => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetVolume(volume.clamp(0.0, 2.0)));
            }
        }
        ServiceCommand::ToggleMute => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let muted = session_state(session).muted;
                let _ = session.controller.send(PlaybackCommand::SetMuted(!muted));
            }
        }
        ServiceCommand::CycleSpeed => {
            const SPEEDS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let current = session_state(session).speed;
                let next = SPEEDS
                    .iter()
                    .copied()
                    .find(|speed| *speed > current + 0.001)
                    .unwrap_or(SPEEDS[0]);
                let _ = session.controller.send(PlaybackCommand::SetSpeed(next));
            }
        }
        ServiceCommand::CycleAudioTrack => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let state = session_state(session);
                if state.audio_tracks.len() > 1 {
                    let current = state
                        .audio_tracks
                        .iter()
                        .position(|track| track.selected)
                        .unwrap_or(0);
                    let next = &state.audio_tracks[(current + 1) % state.audio_tracks.len()];
                    let _ = session
                        .controller
                        .send(PlaybackCommand::SetAudioTrack(Some(next.id.clone())));
                }
            }
        }
        ServiceCommand::CycleSubtitleTrack => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let state = session_state(session);
                let mut options: Vec<Option<String>> = vec![None];
                options.extend(
                    state
                        .subtitle_tracks
                        .iter()
                        .map(|track| Some(track.id.clone())),
                );
                let current = options
                    .iter()
                    .position(|option| option.as_deref() == state.active_subtitle_track.as_deref())
                    .unwrap_or(0);
                let next = options[(current + 1) % options.len()].clone();
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetSubtitleTrack(next));
            }
        }
        ServiceCommand::SetAudioTrack { track_id } => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetAudioTrack(track_id));
            }
        }
        ServiceCommand::SetSubtitleTrack { track_id } => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetSubtitleTrack(track_id));
            }
        }
        ServiceCommand::SetSecondarySubtitleTrack { track_id } => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetSecondarySubtitleTrack(track_id));
            }
        }
        ServiceCommand::SetSubtitleDelay { delay_ms } => {
            let core_active = if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetSubtitleDelay(delay_ms));
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.subtitle_delay_ms = delay_ms;
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let core_active = meta.core.active;
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
                core_active
            } else {
                false
            };
            if core_active {
                update_core_stream_state(host, &core, |stream_state| {
                    stream_state.subtitle_delay = Some(delay_ms);
                });
            }
        }
        ServiceCommand::SetAudioDelay { delay_ms } => {
            let core_active = if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetAudioDelay(delay_ms));
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.audio_delay_ms = delay_ms;
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let core_active = meta.core.active;
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
                core_active
            } else {
                false
            };
            if core_active {
                update_core_stream_state(host, &core, |stream_state| {
                    stream_state.audio_delay = Some(delay_ms);
                });
            }
        }
        ServiceCommand::SetSubtitleScale { scale } => {
            let scale = scale.clamp(0.25, 4.0);
            let core_active = if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetSubtitleScale(scale));
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.subtitle_scale_percent = (scale * 100.0).round().clamp(25.0, 400.0) as u32;
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let core_active = meta.core.active;
                let percent = meta.subtitle_scale_percent;
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
                if core_active { Some(percent) } else { None }
            } else {
                None
            };
            if let Some(percent) = core_active {
                update_core_stream_state(host, &core, |stream_state| {
                    stream_state.subtitle_size = Some(percent as f32);
                });
            }
        }
        ServiceCommand::SetSubtitleOffset { offset_percent } => {
            let offset_percent = offset_percent.clamp(0.0, 100.0);
            let core_offset = if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetSubtitlePosition(
                        player_features::subtitle_position_from_offset(offset_percent),
                    ));
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.subtitle_offset_percent = offset_percent;
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let core_active = meta.core.active;
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
                core_active.then_some(offset_percent)
            } else {
                None
            };
            if let Some(offset) = core_offset {
                update_core_stream_state(host, &core, |stream_state| {
                    stream_state.subtitle_offset = Some(offset);
                });
            }
        }
        ServiceCommand::SetSubtitleBold { enabled } => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetSubtitleBold(enabled));
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.subtitle_bold = enabled;
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
            }
        }
        ServiceCommand::SetAudioPassthrough { enabled } => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetAudioPassthrough(enabled));
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.audio_passthrough = enabled;
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
            }
        }
        ServiceCommand::SetHdrMode { mode } => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session.controller.send(PlaybackCommand::SetHdrMode(mode));
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.hdr_mode = mode;
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
            }
        }
        ServiceCommand::SetSpatialAudioMode { mode } => {
            if mode == playback_mpv::SpatialAudioMode::OmniphonySpatial
                && host.spatial_omniphony_unavailable()
            {
                host.notice(
                    SnapshotTopic::Player,
                    "Omniphony 3D requires the patched libmpv runtime",
                );
                return;
            }
            if let Err(error) = senzo_storage::db::set_setting(
                player_features::SETTING_SPATIAL_AUDIO_MODE,
                player_features::spatial_audio_mode_id(mode),
            )
            .await
            {
                logging::warn(&format!(
                    "settings: could not persist spatial audio mode: {error:#}"
                ));
            }
            host.update_extras(|extras| extras.app_settings.spatial_audio_mode = mode);
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                apply_spatial_audio_mode(host, session, mode);
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.spatial_audio_requested = mode;
                meta.spatial_audio_status = format!(
                    "Applying {}...",
                    player_features::spatial_audio_mode_label(mode)
                );
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
            } else {
                // No active session: still record preference.
                host.notice(
                    SnapshotTopic::Player,
                    format!(
                        "Spatial audio set to {}.",
                        player_features::spatial_audio_mode_label(mode)
                    ),
                );
            }
        }
        ServiceCommand::SetShaderPreset { preset } => {
            let preset = player_features::ShaderPreset::try_from(preset)
                .unwrap_or(player_features::ShaderPreset::Off);
            if preset != player_features::ShaderPreset::Off {
                let config_dir = senzo_storage::paths::get().mpv().to_path_buf();
                let _ = player_features::ensure_shader_layout(&config_dir);
                let readiness = player_features::preset_readiness(&config_dir.join("shaders"));
                if !readiness[preset.index()] {
                    host.notice(
                        SnapshotTopic::Player,
                        format!("{} is not ready on this system.", preset.display_name()),
                    );
                    return;
                }
            }
            if let Err(error) = senzo_storage::db::set_setting(
                player_features::SETTING_SHADER_PRESET,
                &(preset as i32).to_string(),
            )
            .await
            {
                logging::warn(&format!(
                    "settings: could not persist shader preset: {error:#}"
                ));
            }
            host.update_extras(|extras| extras.app_settings.shader_preset = preset);
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(update) = meta.shader_tracker.select(preset) {
                    if let Some(command) = update.command {
                        let _ = session
                            .controller
                            .send(PlaybackCommand::ConfigureVideoShaders {
                                request_id: command.request_id,
                                paths: command.paths,
                            });
                    }
                }
                let state = session
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                publish_player_snapshot(
                    host,
                    player_snapshot_from_state(&state, &meta, None, false),
                );
            }
        }
        ServiceCommand::SetAbLoopA => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let state = session_state(session);
                let a = state.time.max(0.0);
                let b = state.ab_loop_b;
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetAbLoop { a: Some(a), b });
            }
        }
        ServiceCommand::SetAbLoopB => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let state = session_state(session);
                let a = state.ab_loop_a;
                let b = state.time.max(0.0);
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetAbLoop { a, b: Some(b) });
            }
        }
        ServiceCommand::ClearAbLoop => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let _ = session
                    .controller
                    .send(PlaybackCommand::SetAbLoop { a: None, b: None });
            }
        }
        ServiceCommand::SeekChapter { index } => {
            if let Some(session) = host
                .playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                let state = session_state(session);
                if let Some(chapter) = state.chapters.iter().find(|chapter| chapter.index == index)
                {
                    let _ = session
                        .controller
                        .send(PlaybackCommand::SeekAbsolute(chapter.start.max(0.0)));
                }
            }
        }
        ServiceCommand::PlayNextEpisode => {
            play_next_episode(host, &core).await;
        }
        ServiceCommand::StopPlayback => {
            stop_playback(host);
        }
        ServiceCommand::DeleteProfile { profile_id } => {
            match delete_profile(host, &profile_id).await {
                Ok(name) => {
                    refresh_profiles(host).await;
                    host.notice(SnapshotTopic::Settings, format!("Deleted profile {name}."));
                }
                Err(error) => host.notice(
                    SnapshotTopic::Settings,
                    format!("Could not delete profile: {error:#}"),
                ),
            }
        }
        ServiceCommand::SetProfilePin { profile_id, pin } => {
            match set_profile_pin(&profile_id, &pin).await {
                Ok(()) => {
                    refresh_profiles(host).await;
                    host.notice(SnapshotTopic::Settings, "Profile PIN updated.".to_owned());
                }
                Err(error) => host.notice(
                    SnapshotTopic::Settings,
                    format!("Could not set profile PIN: {error:#}"),
                ),
            }
        }
        ServiceCommand::ClearProfilePin { profile_id, pin } => {
            match clear_profile_pin(&profile_id, &pin).await {
                Ok(()) => {
                    refresh_profiles(host).await;
                    host.notice(SnapshotTopic::Settings, "Profile PIN removed.".to_owned());
                }
                Err(error) => host.notice(
                    SnapshotTopic::Settings,
                    format!("Could not remove profile PIN: {error:#}"),
                ),
            }
        }
        ServiceCommand::ExportBackup {
            path,
            include_secrets,
            passphrase,
        } => {
            if let Err(error) = ensure_not_kids(host, "export backups").await {
                host.notice(SnapshotTopic::Settings, format!("{error:#}"));
            } else {
                let destination = std::path::PathBuf::from(path);
                let secrets = if include_secrets {
                    match passphrase {
                        Some(passphrase) if passphrase.trim().len() >= 8 => {
                            match export_secret_entries(host).await {
                                Ok(entries) => Some(crate::backup::SecretExport {
                                    passphrase,
                                    entries,
                                }),
                                Err(error) => {
                                    host.notice(
                                        SnapshotTopic::Settings,
                                        format!("Could not read secrets for backup: {error:#}"),
                                    );
                                    None
                                }
                            }
                        }
                        _ => {
                            host.notice(
                                SnapshotTopic::Settings,
                                "Secret export requires a passphrase of at least 8 characters."
                                    .to_owned(),
                            );
                            None
                        }
                    }
                } else {
                    None
                };
                match crate::backup::create_backup(&destination, secrets).await {
                    Ok(manifest) => host.notice(
                        SnapshotTopic::Settings,
                        format!(
                            "Backup exported ({} profiles, {} tables).",
                            manifest
                                .table_rows
                                .get("local_profiles")
                                .copied()
                                .unwrap_or_default(),
                            manifest.table_rows.len()
                        ),
                    ),
                    Err(error) => host.notice(
                        SnapshotTopic::Settings,
                        format!("Could not export backup: {error}"),
                    ),
                }
            }
        }
        ServiceCommand::RestoreBackup { path, passphrase } => {
            if let Err(error) = ensure_not_kids(host, "restore backups").await {
                host.notice(SnapshotTopic::Settings, format!("{error:#}"));
            } else {
                let source = std::path::PathBuf::from(path);
                match crate::backup::preview_restore(&source).await {
                    Ok(preview) => {
                        let expected = preview.manifest.payload_checksum.clone();
                        match crate::backup::restore(&source, &expected).await {
                            Ok(result) => {
                                if preview.manifest.includes_secrets {
                                    if let Some(passphrase) =
                                        passphrase.filter(|p| !p.trim().is_empty())
                                    {
                                        match crate::backup::read_secret_export(
                                            &source,
                                            &passphrase,
                                        )
                                        .await
                                        {
                                            Ok(entries) => {
                                                if let Err(error) =
                                                    import_secret_entries(host, entries).await
                                                {
                                                    logging::warn(&format!(
                                                        "backup restore: secrets import failed: {error:#}"
                                                    ));
                                                    host.notice(SnapshotTopic::Settings, format!("Backup restored, but secrets import failed: {error:#}"));
                                                }
                                            }
                                            Err(error) => {
                                                logging::warn(&format!(
                                                    "backup restore: could not decrypt secrets: {error}"
                                                ));
                                                host.notice(SnapshotTopic::Settings, format!("Backup restored, but encrypted secrets could not be imported: {error}"));
                                            }
                                        }
                                    } else {
                                        host.notice(SnapshotTopic::Settings, "Backup restored. Encrypted secrets were not imported because no passphrase was provided.".to_owned());
                                    }
                                }
                                refresh_profiles(host).await;
                                host.notice(
                                    SnapshotTopic::Settings,
                                    format!(
                                        "Backup restored ({} profiles, {} downloads, {} local media items). Restart SENZO if any integration behaves stale.",
                                        result.profile_count, result.download_count, result.local_media_count
                                    ),
                                );
                            }
                            Err(error) => host.notice(
                                SnapshotTopic::Settings,
                                format!("Could not restore backup: {error}"),
                            ),
                        }
                    }
                    Err(error) => host.notice(
                        SnapshotTopic::Settings,
                        format!("Could not read backup: {error}"),
                    ),
                }
            }
        }
    }
}

fn session_state(session: &PlaybackSession) -> PlaybackState {
    session
        .state
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

fn update_core_stream_state(
    host: &ServiceHost,
    core: &CoreRuntime<DesktopEnv, AppModel>,
    update: impl FnOnce(&mut stremio_core::types::streams::StreamItemState),
) {
    let session_guard = host.playback.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(session) = session_guard.as_ref() else {
        return;
    };
    let meta = session
        .meta
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if !meta.core.active {
        return;
    }
    drop(session_guard);
    let mut state = core
        .model()
        .ok()
        .and_then(|model| model.player.stream_state.clone())
        .unwrap_or_default();
    update(&mut state);
    dispatch(
        core,
        Some(AppModelField::Player),
        Action::Player(ActionPlayer::StreamStateChanged { state }),
    );
}

fn apply_spatial_audio_mode(
    _host: &ServiceHost,
    session: &PlaybackSession,
    mode: playback_mpv::SpatialAudioMode,
) {
    let _ = session
        .controller
        .send(PlaybackCommand::SetSpatialAudioMode(mode));
}

fn restore_core_stream_state(
    core: &CoreRuntime<DesktopEnv, AppModel>,
    controller: &playback_mpv::PlaybackController,
) {
    let Ok(model) = core.model() else {
        return;
    };
    let settings = model.ctx.profile.settings.clone();
    let stream_state = model.player.stream_state.clone();

    if let Some(audio_lang) = settings.audio_language.as_ref() {
        let expanded = crate::player_features::expand_language_code(audio_lang);
        let _ = controller.send(PlaybackCommand::SetAudioLanguage(expanded));
    }
    if let Some(sub_lang) = settings.subtitles_language.as_ref() {
        if sub_lang != "none" && !sub_lang.is_empty() {
            let expanded = crate::player_features::expand_language_code(sub_lang);
            let _ = controller.send(PlaybackCommand::SetSubtitleLanguage(expanded));
        }
    }

    if let Some(stream_state) = stream_state {
        if let Some(speed) = stream_state.playback_speed {
            let _ = controller.send(PlaybackCommand::SetSpeed(f64::from(speed)));
        }
        if let Some(audio) = stream_state.audio_track.as_ref() {
            let _ = controller.send(PlaybackCommand::SetAudioTrack(Some(audio.id.clone())));
        } else {
            let _ = controller.send(PlaybackCommand::SetAudioTrack(Some("auto".to_owned())));
        }
        if let Some(subtitle) = stream_state.subtitle_track.as_ref() {
            let _ = controller.send(PlaybackCommand::SetSubtitleTrack(Some(subtitle.id.clone())));
        } else if !settings.subtitles_auto_select
            || settings.subtitles_language.as_deref() == Some("none")
        {
            let _ = controller.send(PlaybackCommand::SetSubtitleTrack(None));
        } else {
            let _ = controller.send(PlaybackCommand::SetSubtitleTrack(Some("auto".to_owned())));
        }
        if let Some(delay) = stream_state.subtitle_delay {
            let _ = controller.send(PlaybackCommand::SetSubtitleDelay(delay));
        }
        if let Some(scale) = stream_state.subtitle_size {
            let _ = controller.send(PlaybackCommand::SetSubtitleScale(f64::from(scale) / 100.0));
        }
        if let Some(offset) = stream_state.subtitle_offset {
            let _ = controller.send(PlaybackCommand::SetSubtitlePosition(
                crate::player_features::subtitle_position_from_offset(f32::from(offset)),
            ));
        }
        if let Some(delay) = stream_state.audio_delay {
            let _ = controller.send(PlaybackCommand::SetAudioDelay(delay));
        }
    } else {
        let _ = controller.send(PlaybackCommand::SetAudioTrack(Some("auto".to_owned())));
        if !settings.subtitles_auto_select || settings.subtitles_language.as_deref() == Some("none")
        {
            let _ = controller.send(PlaybackCommand::SetSubtitleTrack(None));
        } else {
            let _ = controller.send(PlaybackCommand::SetSubtitleTrack(Some("auto".to_owned())));
        }
    }
}

fn current_next_episode(
    core: &CoreRuntime<DesktopEnv, AppModel>,
) -> Option<(
    String,
    stremio_core::types::resource::Stream,
    Option<stremio_core::types::addon::ResourceRequest>,
    Option<stremio_core::types::addon::ResourceRequest>,
    Option<stremio_core::types::addon::ResourcePath>,
)> {
    let model = core.model().ok()?;
    let current = model.player.selected.as_ref()?;
    let next_video = model.player.next_video.as_ref()?;
    let next_stream = model.player.next_stream.clone()?;
    let mut stream_request = current.stream_request.clone();
    if let Some(request) = stream_request.as_mut() {
        request.path.id = next_video.id.clone();
    }
    let subtitles_path =
        current
            .subtitles_path
            .as_ref()
            .map(|path| stremio_core::types::addon::ResourcePath {
                id: next_video.id.clone(),
                ..path.clone()
            });
    let title = next_video.title.clone();
    Some((
        title,
        next_stream,
        stream_request,
        current.meta_request.clone(),
        subtitles_path,
    ))
}

async fn play_next_episode(host: &Arc<ServiceHost>, core: &CoreRuntime<DesktopEnv, AppModel>) {
    let Some((next_title, next_stream, stream_request, meta_request, subtitles_path)) =
        current_next_episode(core)
    else {
        host.notice(SnapshotTopic::Player, "No next episode is available.");
        return;
    };

    let proxy_headers = next_stream
        .behavior_hints
        .proxy_headers
        .as_ref()
        .map(|headers| {
            headers
                .request
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let needs_server_proxy = !proxy_headers.is_empty() || next_stream.behavior_hints.not_web_ready;
    let direct_url = if needs_server_proxy {
        None
    } else {
        match &next_stream.source {
            StreamSource::Url { url } => Some(url.to_string()),
            StreamSource::YouTube { yt_id } => {
                Some(format!("https://www.youtube.com/watch?v={yt_id}"))
            }
            StreamSource::External { external_url, .. } => external_url
                .as_ref()
                .filter(|url| matches!(url.scheme(), "http" | "https"))
                .map(ToString::to_string),
            _ => None,
        }
    };

    dispatch(
        core,
        Some(AppModelField::Player),
        Action::Player(ActionPlayer::NextVideo),
    );
    dispatch(
        core,
        Some(AppModelField::Player),
        Action::Load(ActionLoad::Player(Box::new(PlayerSelected {
            stream: next_stream.clone(),
            stream_request: stream_request.clone(),
            meta_request: meta_request.clone(),
            subtitles_path: subtitles_path.clone(),
        }))),
    );

    let awaiting_streaming_server = direct_url.is_none();
    let pending = PendingPlayback {
        url: direct_url.unwrap_or_default(),
        start_at: None,
        title: next_title.clone(),
        subtitle: String::new(),
        poster: None,
        headers: proxy_headers,
        core: CoreStreamContext {
            active: true,
            stream: Some(next_stream),
            stream_request,
            meta_request,
            subtitles_path,
        },
        stream_source: "Addon stream".to_owned(),
        stream_details: "Next episode".to_owned(),
        awaiting_streaming_server,
    };

    if pending.awaiting_streaming_server {
        publish_player_snapshot(
            host,
            PlayerSnapshot {
                active: true,
                loading: true,
                title: pending.title.clone(),
                subtitle: pending.subtitle.clone(),
                poster: pending.poster.clone(),
                volume: 1.0,
                speed: 1.0,
                status_message: "Resolving next episode through streaming server...".to_owned(),
                stream_source: pending.stream_source.clone(),
                stream_details: pending.stream_details.clone(),
                ..Default::default()
            },
        );
        *host
            .pending_playback
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(pending);
        resolve_pending_streaming_playback(host, core);
        return;
    }

    let has_session = host
        .playback
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some();

    publish_player_snapshot(
        host,
        PlayerSnapshot {
            active: true,
            loading: true,
            title: pending.title.clone(),
            subtitle: pending.subtitle.clone(),
            volume: 1.0,
            speed: 1.0,
            status_message: "Loading next episode...".to_owned(),
            stream_source: pending.stream_source.clone(),
            stream_details: pending.stream_details.clone(),
            ..Default::default()
        },
    );

    if has_session {
        if let Some(session) = host
            .playback
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            {
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.title = pending.title.clone();
                meta.subtitle = pending.subtitle.clone();
                meta.core = pending.core.clone();
                meta.stream_source = pending.stream_source.clone();
                meta.stream_details = pending.stream_details.clone();
                meta.status_message = "Loading next episode...".to_owned();
                meta.next_episode_title = None;
                meta.can_play_next = false;
            }
            restore_core_stream_state(core, &session.controller);
            let _ = session.controller.send(PlaybackCommand::Load {
                url: pending.url.clone(),
                start_at: pending.start_at,
            });
        }
        return;
    }

    let hwnd = *host
        .player_hwnd
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    match hwnd {
        Some(hwnd) => {
            if let Err(error) = start_playback_session(host, core, hwnd, pending.clone()).await {
                logging::error(&format!("player: could not start next episode: {error:#}"));
                host.notice(
                    SnapshotTopic::Player,
                    format!("Next episode could not start: {error:#}"),
                );
            }
        }
        None => {
            *host
                .pending_playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(pending);
        }
    }
}

fn thumbnail_cache_dir() -> PathBuf {
    std::env::temp_dir().join("senzo-gpui-thumbnails")
}

fn write_thumbnail_frame(frame: &playback_mpv::ThumbnailFrame) -> Option<String> {
    use std::io::Write as _;
    let dir = thumbnail_cache_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!(
        "thumb-{}-{}.bmp",
        frame.generation, frame.request_id
    ));
    let mut file = std::fs::File::create(&path).ok()?;
    let width = frame.width;
    let height = frame.height;
    let row_bytes = width.saturating_mul(4);
    let pixel_bytes = row_bytes.saturating_mul(height);
    let file_size = 54u32.saturating_add(pixel_bytes);
    let mut header = [0u8; 54];
    header[0..2].copy_from_slice(b"BM");
    header[2..6].copy_from_slice(&file_size.to_le_bytes());
    header[10..14].copy_from_slice(&54u32.to_le_bytes());
    header[14..18].copy_from_slice(&40u32.to_le_bytes());
    header[18..22].copy_from_slice(&(width as i32).to_le_bytes());
    header[22..26].copy_from_slice(&(-(height as i32)).to_le_bytes()); // top-down
    header[26..28].copy_from_slice(&1u16.to_le_bytes());
    header[28..30].copy_from_slice(&32u16.to_le_bytes());
    header[34..38].copy_from_slice(&pixel_bytes.to_le_bytes());
    file.write_all(&header).ok()?;
    // RGBA -> BGRA
    let mut bgra = Vec::with_capacity(frame.rgba.len());
    for px in frame.rgba.chunks_exact(4) {
        bgra.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    file.write_all(&bgra).ok()?;
    Some(path.to_string_lossy().into_owned())
}

fn start_thumbnail_session(
    host: &Arc<ServiceHost>,
    url: &str,
    start_at: f64,
) -> Option<ThumbnailSession> {
    let sink_host = Arc::clone(host);
    let runtime = playback_mpv::ThumbnailRuntime::start(
        playback_mpv::ThumbnailConfig::default(),
        move |event| handle_thumbnail_event(&sink_host, event),
    )
    .ok()?;
    let controller = runtime.controller();
    let _ = controller.load_source(playback_mpv::ThumbnailSource {
        generation: 1,
        url: url.to_owned(),
        initial_position: start_at.max(0.0),
    });
    Some(ThumbnailSession {
        controller,
        _runtime: runtime,
        request_id: AtomicU64::new(1),
    })
}

fn request_player_thumbnail(host: &Arc<ServiceHost>, seconds: f64) {
    let session = {
        let guard = host.playback.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_ref().and_then(|s| {
            s.thumbnail.as_ref().map(|t| {
                let request_id = t.request_id.fetch_add(1, Ordering::Relaxed) + 1;
                (t.controller.clone(), request_id)
            })
        })
    };
    let Some((controller, request_id)) = session else {
        return;
    };
    let _ = controller.request(playback_mpv::ThumbnailRequest {
        generation: 1,
        request_id,
        seconds: seconds.max(0.0),
    });
    update_thumbnail_preview(host, |preview| {
        preview.request_id = request_id;
        preview.requested_seconds = seconds.max(0.0);
        preview.status = "Loading thumbnail...".to_owned();
    });
}

fn clear_player_thumbnail(host: &Arc<ServiceHost>) {
    let controller = {
        let guard = host.playback.lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .as_ref()
            .and_then(|s| s.thumbnail.as_ref().map(|t| t.controller.clone()))
    };
    if let Some(controller) = controller {
        let _ = controller.clear();
    }
    update_thumbnail_preview(host, |preview| {
        preview.request_id = 0;
        preview.requested_seconds = 0.0;
        preview.image_path.clear();
        preview.status = "__cleared__".to_owned();
    });
}

fn update_thumbnail_preview(
    host: &Arc<ServiceHost>,
    update: impl FnOnce(&mut crate::services::snapshot::PlayerThumbnailPreview),
) {
    let mut last = host
        .last_snapshot
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut player = last.player.clone();
    update(&mut player.thumbnail_preview);
    if last.player == player {
        return;
    }
    last.player = player.clone();
    let snapshot = last.clone();
    drop(last);
    host.update_extras(|extras| extras.player = player.clone());
    host.shutdown
        .hub
        .publish_snapshot(Arc::new(snapshot.clone()), &[SnapshotTopic::Player]);
    let _ = host.snapshot_tx.send(snapshot);
}

fn handle_thumbnail_event(host: &Arc<ServiceHost>, event: playback_mpv::ThumbnailEvent) {
    match event {
        playback_mpv::ThumbnailEvent::Frame(frame) => {
            if let Some(path) = write_thumbnail_frame(&frame) {
                update_thumbnail_preview(host, |preview| {
                    preview.request_id = frame.request_id;
                    preview.requested_seconds = frame.requested_seconds;
                    preview.image_path = path;
                    preview.status = match frame.quality {
                        playback_mpv::ThumbnailQuality::Fast => "Preview".to_owned(),
                        playback_mpv::ThumbnailQuality::Exact => "Preview".to_owned(),
                        playback_mpv::ThumbnailQuality::Cached => "Preview".to_owned(),
                    };
                });
            }
        }
        playback_mpv::ThumbnailEvent::RequestFailed {
            request_id, reason, ..
        } => {
            update_thumbnail_preview(host, |preview| {
                if preview.request_id == request_id || preview.request_id == 0 {
                    preview.request_id = request_id;
                    preview.status = format!("Thumbnail unavailable: {reason:?}");
                    preview.image_path.clear();
                }
            });
        }
        playback_mpv::ThumbnailEvent::SourceUnavailable { reason, .. } => {
            update_thumbnail_preview(host, |preview| {
                preview.status = format!("Thumbnails unavailable: {reason:?}");
                preview.image_path.clear();
            });
        }
        _ => {}
    }
}

fn sync_discord_player(host: &ServiceHost, player: &PlayerSnapshot) {
    if !host.extras().app_settings.discord_rpc_enabled {
        return;
    }
    if player.active {
        let total = (player.duration_ms > 0).then_some(player.duration_ms);
        let (start_ts, end_ts) = if player.paused || total.is_none() {
            (None, None)
        } else {
            let now = chrono::Utc::now().timestamp();
            let pos = (player.position_ms / 1000) as i64;
            let dur = (total.unwrap_or(0) / 1000) as i64;
            let start = now - pos;
            (Some(start), Some(start + dur))
        };
        let detail = if player.subtitle.trim().is_empty() {
            "Playing in SENZO"
        } else {
            player.subtitle.as_str()
        };
        let _ = host
            .discord
            .set_playback_activity(&player.title, detail, None, start_ts, end_ts);
    } else {
        let _ = host.discord.clear_playback_activity();
        let _ = host.discord.set_page_activity("Browsing", "SENZO", None);
    }
}

/// Publishes a player-only snapshot update without re-projecting the whole
/// core model. Safe to call from the MPV actor thread.
fn publish_player_snapshot(host: &ServiceHost, mut player: PlayerSnapshot) {
    host.update_extras(|extras| extras.player = player.clone());
    let mut last = host
        .last_snapshot
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if player.thumbnail_preview.status == "__cleared__" {
        player.thumbnail_preview = Default::default();
    } else if player.active
        && player.thumbnail_preview == Default::default()
        && last.player.thumbnail_preview != Default::default()
    {
        player.thumbnail_preview = last.player.thumbnail_preview.clone();
    }
    if last.player == player {
        return;
    }
    last.player = player.clone();
    let snapshot = last.clone();
    drop(last);
    host.shutdown
        .hub
        .publish_snapshot(Arc::new(snapshot.clone()), &[SnapshotTopic::Player]);
    let _ = host.snapshot_tx.send(snapshot);
    sync_discord_player(host, &player);
}

fn player_snapshot_from_state(
    state: &PlaybackState,
    meta: &PlayerMeta,
    error: Option<String>,
    ended: bool,
) -> PlayerSnapshot {
    player_snapshot_from_state_with_thumb(state, meta, error, ended, Default::default())
}

fn player_snapshot_from_state_with_thumb(
    state: &PlaybackState,
    meta: &PlayerMeta,
    error: Option<String>,
    ended: bool,
    thumbnail_preview: crate::services::snapshot::PlayerThumbnailPreview,
) -> PlayerSnapshot {
    let track_label = |title: &Option<String>, language: &Option<String>, id: &str| {
        let mut label = title
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_default();
        if let Some(language) = language.as_ref().filter(|value| !value.is_empty()) {
            if !label.is_empty() {
                label.push_str(" · ");
            }
            label.push_str(language);
        }
        if label.is_empty() {
            label = id.to_owned();
        }
        label
    };
    let audio_tracks: Vec<PlayerTrackView> = state
        .audio_tracks
        .iter()
        .map(|track| PlayerTrackView {
            id: track.id.clone(),
            label: track_label(&track.title, &track.language, &track.id),
            selected: track.selected
                || state.active_audio_track.as_deref() == Some(track.id.as_str()),
        })
        .collect();
    let subtitle_tracks: Vec<PlayerTrackView> = state
        .subtitle_tracks
        .iter()
        .map(|track| PlayerTrackView {
            id: track.id.clone(),
            label: track_label(&track.title, &track.language, &track.id),
            selected: track.selected
                || state.active_subtitle_track.as_deref() == Some(track.id.as_str()),
        })
        .collect();
    let active_audio = audio_tracks
        .iter()
        .find(|track| track.selected)
        .map(|track| track.id.clone())
        .or_else(|| state.active_audio_track.clone());
    let active_subtitle = subtitle_tracks
        .iter()
        .find(|track| track.selected)
        .map(|track| track.id.clone())
        .or_else(|| state.active_subtitle_track.clone());
    let chapters = state
        .chapters
        .iter()
        .map(|chapter| PlayerChapterView {
            index: chapter.index,
            title: chapter.title.clone(),
            start_ms: (chapter.start.max(0.0) * 1000.0) as u64,
            end_ms: (chapter.end.max(0.0) * 1000.0) as u64,
        })
        .collect();
    let shader_projection = meta.shader_tracker.projection();

    PlayerSnapshot {
        active: true,
        loading: state.loading || (!state.loaded && !ended),
        title: meta.title.clone(),
        subtitle: meta.subtitle.clone(),
        poster: meta.poster.clone(),
        paused: state.paused,
        buffering: state.buffering,
        seeking: state.seeking,
        position_ms: (state.time.max(0.0) * 1000.0) as u64,
        duration_ms: (state.duration.max(0.0) * 1000.0) as u64,
        buffered_until_ms: (state.buffered_until.max(0.0) * 1000.0) as u64,
        cache_buffering_percent: state.cache_buffering_percent,
        volume: state.volume,
        muted: state.muted,
        speed: state.speed,
        audio_tracks,
        audio_track: active_audio,
        subtitle_tracks,
        subtitle_track: active_subtitle,
        secondary_subtitle_track: state.active_secondary_subtitle_track.clone(),
        subtitle_delay_ms: meta.subtitle_delay_ms,
        audio_delay_ms: meta.audio_delay_ms,
        subtitle_scale_percent: meta.subtitle_scale_percent,
        subtitle_offset_percent: meta.subtitle_offset_percent,
        subtitle_bold: meta.subtitle_bold,
        audio_passthrough: meta.audio_passthrough,
        chapters,
        ab_loop_a_ms: state.ab_loop_a.map(|v| (v.max(0.0) * 1000.0) as u64),
        ab_loop_b_ms: state.ab_loop_b.map(|v| (v.max(0.0) * 1000.0) as u64),
        hdr_mode: state.hdr_mode,
        hdr_content: state.hdr_content,
        hdr_passthrough_available: state.hdr_passthrough_available,
        spatial_audio_requested: state.spatial_audio_requested,
        spatial_audio_applied: state.spatial_audio_applied,
        spatial_audio_status: meta.spatial_audio_status.clone(),
        shader_preset: shader_projection.active_preset,
        shader_status: shader_projection.status,
        shader_availability: shader_projection.availability,
        next_episode_title: meta.next_episode_title.clone(),
        can_play_next: meta.can_play_next,
        stream_source: meta.stream_source.clone(),
        stream_details: meta.stream_details.clone(),
        status_message: meta.status_message.clone(),
        filename: state.filename.clone().unwrap_or_default(),
        file_size: state.file_size,
        file_format: state.file_format.clone().unwrap_or_default(),
        video_format: state.video_format.clone().unwrap_or_default(),
        audio_format: state.audio_format.clone().unwrap_or_default(),
        hardware_decoder: state.hardware_decoder.clone().unwrap_or_default(),
        error,
        ended,
        fullscreen: false,
        thumbnail_preview,
    }
}

/// Mirrors the Slint watch-progress contract: core stores library progress in
/// seconds (matching the existing shared database), so `TimeChanged` and
/// `Seek` are dispatched in seconds and at most once every few seconds.
fn dispatch_progress(
    core: &CoreRuntime<DesktopEnv, AppModel>,
    progress: &Arc<Mutex<ProgressTracker>>,
    state: &PlaybackState,
) {
    if !state.loaded || state.duration <= 0.0 {
        return;
    }
    let mut progress = progress.lock().unwrap_or_else(PoisonError::into_inner);
    if progress.last_paused != Some(state.paused) {
        progress.last_paused = Some(state.paused);
        dispatch(
            core,
            Some(AppModelField::Player),
            Action::Player(ActionPlayer::PausedChanged {
                paused: state.paused,
            }),
        );
    }
    let now = Instant::now();
    let time_secs = state.time.round().max(0.0) as u64;
    let duration_secs = state.duration.round().max(0.0) as u64;
    if !state.seeking
        && time_secs >= progress.last_time
        && progress
            .last_time_dispatch
            .is_none_or(|last| now.duration_since(last) >= Duration::from_secs(5))
    {
        progress.last_time = time_secs;
        progress.last_time_dispatch = Some(now);
        dispatch(
            core,
            Some(AppModelField::Player),
            Action::Player(ActionPlayer::TimeChanged {
                time: time_secs,
                duration: duration_secs,
                device: "senzo-gpui".to_owned(),
            }),
        );
    }
}

fn handle_playback_event(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
    meta: &Arc<Mutex<PlayerMeta>>,
    state_slot: &Arc<Mutex<PlaybackState>>,
    progress: &Arc<Mutex<ProgressTracker>>,
    event: PlaybackEvent,
) {
    match event {
        PlaybackEvent::State(state) => {
            *state_slot.lock().unwrap_or_else(PoisonError::into_inner) = (*state).clone();
            let meta_now = meta.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let snapshot = player_snapshot_from_state(&state, &meta_now, None, false);
            publish_player_snapshot(host, snapshot);
            dispatch_progress(core, progress, &state);
        }
        PlaybackEvent::FileLoaded => {
            logging::info("player: file loaded");
            let mut meta_guard = meta.lock().unwrap_or_else(PoisonError::into_inner);
            meta_guard.status_message.clear();
            let state = state_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            publish_player_snapshot(
                host,
                player_snapshot_from_state(&state, &meta_guard, None, false),
            );
        }
        PlaybackEvent::ChaptersUpdated(_chapters) => {
            let meta_now = meta.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let state = state_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            publish_player_snapshot(
                host,
                player_snapshot_from_state(&state, &meta_now, None, false),
            );
        }
        PlaybackEvent::HdrStateChanged {
            requested,
            applied,
            content_hdr: _,
            passthrough_available: _,
        } => {
            let mut meta_guard = meta.lock().unwrap_or_else(PoisonError::into_inner);
            meta_guard.hdr_mode = applied;
            if requested == playback_mpv::HdrMode::Passthrough && applied != requested {
                meta_guard.status_message =
                    "HDR passthrough unavailable; tone mapping is active".to_owned();
            }
            let state = state_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            publish_player_snapshot(
                host,
                player_snapshot_from_state(&state, &meta_guard, None, false),
            );
        }
        PlaybackEvent::SpatialAudioChanged {
            requested,
            applied,
            message,
        } => {
            let unavailable = requested == playback_mpv::SpatialAudioMode::OmniphonySpatial
                && applied != requested
                && message
                    .to_ascii_lowercase()
                    .contains("requires the patched libmpv runtime");
            if unavailable {
                host.set_omniphony_unavailable(true);
            } else if applied == playback_mpv::SpatialAudioMode::OmniphonySpatial {
                host.set_omniphony_unavailable(false);
            }
            let mut meta_guard = meta.lock().unwrap_or_else(PoisonError::into_inner);
            meta_guard.spatial_audio_requested = requested;
            meta_guard.spatial_audio_applied = applied;
            meta_guard.spatial_audio_status = message.clone();
            let state = state_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            publish_player_snapshot(
                host,
                player_snapshot_from_state(&state, &meta_guard, None, false),
            );
            if unavailable {
                host.notice(
                    SnapshotTopic::Player,
                    "Omniphony 3D requires the patched libmpv runtime",
                );
            }
        }
        PlaybackEvent::VideoShadersConfigured { request_id } => {
            let mut meta_guard = meta.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = meta_guard.shader_tracker.configured(request_id);
            let state = state_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            publish_player_snapshot(
                host,
                player_snapshot_from_state(&state, &meta_guard, None, false),
            );
        }
        PlaybackEvent::VideoShadersRejected {
            request_id,
            message,
        } => {
            let mut meta_guard = meta.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = meta_guard
                .shader_tracker
                .rejected(request_id, message.clone());
            let state = state_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            publish_player_snapshot(
                host,
                player_snapshot_from_state(&state, &meta_guard, None, false),
            );
            host.notice(
                SnapshotTopic::Player,
                format!("Shader preset could not be applied: {message}"),
            );
        }
        PlaybackEvent::Ended { reason, error } => {
            logging::info(&format!("player: playback ended ({reason:?})"));
            if let Some(error) = &error {
                logging::error(&format!("player: {error}"));
            }
            let meta_now = meta.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let state = state_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let mut snapshot = player_snapshot_from_state(&state, &meta_now, error.clone(), true);
            snapshot.loading = false;
            snapshot.paused = true;
            snapshot.ended = true;
            publish_player_snapshot(host, snapshot);

            let is_core_stream = meta_now.core.active;
            if is_core_stream && matches!(reason, EndReason::Eof | EndReason::Redirect) {
                dispatch(
                    core,
                    Some(AppModelField::Player),
                    Action::Player(ActionPlayer::Ended),
                );
            }

            if matches!(reason, EndReason::Eof) && is_core_stream {
                let binge = core
                    .model()
                    .ok()
                    .map(|model| model.ctx.profile.settings.binge_watching)
                    .unwrap_or(false);
                let can_next = meta_now.can_play_next;
                if binge && can_next {
                    let host = Arc::clone(host);
                    let core = core.clone();
                    let task_host = Arc::clone(&host);
                    host.runtime.spawn(async move {
                        play_next_episode(&task_host, &core).await;
                    });
                }
            }
        }
        PlaybackEvent::Error(message) => {
            logging::error(&format!("player: {message}"));
            let mut meta_guard = meta.lock().unwrap_or_else(PoisonError::into_inner);
            meta_guard.status_message = message.clone();
            let state = state_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let snapshot =
                player_snapshot_from_state(&state, &meta_guard, Some(message.clone()), false);
            publish_player_snapshot(host, snapshot);
            host.notice(SnapshotTopic::Player, format!("Playback error: {message}"));
        }
        PlaybackEvent::Warning(message) => {
            logging::warn(&format!("player: {message}"));
            let mut meta_guard = meta.lock().unwrap_or_else(PoisonError::into_inner);
            meta_guard.status_message = message;
            let state = state_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            publish_player_snapshot(
                host,
                player_snapshot_from_state(&state, &meta_guard, None, false),
            );
        }
        PlaybackEvent::Shutdown => {}
        _ => {}
    }
}
async fn play_local_path(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
    path: PathBuf,
    title: String,
) {
    if !path.is_file() {
        host.notice(
            SnapshotTopic::LocalLibrary,
            "The media file no longer exists on disk.",
        );
        return;
    }
    let pending = PendingPlayback {
        url: path.to_string_lossy().into_owned(),
        start_at: None,
        title,
        subtitle: "Local media".to_owned(),
        poster: None,
        headers: Vec::new(),
        core: CoreStreamContext::default(),
        stream_source: "Local file".to_owned(),
        stream_details: path.display().to_string(),
        awaiting_streaming_server: false,
    };
    publish_player_snapshot(
        host,
        PlayerSnapshot {
            active: true,
            loading: true,
            title: pending.title.clone(),
            subtitle: pending.subtitle.clone(),
            volume: 1.0,
            speed: 1.0,
            stream_source: pending.stream_source.clone(),
            stream_details: pending.stream_details.clone(),
            ..Default::default()
        },
    );
    if let Some(session) = host
        .playback
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        {
            let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
            let preserved = meta.clone();
            *meta = PlayerMeta {
                title: pending.title.clone(),
                subtitle: pending.subtitle.clone(),
                poster: pending.poster.clone(),
                stream_source: pending.stream_source.clone(),
                stream_details: pending.stream_details.clone(),
                subtitle_delay_ms: 0,
                audio_delay_ms: 0,
                subtitle_scale_percent: preserved.subtitle_scale_percent,
                subtitle_offset_percent: preserved.subtitle_offset_percent,
                subtitle_bold: preserved.subtitle_bold,
                audio_passthrough: preserved.audio_passthrough,
                hdr_mode: preserved.hdr_mode,
                spatial_audio_requested: preserved.spatial_audio_requested,
                spatial_audio_applied: preserved.spatial_audio_applied,
                spatial_audio_status: preserved.spatial_audio_status.clone(),
                shader_tracker: preserved.shader_tracker.clone(),
                ..PlayerMeta::default()
            };
        }
        let _ = session.controller.send(PlaybackCommand::Load {
            url: pending.url.clone(),
            start_at: None,
        });
        return;
    }
    let hwnd = *host
        .player_hwnd
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(hwnd) = hwnd {
        if let Err(error) = start_playback_session(host, core, hwnd, pending.clone()).await {
            host.notice(
                SnapshotTopic::Player,
                format!("Could not play local media: {error:#}"),
            );
            publish_player_snapshot(
                host,
                PlayerSnapshot {
                    active: true,
                    title: pending.title,
                    subtitle: pending.subtitle,
                    error: Some(format!("{error:#}")),
                    ..Default::default()
                },
            );
        }
    } else {
        *host
            .pending_playback
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(pending);
    }
}

async fn play_torrent_stream(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
    info_hash: String,
    file_idx: Option<u16>,
    title: String,
    subtitle: String,
) {
    let info_hash = info_hash.trim().to_ascii_lowercase();
    if info_hash.len() != 40 || !info_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        host.notice(
            SnapshotTopic::Player,
            "This torrent stream is missing a valid info hash.",
        );
        return;
    }
    let bytes = match hex::decode(&info_hash) {
        Ok(bytes) if bytes.len() == 20 => bytes,
        _ => {
            host.notice(
                SnapshotTopic::Player,
                "This torrent stream has an invalid info hash.",
            );
            return;
        }
    };
    let mut info_hash_arr = [0u8; 20];
    info_hash_arr.copy_from_slice(&bytes);

    let stream = stremio_core::types::resource::Stream {
        source: stremio_core::types::resource::StreamSource::Torrent {
            info_hash: info_hash_arr,
            file_idx,
            announce: Vec::new(),
            file_must_include: Vec::new(),
        },
        name: Some(title.clone()),
        description: Some(subtitle.clone()),
        thumbnail: None,
        subtitles: Vec::new(),
        behavior_hints: Default::default(),
    };

    dispatch(
        core,
        Some(AppModelField::Player),
        Action::Load(ActionLoad::Player(Box::new(PlayerSelected {
            stream,
            stream_request: None,
            meta_request: None,
            subtitles_path: None,
        }))),
    );

    let pending = PendingPlayback {
        url: String::new(),
        start_at: None,
        title: if title.trim().is_empty() {
            "SENZO".to_owned()
        } else {
            title
        },
        subtitle,
        poster: None,
        headers: Vec::new(),
        core: CoreStreamContext::default(),
        stream_source: "Plugin torrent".to_owned(),
        stream_details: "Waiting for streaming server".to_owned(),
        awaiting_streaming_server: true,
    };
    publish_player_snapshot(
        host,
        PlayerSnapshot {
            active: true,
            loading: true,
            title: pending.title.clone(),
            subtitle: pending.subtitle.clone(),
            volume: 1.0,
            speed: 1.0,
            stream_source: pending.stream_source.clone(),
            stream_details: pending.stream_details.clone(),
            ..Default::default()
        },
    );
    *host
        .pending_playback
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(pending);
    resolve_pending_streaming_playback(host, core);
}
async fn play_external_stream(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
    url: String,
    headers: Vec<(String, String)>,
    title: String,
    subtitle: String,
) {
    let trimmed = url.trim();
    crate::logging::info(&format!(
        "player: external stream requested title={:?} url={} headers={}",
        title,
        trimmed,
        headers.len()
    ));
    if trimmed.to_ascii_lowercase().starts_with("magnet:?") {
        if let Some(info_hash) = trimmed.split('&').find_map(|part| {
            let part = part
                .strip_prefix("magnet:?xt=")
                .or_else(|| part.strip_prefix("xt="));
            let value = part?;
            let value = value.strip_prefix("urn:btih:").unwrap_or(value);
            let value = value.trim();
            if value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
                Some(value.to_ascii_lowercase())
            } else {
                None
            }
        }) {
            return play_torrent_stream(host, core, info_hash, None, title, subtitle).await;
        }
        host.notice(
            SnapshotTopic::Player,
            "This magnet link is missing a supported info hash.",
        );
        return;
    }

    let (play_url, details_url) = match url::Url::parse(trimmed) {
        Ok(parsed) if !parsed.scheme().is_empty() => (trimmed.to_owned(), trimmed.to_owned()),
        _ => {
            let lower = trimmed.to_ascii_lowercase();
            let looks_like_url = lower.contains("://")
                || lower.starts_with("magnet:?")
                || lower.starts_with("data:");
            if looks_like_url {
                // Plugin URLs can be oddly formed; let MPV validate/playback report the real error.
                (trimmed.to_owned(), trimmed.to_owned())
            } else {
                host.notice(
                    SnapshotTopic::Player,
                    "This external stream does not contain a supported media URL.",
                );
                return;
            }
        }
    };
    let safe_headers = headers
        .into_iter()
        .filter(|(name, value)| {
            !name.is_empty()
                && name.len() <= 128
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                && value.len() <= 4096
                && !value.chars().any(|ch| matches!(ch, '\r' | '\n' | ','))
        })
        .take(24)
        .collect::<Vec<_>>();
    let pending = PendingPlayback {
        url: play_url,
        start_at: None,
        title: if title.trim().is_empty() {
            "SENZO".to_owned()
        } else {
            title
        },
        subtitle,
        poster: None,
        headers: safe_headers,
        core: CoreStreamContext::default(),
        stream_source: "External URL".to_owned(),
        stream_details: details_url,
        awaiting_streaming_server: false,
    };
    publish_player_snapshot(
        host,
        PlayerSnapshot {
            active: true,
            loading: true,
            title: pending.title.clone(),
            subtitle: pending.subtitle.clone(),
            volume: 1.0,
            speed: 1.0,
            stream_source: pending.stream_source.clone(),
            stream_details: pending.stream_details.clone(),
            ..Default::default()
        },
    );
    if let Some(session) = host
        .playback
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        {
            let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
            let preserved = meta.clone();
            *meta = PlayerMeta {
                title: pending.title.clone(),
                subtitle: pending.subtitle.clone(),
                poster: pending.poster.clone(),
                stream_source: pending.stream_source.clone(),
                stream_details: pending.stream_details.clone(),
                subtitle_delay_ms: 0,
                audio_delay_ms: 0,
                subtitle_scale_percent: preserved.subtitle_scale_percent,
                subtitle_offset_percent: preserved.subtitle_offset_percent,
                subtitle_bold: preserved.subtitle_bold,
                audio_passthrough: preserved.audio_passthrough,
                hdr_mode: preserved.hdr_mode,
                spatial_audio_requested: preserved.spatial_audio_requested,
                spatial_audio_applied: preserved.spatial_audio_applied,
                spatial_audio_status: preserved.spatial_audio_status.clone(),
                shader_tracker: preserved.shader_tracker.clone(),
                ..PlayerMeta::default()
            };
        }
        if let Err(error) = session.controller.send(PlaybackCommand::LoadWithHeaders {
            url: pending.url.clone(),
            start_at: None,
            headers: pending.headers.clone(),
        }) {
            crate::logging::warn(&format!(
                "player: failed to send external stream load to active session: {error}"
            ));
            host.notice(
                SnapshotTopic::Player,
                format!("Could not load external stream: {error}"),
            );
        } else {
            crate::logging::info(&format!(
                "player: external stream load sent to active session ({})",
                pending.url
            ));
        }
        return;
    }
    let hwnd = *host
        .player_hwnd
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(hwnd) = hwnd {
        if let Err(error) = start_playback_session(host, core, hwnd, pending.clone()).await {
            host.notice(
                SnapshotTopic::Player,
                format!("Could not play external stream: {error:#}"),
            );
            publish_player_snapshot(
                host,
                PlayerSnapshot {
                    active: true,
                    title: pending.title,
                    subtitle: pending.subtitle,
                    error: Some(format!("{error:#}")),
                    ..Default::default()
                },
            );
        }
    } else {
        crate::logging::info("player: external stream queued until player surface is attached");
        *host
            .pending_playback
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(pending);
    }
}

fn details_source_key(id: &str, media_type: &str, video_id: Option<&str>) -> String {
    format!("{media_type}:{id}:{}", video_id.unwrap_or_default())
}

fn direct_request_from_model(model: &AppModel) -> Option<DirectRequest> {
    let selected = model.meta_details.selected.as_ref()?;
    let resource = model
        .meta_details
        .meta_items
        .iter()
        .find(|resource| resource.request.path.eq_no_extra(&selected.meta_path))?;
    let meta = resource.content.as_ref()?.ready()?;
    let raw_type = selected.meta_path.r#type.as_str();
    let media_type =
        if raw_type.eq_ignore_ascii_case("series") || raw_type.eq_ignore_ascii_case("tv") {
            "series"
        } else {
            "movie"
        };
    let meta_id = selected.meta_path.id.clone();
    let video_id = selected
        .stream_path
        .as_ref()
        .map(|path| path.id.clone())
        .or_else(|| (media_type == "movie").then(|| meta_id.clone()));
    let video = video_id
        .as_deref()
        .and_then(|id| meta.videos.iter().find(|video| video.id == id));
    let imdb_id = if meta_id.starts_with("tt") {
        Some(meta_id.clone())
    } else {
        meta.preview.links.iter().find_map(|link| {
            if !link.category.eq_ignore_ascii_case("imdb") {
                return None;
            }
            link.url
                .path()
                .split('/')
                .find(|segment| {
                    segment.strip_prefix("tt").is_some_and(|digits| {
                        (7..=10).contains(&digits.len())
                            && digits.chars().all(|ch| ch.is_ascii_digit())
                    })
                })
                .map(str::to_owned)
        })
    };
    let year = meta
        .preview
        .released
        .map(|released| released.year())
        .or_else(|| {
            meta.preview
                .release_info
                .as_deref()
                .and_then(|value| value.get(..4))
                .and_then(|value| value.parse::<i32>().ok())
        });
    Some(DirectRequest {
        imdb_id,
        meta_id,
        media_type: media_type.to_owned(),
        title: meta.preview.name.clone(),
        year,
        season: video
            .and_then(|video| video.series_info.as_ref())
            .and_then(|info| i32::try_from(info.season).ok()),
        episode: video
            .and_then(|video| video.series_info.as_ref())
            .and_then(|info| i32::try_from(info.episode).ok()),
        episode_title: video.map(|video| video.title.clone()),
        video_id,
    })
}

async fn resolve_tmdb_id(request: &DirectRequest) -> Result<String, String> {
    let raw = request.meta_id.trim();
    if let Some(id) = raw.strip_prefix("tmdb:")
        && !id.is_empty()
        && id.chars().all(|ch| ch.is_ascii_digit())
    {
        return Ok(id.to_owned());
    }
    if !raw.is_empty() && raw.chars().all(|ch| ch.is_ascii_digit()) {
        return Ok(raw.to_owned());
    }

    let mut url = url::Url::parse("https://senzo-api.vercel.app/api/tmdb/search")
        .map_err(|_| "TMDB lookup URL is invalid".to_owned())?;
    url.query_pairs_mut()
        .append_pair("query", request.title.trim())
        .append_pair(
            "type",
            if request.media_type == "series" {
                "tv"
            } else {
                "movie"
            },
        );
    let response = SafeHttp::new()
        .get_text(url.as_str(), 2 * 1024 * 1024)
        .await
        .map_err(|error| format!("TMDB lookup failed: {error}"))?;
    let value: serde_json::Value = serde_json::from_str(&response.body)
        .map_err(|_| "TMDB lookup returned invalid JSON".to_owned())?;
    let results = value
        .get("results")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "TMDB lookup returned no results".to_owned())?;
    let year = request.year.map(|year| year.to_string());
    let selected = results
        .iter()
        .find(|result| {
            let date_key = if request.media_type == "series" {
                "first_air_date"
            } else {
                "release_date"
            };
            let date = result.get(date_key).and_then(serde_json::Value::as_str);
            year.as_deref()
                .is_some_and(|year| date.is_some_and(|date| date.starts_with(year)))
        })
        .or_else(|| results.first())
        .ok_or_else(|| "No TMDB match was found for this title".to_owned())?;
    selected
        .get("id")
        .and_then(serde_json::Value::as_u64)
        .map(|id| id.to_string())
        .ok_or_else(|| "TMDB result did not include a numeric id".to_owned())
}

fn schedule_external_source_query(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
    id: &str,
    media_type: &str,
    video_id: Option<String>,
) {
    let id = id.to_owned();
    let media_type = media_type.to_owned();
    let query_key = details_source_key(&id, &media_type, video_id.as_deref());
    if let Some(previous) = host
        .external_source_task
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        previous.abort();
    }
    host.set_external_sources(ExternalSourceResults {
        query_key: query_key.clone(),
        loading: true,
        ..Default::default()
    });
    host.refresh();

    let task_host = Arc::clone(host);
    let core = core.clone();
    let task = tokio::spawn(async move {
        let mut request = None;
        for _ in 0..80 {
            if task_host.is_closed() || task_host.external_sources().query_key != query_key {
                return;
            }
            request = core.model().ok().and_then(|model| {
                let selected = model.meta_details.selected.as_ref()?;
                let stream_matches = match video_id.as_deref() {
                    Some(expected) => {
                        selected.stream_path.as_ref().map(|path| path.id.as_str()) == Some(expected)
                    }
                    None => true,
                };
                if selected.meta_path.id != id
                    || selected.meta_path.r#type != media_type
                    || !stream_matches
                {
                    return None;
                }
                direct_request_from_model(&model)
            });
            if request.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }

        let Some(request) = request else {
            if task_host.external_sources().query_key == query_key {
                task_host.set_external_sources(ExternalSourceResults {
                    query_key,
                    loading: false,
                    error: Some(
                        "Metadata was not ready in time to search external providers.".to_owned(),
                    ),
                    ..Default::default()
                });
                task_host.refresh();
            }
            return;
        };

        let plugins = task_host.plugins();
        let direct_sources = task_host.direct_sources();
        let plugin_enabled = {
            let snapshot = plugins.snapshot();
            snapshot.config.enabled
                && snapshot.config.providers.iter().any(|provider| {
                    provider.enabled
                        && snapshot.config.repositories.iter().any(|repo| {
                            repo.enabled && repo.manifest_url == provider.repository_url
                        })
                })
        };

        let plugin_future =
            async {
                if !plugin_enabled {
                    let snap = plugins.snapshot();
                    let err = if !snap.config.enabled {
                        None
                    } else if snap.config.providers.is_empty() {
                        Some(
                            "No plugin providers loaded yet. Open Plugins and press Refresh."
                                .to_owned(),
                        )
                    } else {
                        Some(
                            "No enabled plugin providers. Open Plugins and enable a provider."
                                .to_owned(),
                        )
                    };
                    return (Vec::new(), err);
                }
                let tmdb_id =
                    match tokio::time::timeout(Duration::from_secs(10), resolve_tmdb_id(&request))
                        .await
                    {
                        Ok(Ok(id)) => id,
                        Ok(Err(error)) => return (Vec::new(), Some(error)),
                        Err(_) => return (Vec::new(), Some("TMDB lookup timed out.".to_owned())),
                    };
                crate::logging::info(&format!(
                    "details: plugin TMDB id resolved for {:?} -> {}",
                    request.title, tmdb_id
                ));
                let query = ProviderQuery {
                    tmdb_id,
                    media_type: if request.media_type == "series" {
                        "tv".to_owned()
                    } else {
                        "movie".to_owned()
                    },
                    season: request.season.and_then(|value| u32::try_from(value).ok()),
                    episode: request.episode.and_then(|value| u32::try_from(value).ok()),
                };
                let (streams, timed_out) = plugins.run_query(query).await;
                let err = if streams.is_empty() {
                    let snap = plugins.snapshot();
                    let provider_errors = snap
                        .provider_status
                        .iter()
                        .filter(|(_, status)| status.error && !status.message.trim().is_empty())
                        .map(|(_, status)| status.message.clone())
                        .take(6)
                        .collect::<Vec<_>>();
                    if !provider_errors.is_empty() {
                        Some(provider_errors.join(" | "))
                    } else if timed_out {
                        Some("Plugin provider search timed out.".to_owned())
                    } else {
                        None
                    }
                } else if timed_out {
                    Some(format!("Showing partial results (search still timed out)."))
                } else {
                    None
                };
                (streams, err)
            };
        let direct_future = async {
            match tokio::time::timeout(Duration::from_secs(35), direct_sources.resolve(&request))
                .await
            {
                Ok(streams) => streams,
                Err(_) => Vec::new(),
            }
        };
        let ((plugin_streams, plugin_error), direct_streams) =
            tokio::join!(plugin_future, direct_future);
        if task_host.is_closed() || task_host.external_sources().query_key != query_key {
            return;
        }
        crate::logging::info(&format!(
            "details: external sources ready (plugins={}, direct={}, plugin_error={})",
            plugin_streams.len(),
            direct_streams.len(),
            plugin_error.as_deref().unwrap_or("none")
        ));
        task_host.set_external_sources(ExternalSourceResults {
            query_key,
            loading: false,
            plugin_streams,
            direct_streams,
            error: plugin_error,
        });
        task_host.refresh();
    });
    *host
        .external_source_task
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(task);
}

async fn play_stream(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
    stream_index: usize,
) {
    struct Resolved {
        stream: stremio_core::types::resource::Stream,
        stream_request: ResourceRequest,
        meta_request: Option<ResourceRequest>,
        title: String,
        subtitle: String,
        poster: Option<String>,
        start_at: Option<f64>,
        next_episode_title: Option<String>,
        can_play_next: bool,
        stream_source: String,
        stream_details: String,
    }

    let resolved = core.model().ok().and_then(|model| {
        let details = &model.meta_details;
        let meta = details
            .meta_items
            .iter()
            .find_map(|item| item.content.as_ref().and_then(Loadable::ready));
        let title = meta
            .map(|meta| meta.preview.name.clone())
            .unwrap_or_else(|| "SENZO".to_owned());
        let poster = meta.and_then(|meta| meta.preview.poster.as_ref().map(|url| url.to_string()));
        let subtitle = details
            .selected
            .as_ref()
            .and_then(|selected| selected.stream_path.as_ref())
            .and_then(|path| {
                let meta = meta?;
                let video = meta.videos.iter().find(|video| video.id == path.id)?;
                Some(match &video.series_info {
                    Some(info) => format!("S{}E{} - {}", info.season, info.episode, video.title),
                    None => video.title.clone(),
                })
            })
            .unwrap_or_default();
        let meta_request = details.meta_items.first().map(|item| item.request.clone());
        let mut remaining = stream_index;
        let mut found = None;
        for item in &details.streams {
            let Some(ready) = item.content.as_ref().and_then(Loadable::ready) else {
                continue;
            };
            if remaining < ready.len() {
                found = Some((item, ready[remaining].clone()));
                break;
            }
            remaining -= ready.len();
        }
        let Some((item, stream)) = found else {
            crate::logging::warn(&format!(
                "player: stream index {} out of range (total groups={})",
                stream_index,
                details.streams.len()
            ));
            return None;
        };
        crate::logging::info(&format!(
            "player: resolved addon stream index={} addon={} name={:?} torrent={}",
            stream_index,
            item.request.base.as_str(),
            stream.name,
            matches!(
                stream.source,
                stremio_core::types::resource::StreamSource::Torrent { .. }
            )
        ));
        let start_at = details
            .library_item
            .as_ref()
            .filter(|item| item.state.time_offset > 0)
            .map(|item| item.state.time_offset as f64);
        let next_episode_title =
            model
                .player
                .next_video
                .as_ref()
                .map(|video| match &video.series_info {
                    Some(info) => format!("S{}E{} - {}", info.season, info.episode, video.title),
                    None => video.title.clone(),
                });
        let can_play_next = model.player.next_video.is_some() && model.player.next_stream.is_some();
        let stream_source = item.request.base.as_str().to_owned();
        let stream_details = stream
            .name
            .clone()
            .or_else(|| stream.description.clone())
            .unwrap_or_else(|| "Direct stream".to_owned());
        Some(Resolved {
            stream,
            stream_request: item.request.clone(),
            meta_request,
            title,
            subtitle,
            poster,
            start_at,
            next_episode_title,
            can_play_next,
            stream_source,
            stream_details,
        })
    });
    let Some(resolved) = resolved else {
        host.notice(
            SnapshotTopic::Player,
            "That stream is no longer available. Reload the details page.",
        );
        return;
    };

    let proxy_headers = resolved
        .stream
        .behavior_hints
        .proxy_headers
        .as_ref()
        .map(|headers| {
            headers
                .request
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let needs_server_proxy =
        !proxy_headers.is_empty() || resolved.stream.behavior_hints.not_web_ready;
    let direct_url = if needs_server_proxy {
        None
    } else {
        match &resolved.stream.source {
            StreamSource::Url { url } => Some(url.to_string()),
            StreamSource::YouTube { yt_id } => {
                Some(format!("https://www.youtube.com/watch?v={yt_id}"))
            }
            StreamSource::External { external_url, .. } => external_url
                .as_ref()
                .filter(|url| matches!(url.scheme(), "http" | "https"))
                .map(ToString::to_string),
            _ => None,
        }
    };

    // Register the selected stream with the core player model so library
    // progress, resume positions and watched state are tracked for real.
    dispatch(
        core,
        Some(AppModelField::Player),
        Action::Load(ActionLoad::Player(Box::new(PlayerSelected {
            stream: resolved.stream.clone(),
            stream_request: Some(resolved.stream_request.clone()),
            meta_request: resolved.meta_request.clone(),
            subtitles_path: None,
        }))),
    );

    let next_episode_title = resolved.next_episode_title.clone();
    let can_play_next = resolved.can_play_next;
    let awaiting_streaming_server = direct_url.is_none();
    let is_torrent_source = matches!(
        resolved.stream.source,
        stremio_core::types::resource::StreamSource::Torrent { .. }
    );
    let pending = PendingPlayback {
        url: direct_url.unwrap_or_default(),
        start_at: if is_torrent_source {
            None
        } else {
            resolved.start_at
        },
        title: resolved.title,
        subtitle: resolved.subtitle,
        poster: resolved.poster.clone(),
        headers: proxy_headers,
        core: CoreStreamContext {
            active: true,
            stream: Some(resolved.stream.clone()),
            stream_request: Some(resolved.stream_request.clone()),
            meta_request: resolved.meta_request.clone(),
            subtitles_path: None,
        },
        stream_source: resolved.stream_source.clone(),
        stream_details: resolved.stream_details.clone(),
        awaiting_streaming_server,
    };
    publish_player_snapshot(
        host,
        PlayerSnapshot {
            active: true,
            loading: true,
            title: pending.title.clone(),
            subtitle: pending.subtitle.clone(),
            poster: pending.poster.clone(),
            volume: 1.0,
            speed: 1.0,
            next_episode_title: next_episode_title.clone(),
            can_play_next,
            stream_source: pending.stream_source.clone(),
            stream_details: pending.stream_details.clone(),
            status_message: if pending.awaiting_streaming_server {
                "Resolving stream through streaming server...".to_owned()
            } else {
                String::new()
            },
            ..Default::default()
        },
    );

    if pending.awaiting_streaming_server {
        *host
            .pending_playback
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(pending);
        resolve_pending_streaming_playback(host, core);
        return;
    }

    let has_session = host
        .playback
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some();
    if has_session {
        // Switching streams inside the already-open player: reuse MPV and the
        // existing child surface.
        let session = host.playback.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(session) = session.as_ref() {
            {
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.title = pending.title.clone();
                meta.subtitle = pending.subtitle.clone();
                meta.core = pending.core.clone();
                meta.stream_source = pending.stream_source.clone();
                meta.stream_details = pending.stream_details.clone();
                meta.status_message.clear();
                meta.next_episode_title = next_episode_title.clone();
                meta.can_play_next = can_play_next;
            }
            if pending.core.active {
                restore_core_stream_state(core, &session.controller);
            }
            let _ = session.controller.send(PlaybackCommand::Load {
                url: pending.url.clone(),
                start_at: pending.start_at,
            });
        }
        return;
    }

    let hwnd = *host
        .player_hwnd
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    match hwnd {
        Some(hwnd) => {
            if let Err(error) = start_playback_session(host, core, hwnd, pending.clone()).await {
                logging::error(&format!("player: could not start MPV: {error:#}"));
                host.notice(
                    SnapshotTopic::Player,
                    format!("Playback could not start: {error:#}"),
                );
                publish_player_snapshot(
                    host,
                    PlayerSnapshot {
                        active: true,
                        title: pending.title,
                        subtitle: pending.subtitle,
                        error: Some(format!("{error:#}")),
                        ..Default::default()
                    },
                );
            }
        }
        None => {
            *host
                .pending_playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(pending);
        }
    }
}

fn resolve_pending_streaming_playback(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
) {
    let maybe_pending = host
        .pending_playback
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let Some(pending) = maybe_pending else {
        return;
    };
    if !pending.awaiting_streaming_server || !pending.url.is_empty() {
        return;
    }
    let model = match core.model() {
        Ok(model) => model,
        Err(_) => return,
    };
    let Some(stream_loadable) = model.player.stream.as_ref() else {
        return;
    };
    match stream_loadable {
        Loadable::Ready((stream_urls, _converted)) => {
            if let Some(url) = stream_urls.streaming_url.as_ref().map(ToString::to_string) {
                crate::logging::info(&format!(
                    "player: streaming server resolved url={} title={:?}",
                    url, pending.title
                ));
                drop(model);
                let mut pending = pending;
                pending.url = url;
                pending.awaiting_streaming_server = false;
                *host
                    .pending_playback
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(pending);
                let host2 = Arc::clone(host);
                let core2 = core.clone();
                host.runtime.spawn(async move {
                    start_pending_playback_now(&host2, &core2).await;
                });
            } else {
                crate::logging::warn(&format!(
                    "player: streaming server returned no URL for {:?}",
                    pending.title
                ));
                drop(model);
                *host
                    .pending_playback
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = None;
                publish_player_snapshot(
                    host,
                    PlayerSnapshot {
                        active: true,
                        title: pending.title.clone(),
                        subtitle: pending.subtitle.clone(),
                        error: Some(
                            "The streaming server did not provide a playable URL for this stream."
                                .to_owned(),
                        ),
                        ..Default::default()
                    },
                );
                host.notice(
                    SnapshotTopic::Player,
                    "The streaming server did not provide a playable URL for this stream. Make sure the streaming server is running and configured."
                        .to_owned(),
                );
            }
        }
        Loadable::Err(error) => {
            let message = format!("{error}");
            crate::logging::warn(&format!(
                "player: streaming server resolve error for {:?}: {}",
                pending.title, message
            ));
            drop(model);
            *host
                .pending_playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = None;
            publish_player_snapshot(
                host,
                PlayerSnapshot {
                    active: true,
                    title: pending.title.clone(),
                    subtitle: pending.subtitle.clone(),
                    error: Some(format!(
                        "Streaming server could not resolve this stream: {message}"
                    )),
                    ..Default::default()
                },
            );
            host.notice(
                SnapshotTopic::Player,
                format!("Streaming server could not resolve this stream: {message}"),
            );
        }
        Loadable::Loading => {
            crate::logging::debug(&format!(
                "player: streaming server still resolving {:?}",
                pending.title
            ));
        }
    }
}

async fn start_pending_playback_now(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
) {
    let pending = {
        let guard = host
            .pending_playback
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.clone()
    };
    let Some(pending) = pending else {
        return;
    };
    if pending.awaiting_streaming_server || pending.url.is_empty() {
        return;
    }

    let has_session = host
        .playback
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some();
    if has_session {
        let session_guard = host.playback.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(session) = session_guard.as_ref() {
            {
                let mut meta = session.meta.lock().unwrap_or_else(PoisonError::into_inner);
                meta.title = pending.title.clone();
                meta.subtitle = pending.subtitle.clone();
                meta.core = pending.core.clone();
                meta.stream_source = pending.stream_source.clone();
                meta.stream_details = pending.stream_details.clone();
                meta.status_message.clear();
            }
            if pending.core.active {
                restore_core_stream_state(core, &session.controller);
            }
            let _ = session.controller.send(PlaybackCommand::Load {
                url: pending.url.clone(),
                start_at: pending.start_at,
            });
        }
        drop(session_guard);
        *host
            .pending_playback
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        return;
    }

    let hwnd = *host
        .player_hwnd
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    match hwnd {
        Some(hwnd) => {
            crate::logging::info(&format!(
                "player: starting playback title={:?} url={} headers={}",
                pending.title,
                pending.url,
                pending.headers.len()
            ));
            *host
                .pending_playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = None;
            if let Err(error) = start_playback_session(host, core, hwnd, pending.clone()).await {
                logging::error(&format!("player: could not start MPV: {error:#}"));
                host.notice(
                    SnapshotTopic::Player,
                    format!("Playback could not start: {error:#}"),
                );
                publish_player_snapshot(
                    host,
                    PlayerSnapshot {
                        active: true,
                        title: pending.title,
                        subtitle: pending.subtitle,
                        error: Some(format!("{error:#}")),
                        ..Default::default()
                    },
                );
            }
        }
        None => {
            *host
                .pending_playback
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(pending);
        }
    }
}

async fn start_playback_session(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
    hwnd: isize,
    pending: PendingPlayback,
) -> anyhow::Result<()> {
    let (hardware_decoding, subtitles_size, subtitles_bold, audio_passthrough, _secondary_sub_size) =
        core.model()
            .map(|model| {
                let settings = &model.ctx.profile.settings;
                (
                    settings.hardware_decoding,
                    settings.subtitles_size,
                    settings.subtitles_bold,
                    settings.audio_passthrough,
                    100u8,
                )
            })
            .unwrap_or((true, 100, false, false, 100));
    let app_settings = host.extras().app_settings;
    let config_dir = senzo_storage::paths::get().mpv().to_path_buf();
    let _ = std::fs::create_dir_all(&config_dir);
    let _ = crate::player_features::ensure_shader_layout(&config_dir);

    let mut shader_tracker = crate::player_features::ShaderTracker::from_config_dir(
        &config_dir,
        app_settings.shader_preset,
    );
    let shader_update = shader_tracker
        .set_context_capability(crate::player_features::ShaderContextCapability::Supported);

    let mut meta = PlayerMeta {
        title: pending.title.clone(),
        subtitle: pending.subtitle.clone(),
        poster: pending.poster.clone(),
        core: pending.core.clone(),
        subtitle_scale_percent: u32::from(subtitles_size),
        subtitle_offset_percent: 5.0,
        subtitle_bold: subtitles_bold,
        audio_passthrough,
        hdr_mode: playback_mpv::HdrMode::Auto,
        spatial_audio_requested: app_settings.spatial_audio_mode,
        spatial_audio_applied: playback_mpv::SpatialAudioMode::Disabled,
        spatial_audio_status: String::new(),
        shader_tracker,
        status_message: "Starting playback...".to_owned(),
        next_episode_title: None,
        can_play_next: false,
        stream_source: pending.stream_source.clone(),
        stream_details: pending.stream_details.clone(),
        ..PlayerMeta::default()
    };

    // Resolve next episode title/can_play_next from core for core-backed streams.
    if meta.core.active {
        if let Ok(model) = core.model() {
            meta.next_episode_title =
                model
                    .player
                    .next_video
                    .as_ref()
                    .map(|video| match &video.series_info {
                        Some(info) => {
                            format!("S{}E{} - {}", info.season, info.episode, video.title)
                        }
                        None => video.title.clone(),
                    });
            meta.can_play_next =
                model.player.next_video.is_some() && model.player.next_stream.is_some();
        }
    }

    let meta = Arc::new(Mutex::new(meta));
    let state_slot: Arc<Mutex<PlaybackState>> = Arc::new(Mutex::new(PlaybackState::default()));
    let progress: Arc<Mutex<ProgressTracker>> = Arc::new(Mutex::new(ProgressTracker::default()));
    let sink_host = Arc::clone(host);
    let sink_core = core.clone();
    let sink_meta = Arc::clone(&meta);
    let sink_state = Arc::clone(&state_slot);
    let sink_progress = Arc::clone(&progress);

    let runtime = PlaybackRuntime::start(
        PlayerConfig {
            config_dir: Some(config_dir.clone()),
            hardware_decoding,
            spatial_audio_sofa_path: crate::player_features::resolve_spatial_audio_sofa_path(
                &config_dir,
            ),
            omniphony_config_path: Some(crate::player_features::omniphony_config_path(&config_dir)),
            ytdl_path: None,
            embedded_hwnd: Some(hwnd),
        },
        move |event| {
            handle_playback_event(
                &sink_host,
                &sink_core,
                &sink_meta,
                &sink_state,
                &sink_progress,
                event,
            );
        },
    )
    .context("could not initialize the embedded MPV player")?;

    let controller = runtime.controller();
    let _ = controller.send(PlaybackCommand::SetSubtitleScale(
        f64::from(subtitles_size) / 100.0,
    ));
    let _ = controller.send(PlaybackCommand::SetSubtitlePosition(
        crate::player_features::subtitle_position_from_offset(5.0),
    ));
    let _ = controller.send(PlaybackCommand::SetSubtitleBold(subtitles_bold));
    let _ = controller.send(PlaybackCommand::SetAudioPassthrough(audio_passthrough));
    let _ = controller.send(PlaybackCommand::SetVolume(1.0));
    let _ = controller.send(PlaybackCommand::SetMuted(false));
    let _ = controller.send(PlaybackCommand::SetHdrMode(playback_mpv::HdrMode::Auto));

    // Apply spatial audio preference.
    let spatial = app_settings.spatial_audio_mode;
    let _ = controller.send(PlaybackCommand::SetSpatialAudioMode(spatial));

    // Apply shader preset.
    if let Some(command) = shader_update.command {
        let _ = controller.send(PlaybackCommand::ConfigureVideoShaders {
            request_id: command.request_id,
            paths: command.paths,
        });
    }

    // Restore core stream state (tracks, delays, speed, subtitle size/offset).
    if pending.core.active {
        restore_core_stream_state(core, &controller);
    }

    if pending.headers.is_empty() {
        let _ = controller.send(PlaybackCommand::Load {
            url: pending.url.clone(),
            start_at: pending.start_at,
        });
    } else {
        let _ = controller.send(PlaybackCommand::LoadWithHeaders {
            url: pending.url.clone(),
            start_at: pending.start_at,
            headers: pending.headers.clone(),
        });
    }
    logging::info(&format!(
        "player: started embedded MPV for {:?} ({})",
        pending.title, pending.url
    ));
    let thumbnail = start_thumbnail_session(host, &pending.url, pending.start_at.unwrap_or(0.0));
    *host.playback.lock().unwrap_or_else(PoisonError::into_inner) = Some(PlaybackSession {
        runtime,
        controller,
        meta,
        state: state_slot,
        thumbnail,
    });
    Ok(())
}
fn stop_playback(host: &ServiceHost) {
    *host
        .pending_playback
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    let session = host
        .playback
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(session) = session {
        let _ = session.controller.send(PlaybackCommand::Stop);
        if let Err(error) = session.runtime.shutdown() {
            logging::warn(&format!("player: MPV shutdown failed: {error}"));
        }
        if let Some(core) = host.core() {
            dispatch(
                &core,
                Some(AppModelField::Player),
                Action::Player(ActionPlayer::PausedChanged { paused: true }),
            );
        }
        logging::info("player: playback stopped");
    }
    publish_player_snapshot(host, PlayerSnapshot::default());
}

fn remote_addons_next_page_identity(model: &AppModel) -> Option<PaginationIdentity> {
    model
        .remote_addons
        .selectable
        .next_page
        .as_ref()
        .and_then(|next_page| {
            PaginationIdentity::new(
                PaginationScope::Addons,
                model
                    .remote_addons
                    .selected
                    .as_ref()
                    .map(|selected| &selected.request),
                &next_page.request,
            )
        })
}

/// Normalizes user-entered manifest URLs the same way the Slint client does:
/// bare hosts get `https://` and a `/manifest.json` path, `stremio://` is
/// rewritten to HTTPS, and explicit manifests keep their path.
pub fn parse_manifest_url(raw: &str) -> anyhow::Result<url::Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Enter an add-on manifest URL.");
    }
    let normalized = if trimmed.starts_with("stremio://") {
        trimmed.replacen("stremio://", "https://", 1)
    } else if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let mut url = url::Url::parse(&normalized).context("invalid add-on URL")?;
    if url.scheme() != "https" && url.scheme() != "http" {
        anyhow::bail!("Add-on URLs must use http or https.");
    }
    if url.path().is_empty() || url.path() == "/" {
        url.set_path("/manifest.json");
    }
    Ok(url)
}

async fn install_addon_from_url(
    host: &Arc<ServiceHost>,
    core: &CoreRuntime<DesktopEnv, AppModel>,
    raw: String,
) {
    let result: anyhow::Result<String> = async {
        let url = parse_manifest_url(&raw)?;
        let already_installed = core.model().ok().is_some_and(|model| {
            model.ctx.profile.addons.iter().any(|addon| {
                crate::community_addons::addon_matches(addon.transport_url.as_str(), url.as_str())
            })
        });
        if already_installed {
            anyhow::bail!("This add-on is already installed.");
        }
        let request = http::Request::get(url.as_str())
            .body(())
            .map_err(|error| anyhow::anyhow!("could not create manifest request: {error}"))?;
        let manifest = DesktopEnv::fetch::<(), Manifest>(request)
            .await
            .map_err(|error| anyhow::anyhow!("could not fetch the add-on manifest: {error}"))?;
        if manifest.behavior_hints.configuration_required {
            anyhow::bail!(
                "This add-on requires configuration. Open Configure, complete setup, then install the configured manifest URL."
            );
        }
        let name = manifest.name.clone();
        let descriptor = Descriptor {
            manifest,
            transport_url: url,
            flags: Default::default(),
        };
        dispatch(core, None, Action::Ctx(ActionCtx::InstallAddon(descriptor)));
        Ok(name)
    }
    .await;
    match result {
        Ok(name) => {
            logging::info(&format!("addons: installed {name}"));
            host.notice(SnapshotTopic::Addons, format!("Installed {name}."));
        }
        Err(error) => {
            logging::warn(&format!("addons: install failed: {error:#}"));
            host.notice(
                SnapshotTopic::Addons,
                format!("Add-on install failed: {error:#}"),
            );
        }
    }
}

/// Handle to the SENZO service runtime for adapters that must execute async
/// I/O inside Tokio (for example the GPUI image HTTP client).
pub fn runtime_handle() -> Option<tokio::runtime::Handle> {
    SERVICE_RUNTIME
        .get()
        .map(|runtime| runtime.handle().clone())
}

/// Initializes the SENZO service runtime and core model once for this process.
pub fn start() -> anyhow::Result<BackendHandle> {
    let runtime = Builder::new_multi_thread()
        .enable_all()
        .thread_name("senzo-gpui-services")
        .build()
        .context("failed to create SENZO service runtime")?;
    SERVICE_RUNTIME
        .set(runtime)
        .map_err(|_| anyhow::anyhow!("SENZO service runtime was already initialized"))?;
    let service_runtime = SERVICE_RUNTIME
        .get()
        .expect("service runtime was just installed");
    core_env::install_runtime_handle(service_runtime.handle().clone());
    service_runtime.block_on(initialize_services())
}

fn download_job_view(job: downloads::DownloadJob) -> DownloadJobView {
    let status = match job.state {
        DownloadState::Queued => "Queued",
        DownloadState::Resolving => "Resolving",
        DownloadState::Downloading => "Downloading",
        DownloadState::Paused => "Paused",
        DownloadState::Completed => "Completed",
        DownloadState::Failed => "Failed",
        DownloadState::Cancelled => "Cancelled",
    };
    let progress = job
        .bytes_total
        .filter(|total| *total > 0)
        .map(|total| (job.bytes_downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32)
        .unwrap_or(0.0);
    let active = matches!(
        job.state,
        DownloadState::Queued | DownloadState::Resolving | DownloadState::Downloading
    );
    let retryable = matches!(
        job.state,
        DownloadState::Paused | DownloadState::Failed | DownloadState::Cancelled
    );
    DownloadJobView {
        id: job.id,
        title: job.title,
        filename: job.filename,
        destination: job.destination.to_string_lossy().into_owned(),
        status: if let Some(error) = job.error_code {
            format!("{status} · {error}")
        } else {
            status.to_owned()
        },
        bytes_downloaded: job.bytes_downloaded,
        bytes_total: job.bytes_total,
        bytes_per_second: 0,
        progress,
        can_pause: active,
        can_resume: retryable,
        can_cancel: active || job.state == DownloadState::Paused,
        can_delete: true,
        can_play: job.state == DownloadState::Completed,
    }
}

async fn load_download_snapshot(profile_id: &str) -> DownloadsSnapshot {
    match downloads::list_jobs(profile_id).await {
        Ok(jobs) => DownloadsSnapshot {
            loading: false,
            error: None,
            jobs: jobs.into_iter().map(download_job_view).collect(),
        },
        Err(error) => DownloadsSnapshot {
            loading: false,
            error: Some(format!("Could not load downloads: {error}")),
            jobs: Vec::new(),
        },
    }
}

async fn load_local_library_snapshot(scan: ScanProgress) -> LocalLibrarySnapshot {
    let roots = match local_library::list_roots().await {
        Ok(roots) => roots
            .into_iter()
            .map(|root| LocalRootView {
                id: root.id,
                path: root.path.to_string_lossy().into_owned(),
                enabled: root.enabled,
                recursive: root.recursive,
                last_scan_at: root.last_scan_at,
                last_error: root.last_error,
            })
            .collect(),
        Err(error) => {
            return LocalLibrarySnapshot {
                error: Some(format!("Could not load media folders: {error}")),
                ..Default::default()
            };
        }
    };
    let items = match local_library::list_items().await {
        Ok(items) => items
            .into_iter()
            .map(|item| LocalMediaView {
                id: item.id,
                root_id: item.root_id,
                title: item.title,
                path: item.path.to_string_lossy().into_owned(),
                size_bytes: item.size_bytes,
                media_type: match item.media_type {
                    LocalMediaType::Movie => "Movie",
                    LocalMediaType::Episode => "Episode",
                    LocalMediaType::Unknown => "Media",
                }
                .to_owned(),
                season: item.season,
                episode: item.episode,
                subtitles: item
                    .subtitles
                    .into_iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect(),
            })
            .collect(),
        Err(error) => {
            return LocalLibrarySnapshot {
                error: Some(format!("Could not load local media: {error}")),
                roots,
                ..Default::default()
            };
        }
    };
    LocalLibrarySnapshot {
        loading: !scan.complete && !scan.root_id.is_empty(),
        error: scan.error.clone(),
        roots,
        items,
        scan: LocalScanView {
            root_id: scan.root_id,
            visited: scan.visited,
            matched: scan.matched,
            complete: scan.complete,
            error: scan.error,
        },
    }
}

async fn refresh_download_snapshot(host: &Arc<ServiceHost>) {
    refresh_download_snapshot_with_progress(host, None).await;
}

async fn refresh_download_snapshot_with_progress(
    host: &Arc<ServiceHost>,
    progress: Option<downloads::DownloadProgress>,
) {
    if host.is_closed() {
        return;
    }
    let profile_id = host.extras().active_profile_id;
    let mut snapshot = load_download_snapshot(&profile_id).await;
    if let Some(progress) = progress {
        if let Some(job) = snapshot
            .jobs
            .iter_mut()
            .find(|job| job.id == progress.job_id)
        {
            job.bytes_downloaded = progress.bytes_downloaded;
            job.bytes_total = progress.bytes_total;
            job.bytes_per_second = progress.bytes_per_second;
            if let Some(total) = progress.bytes_total.filter(|total| *total > 0) {
                job.progress =
                    (progress.bytes_downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32;
            }
        }
    }
    if host.is_closed() {
        return;
    }
    host.set_download_snapshot(snapshot);
    host.refresh();
}

async fn refresh_local_library_snapshot(host: &Arc<ServiceHost>, scan: ScanProgress) {
    if host.is_closed() {
        return;
    }
    let snapshot = load_local_library_snapshot(scan).await;
    if host.is_closed() {
        return;
    }
    host.set_local_library_snapshot(snapshot);
    host.refresh();
}

fn project_snapshot(core: &CoreRuntime<DesktopEnv, AppModel>, host: &ServiceHost) -> AppSnapshot {
    let extras = host.extras();
    let mut snapshot = if let Ok(model) = core.model() {
        observe_pagination(&model);
        let view = host.view();
        build_snapshot_full(
            &model,
            &host.profile_name(),
            host.profile_count(),
            &view,
            &extras,
        )
    } else {
        AppSnapshot {
            profile_name: host.profile_name(),
            profile_count: host.profile_count(),
            settings: crate::services::snapshot::SettingsSnapshot {
                app: extras.app_settings.clone(),
                profiles: extras.profiles.clone(),
                active_profile_id: extras.active_profile_id.clone(),
                version: extras.version.clone(),
                ..Default::default()
            },
            player: extras.player.clone(),
            ..Default::default()
        }
    };
    let external = host.external_sources();
    if let Some(details) = snapshot.details.as_mut() {
        let key = details_source_key(
            &details.id,
            &details.media_type,
            details.selected_video_id.as_deref(),
        );
        let fallback_movie_key =
            details_source_key(&details.id, &details.media_type, Some(details.id.as_str()));
        let fallback_none_key = details_source_key(&details.id, &details.media_type, None);
        let same_item_prefix = format!("{}:{}:", details.media_type, details.id);
        let matches = key == external.query_key
            || fallback_movie_key == external.query_key
            || fallback_none_key == external.query_key
            || (external.loading && external.query_key.starts_with(&same_item_prefix));
        if matches {
            details.plugin_streams = external
                .plugin_streams
                .iter()
                .map(|stream| crate::services::snapshot::PluginStreamView {
                    provider_name: stream.provider_name.clone(),
                    name: stream.name.clone(),
                    description: stream.description.clone(),
                    url: stream.url.clone(),
                    info_hash: stream.info_hash.clone(),
                    file_idx: stream.file_idx,
                    format: stream.format.clone(),
                    headers: stream.headers.clone(),
                    subtitles: stream.subtitles.clone(),
                    seeders: stream.seeders,
                })
                .collect();
            details.direct_streams = external
                .direct_streams
                .iter()
                .map(|stream| crate::services::snapshot::DirectStreamView {
                    provider_name: stream.provider_name.clone(),
                    name: stream.title.clone(),
                    url: stream.url.clone(),
                    quality: stream.quality.clone(),
                    language: stream.language.clone(),
                    video_format: stream.video_format.clone(),
                    subtitles: stream.subtitles.clone(),
                    headers: stream
                        .headers
                        .iter()
                        .map(|(key, value)| (key.clone(), value.clone()))
                        .collect(),
                })
                .collect();
            details.external_sources_loading = external.loading;
            details.external_sources_error = external.error.clone();
        }
    }
    let order = host.addon_order();
    let ranks = order
        .iter()
        .enumerate()
        .map(|(index, url)| (url.as_str(), index))
        .collect::<std::collections::HashMap<_, _>>();
    snapshot.addons.installed.sort_by_key(|addon| {
        ranks
            .get(addon.transport_url.as_str())
            .copied()
            .unwrap_or(usize::MAX)
    });
    snapshot.plugins = host.plugins().snapshot();
    snapshot.direct_sources = host.direct_sources().snapshot();
    snapshot.downloads = host.download_snapshot();
    snapshot.local_library = host.local_library_snapshot();
    snapshot
}

async fn snapshot_loop(
    host: Arc<ServiceHost>,
    core: CoreRuntime<DesktopEnv, AppModel>,
    mut events: futures::channel::mpsc::Receiver<RuntimeEvent<DesktopEnv, AppModel>>,
) {
    while events.next().await.is_some() {
        if host.is_closed() {
            break;
        }
        // Coalesce bursts of core events into one projection pass.
        while events.next().now_or_never().flatten().is_some() {
            if host.is_closed() {
                break;
            }
        }
        if host.is_closed() {
            break;
        }
        let mut snapshot = project_snapshot(&core, &host);
        if snapshot.discover.selected_preview_id.is_none()
            && let Some((id, media_type)) = first_discover_item(&core)
        {
            host.set_view(SnapshotView {
                selected_discover_preview: Some((id.clone(), media_type.clone())),
            });
            // The metadata load emits a NewState event; rebuild the projection
            // immediately so the preview selection is visible on this frame.
            dispatch_load_meta_details(&core, &id, &media_type, None);
            snapshot = project_snapshot(&core, &host);
        }
        host.publish(snapshot);
        resolve_pending_streaming_playback(&host, &core);
    }
}

fn start_embedded_stream_server() -> Option<stream_server::ServerHandle> {
    let paths = senzo_storage::paths::get();
    let server_cfg = stream_server::ServerConfig {
        http_addr: std::net::SocketAddr::from(([127, 0, 0, 1], 11470)),
        config_dir: Some(paths.streaming_server().to_path_buf()),
        cache_dir: Some(paths.streaming_server_cache().to_path_buf()),
        print_startup: true,
        init_logging: false,
        ..stream_server::ServerConfig::embedded()
    };
    logging::info("starting embedded streaming server (127.0.0.1:11470)");
    match std::thread::Builder::new()
        .name("senzo-gpui-stream-server".to_owned())
        .spawn(move || stream_server::start(server_cfg))
    {
        Ok(join) => match join.join() {
            Ok(Ok(handle)) => {
                logging::info("embedded streaming server started");
                Some(handle)
            }
            Ok(Err(error)) => {
                logging::warn(&format!(
                    "embedded streaming server unavailable (external server may already be running): {error}"
                ));
                None
            }
            Err(_) => {
                logging::warn("embedded streaming server startup thread panicked");
                None
            }
        },
        Err(error) => {
            logging::warn(&format!(
                "could not spawn embedded streaming server thread: {error}"
            ));
            None
        }
    }
}

async fn initialize_services() -> anyhow::Result<BackendHandle> {
    let paths = senzo_storage::paths::initialize()
        .context("could not initialize the SENZO application data directory")?;
    senzo_storage::db::init_db(paths.database())
        .await
        .context("could not open the existing SENZO local database")?;
    let stream_server = start_embedded_stream_server();

    let credential_store: Arc<dyn credential_store::CredentialStore> =
        Arc::new(credential_store::PlatformCredentialStore::default());
    core_env::install_credential_store(credential_store.clone());
    let downloads = DownloadManager::new(credential_store.clone(), 3);
    let local_library = LocalLibraryManager::default();

    let (profile_id, profile_name, profile_count) = load_active_profile().await?;
    core_env::set_active_profile_scope(profile_id.clone());

    let (core, events) = build_runtime_for_profile().await?;
    let plugins = PluginsService::load(profile_id.clone(), credential_store.clone())
        .await
        .context("could not load the active profile's plugin configuration")?;
    let should_bootstrap_plugins = plugins.snapshot().config.providers.is_empty()
        && !plugins.snapshot().config.repositories.is_empty();
    let addon_order_key = format!("gpui.addon-order.{profile_id}");
    let stored_addon_order = senzo_storage::db::get_setting(&addon_order_key).await?;
    let mut addon_order = stored_addon_order
        .as_deref()
        .and_then(|value| serde_json::from_str::<Vec<String>>(value).ok())
        .unwrap_or_default();
    let installed_addon_urls = core
        .model()
        .map(|model| {
            model
                .ctx
                .profile
                .addons
                .iter()
                .map(|addon| addon.transport_url.to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    addon_order.retain(|url| installed_addon_urls.contains(url));
    for url in installed_addon_urls {
        if !addon_order.contains(&url) {
            addon_order.push(url);
        }
    }
    let direct_sources = DirectSourcesService::load(profile_id.clone())
        .await
        .context("could not load the active profile's Direct Sources configuration")?;
    let extras = SnapshotExtras {
        app_settings: load_app_settings().await,
        profiles: list_profile_views(&profile_id).await,
        active_profile_id: profile_id.clone(),
        player: Default::default(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        addon_directory: Vec::new(),
        addon_directory_loading: false,
        addon_directory_has_next: false,
        addon_directory_error: None,
        addon_directory_page: 1,
        addon_directory_adult_unlocked: false,
    };
    let mut initial_snapshot = match core.model() {
        Ok(model) => build_snapshot_full(
            &model,
            &profile_name,
            profile_count,
            &SnapshotView::default(),
            &extras,
        ),
        Err(_) => AppSnapshot {
            profile_name: profile_name.clone(),
            profile_count,
            ..Default::default()
        },
    };
    initial_snapshot.plugins = plugins.snapshot();
    initial_snapshot.direct_sources = direct_sources.snapshot();
    let download_snapshot = load_download_snapshot(&profile_id).await;
    let scan_progress = local_library.subscribe().borrow().clone();
    let local_snapshot = load_local_library_snapshot(scan_progress).await;
    initial_snapshot.downloads = download_snapshot.clone();
    initial_snapshot.local_library = local_snapshot.clone();
    let bandwidth_limit = extras.app_settings.download_bandwidth_limit_bps;
    downloads.set_bandwidth_limit((bandwidth_limit > 0).then_some(bandwidth_limit));
    if let Err(error) = downloads.resume_profile(&profile_id).await {
        logging::warn(&format!(
            "downloads: could not restore queued transfers: {error}"
        ));
    }
    if let Err(error) = local_library.watch_enabled_roots().await {
        logging::warn(&format!(
            "local library: could not restore folder watchers: {error}"
        ));
    }
    let (snapshot_tx, snapshot_rx) = watch::channel(initial_snapshot.clone());
    let discord = crate::discord::DiscordRpc::new();
    if extras.app_settings.discord_rpc_enabled {
        let _ = discord.connect();
        let _ = discord.set_page_activity("Browsing", "SENZO", None);
    }

    let host = Arc::new(ServiceHost {
        runtime: tokio::runtime::Handle::current(),
        core: Mutex::new(Some(core.clone())),
        shutdown: ShutdownGate {
            hub: EventHub::new(),
            debounce: Arc::new(DebouncedTask::new()),
            snapshot_task: Mutex::new(None),
            closed: AtomicBool::new(false),
        },
        view: Mutex::new(SnapshotView::default()),
        search_generation: AtomicU64::new(0),
        profile_name: Mutex::new(profile_name.clone()),
        profile_count: Mutex::new(profile_count),
        extras: Mutex::new(extras),
        plugins: Mutex::new(plugins.clone()),
        direct_sources: Mutex::new(direct_sources.clone()),
        downloads: downloads.clone(),
        credentials: credential_store.clone(),
        local_library: local_library.clone(),
        download_snapshot: Mutex::new(download_snapshot),
        local_library_snapshot: Mutex::new(local_snapshot),
        external_sources: Mutex::new(ExternalSourceResults::default()),
        external_source_task: Mutex::new(None),
        addon_order: Mutex::new(addon_order),
        snapshot_tx,
        last_snapshot: Mutex::new(initial_snapshot),
        playback: Mutex::new(None),
        pending_playback: Mutex::new(None),
        player_hwnd: Mutex::new(None),
        omniphony_unavailable: AtomicBool::new(false),
        discord,
        stream_server: Mutex::new(stream_server),
        addons_adult_unlocked: AtomicBool::new(false),
    });

    let task = tokio::spawn(snapshot_loop(Arc::clone(&host), core.clone(), events));
    *host
        .shutdown
        .snapshot_task
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(task);

    if should_bootstrap_plugins {
        let bootstrap_host = Arc::clone(&host);
        tokio::spawn(async move {
            let service = bootstrap_host.plugins();
            if let Err(error) = service.refresh_all().await {
                crate::logging::warn(&format!(
                    "plugins: initial repository refresh failed: {error}"
                ));
            }
            bootstrap_host.refresh();
        });
    }

    let mut download_progress = downloads.subscribe();
    let download_host = Arc::clone(&host);
    tokio::spawn(async move {
        while download_progress.changed().await.is_ok() {
            let progress = download_progress.borrow().clone();
            refresh_download_snapshot_with_progress(&download_host, progress).await;
        }
    });
    let mut scan_progress = local_library.subscribe();
    let local_host = Arc::clone(&host);
    tokio::spawn(async move {
        while scan_progress.changed().await.is_ok() {
            let progress = { scan_progress.borrow().clone() };
            refresh_local_library_snapshot(&local_host, progress).await;
        }
    });

    // Reconcile enabled roots on startup so removed files and newly added media
    // are reflected without requiring the user to press Scan manually.
    let startup_scan_manager = local_library.clone();
    let startup_scan_host = Arc::clone(&host);
    tokio::spawn(async move {
        match local_library::list_roots().await {
            Ok(roots) => {
                for root in roots.into_iter().filter(|root| root.enabled) {
                    if let Err(error) = startup_scan_manager.scan(root).await {
                        logging::warn(&format!("local library: startup scan failed: {error}"));
                    }
                    if startup_scan_host.is_closed() {
                        return;
                    }
                }
            }
            Err(error) => logging::warn(&format!(
                "local library: could not enumerate startup roots: {error}"
            )),
        }
        let progress = startup_scan_manager.subscribe().borrow().clone();
        refresh_local_library_snapshot(&startup_scan_host, progress).await;
    });

    let (addon_count, library_count) = core
        .model()
        .map(|model| {
            (
                model.ctx.profile.addons.len(),
                model.ctx.library.items.len(),
            )
        })
        .unwrap_or((0, 0));
    logging::info(&format!(
        "services: core runtime ready (profile={profile_name:?}, profiles={profile_count}, addons={addon_count}, library={library_count})"
    ));

    dispatch_initial_loads(&core);
    Ok(BackendHandle {
        host,
        snapshots: snapshot_rx,
    })
}

/// Hydrates the Stremio core buckets for the active profile scope and builds
/// the shared `AppModel` + `Runtime`. Shared by startup and profile switching.
async fn build_runtime_for_profile() -> anyhow::Result<(
    CoreRuntime<DesktopEnv, AppModel>,
    futures::channel::mpsc::Receiver<RuntimeEvent<DesktopEnv, AppModel>>,
)> {
    let StartupStorage {
        mut profile,
        library,
        streams_bucket,
        server_urls,
        notifications,
        search_history,
        dismissed_events,
    } = load_startup_storage().await;

    // SENZO has no accounts: every install is a local profile. Clear any
    // legacy Stremio auth key so the core never attempts a remote login while
    // keeping add-ons, library and settings intact.
    if profile.auth.is_some() || profile.addons_locked {
        profile.auth = None;
        profile.addons_locked = false;
        if let Err(error) = DesktopEnv::set_storage(PROFILE_STORAGE_KEY, Some(&profile)).await {
            logging::warn(&format!(
                "could not clear legacy Stremio session from the local profile: {error}"
            ));
        }
    }

    let (continue_watching_preview, continue_watching_preview_effects) =
        ContinueWatchingPreview::new(&library, &notifications);
    let (discover, discover_effects) = CatalogWithFilters::<MetaItemPreview>::new(&profile);
    let (library_model, library_effects) =
        LibraryWithFilters::<NotRemovedFilter>::new(&library, &notifications);
    let (continue_watching, continue_watching_effects) =
        LibraryWithFilters::<ContinueWatchingFilter>::new(&library, &notifications);
    let (remote_addons, remote_addons_effects) = CatalogWithFilters::<Descriptor>::new(&profile);
    let (installed_addons, installed_addons_effects) = InstalledAddonsWithFilters::new(&profile);
    let (streaming_server, streaming_server_effects) = StreamingServer::new::<DesktopEnv>(&profile);
    let (local_search, local_search_effects) = LocalSearch::new::<DesktopEnv>();

    let model = AppModel {
        ctx: Ctx::new(
            profile,
            library,
            streams_bucket,
            server_urls,
            notifications,
            search_history,
            dismissed_events,
        ),
        continue_watching_preview,
        board: CatalogsWithExtra::default(),
        discover,
        library: library_model,
        continue_watching,
        search: CatalogsWithExtra::default(),
        local_search,
        calendar: Calendar::default(),
        meta_details: Default::default(),
        player: Player {
            collect_seek_logs: true,
            ..Default::default()
        },
        remote_addons,
        installed_addons,
        addon_details: Default::default(),
        streaming_server,
    };

    let mut all_effects = Vec::new();
    all_effects.extend(continue_watching_preview_effects);
    all_effects.extend(discover_effects);
    all_effects.extend(library_effects);
    all_effects.extend(continue_watching_effects);
    all_effects.extend(remote_addons_effects);
    all_effects.extend(installed_addons_effects);
    all_effects.extend(streaming_server_effects);
    all_effects.extend(local_search_effects);

    Ok(CoreRuntime::<DesktopEnv, AppModel>::new(
        model,
        all_effects,
        1000,
    ))
}

async fn switch_profile(
    host: &Arc<ServiceHost>,
    profile_id: &str,
    pin: Option<&str>,
) -> anyhow::Result<()> {
    let rows = load_profile_rows().await?;
    let Some(profile) = rows.iter().find(|row| row.id == profile_id).cloned() else {
        anyhow::bail!("profile no longer exists");
    };
    if host.profile_name() == profile.name && host.extras().active_profile_id == profile_id {
        return Ok(());
    }
    let pin_hash = load_profile_pin_hash(profile_id).await?;
    if let Some(hash) = pin_hash {
        let Some(pin) = pin.filter(|value| !value.is_empty()) else {
            anyhow::bail!("PIN_REQUIRED");
        };
        if !verify_profile_pin(pin, &hash) {
            anyhow::bail!("Incorrect profile PIN.");
        }
    }

    {
        let connection = senzo_storage::db::get_conn()
            .await
            .context("could not acquire the SENZO database connection")?;
        connection
            .execute(
                "INSERT INTO app_state (key, value) VALUES ('active_profile_id', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                (profile.id.clone(),),
            )
            .await
            .context("could not persist the active profile")?;
    }
    core_env::set_active_profile_scope(profile.id.clone());

    let previous_profile = host.extras().active_profile_id;
    if let Err(error) = host.downloads.pause_profile(&previous_profile).await {
        logging::warn(&format!(
            "downloads: could not pause previous profile: {error}"
        ));
    }
    let (core, events) = build_runtime_for_profile().await?;
    let plugins = PluginsService::load(profile.id.clone(), host.credentials.clone())
        .await
        .context("could not load the selected profile's plugin configuration")?;
    let should_bootstrap_plugins = plugins.snapshot().config.providers.is_empty()
        && !plugins.snapshot().config.repositories.is_empty();
    let addon_order_key = format!("gpui.addon-order.{}", profile.id);
    let stored_addon_order = senzo_storage::db::get_setting(&addon_order_key).await?;
    let mut addon_order = stored_addon_order
        .as_deref()
        .and_then(|value| serde_json::from_str::<Vec<String>>(value).ok())
        .unwrap_or_default();
    let installed_addon_urls = core
        .model()
        .map(|model| {
            model
                .ctx
                .profile
                .addons
                .iter()
                .map(|addon| addon.transport_url.to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    addon_order.retain(|url| installed_addon_urls.contains(url));
    for url in installed_addon_urls {
        if !addon_order.contains(&url) {
            addon_order.push(url);
        }
    }
    let direct_sources = DirectSourcesService::load(profile.id.clone())
        .await
        .context("could not load the selected profile's Direct Sources configuration")?;

    // Stop projecting and resolving the previous profile before swapping its services.
    if let Some(task) = host
        .external_source_task
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        task.abort();
    }
    host.set_external_sources(ExternalSourceResults::default());
    host.set_addon_order(addon_order);
    if let Some(task) = host
        .shutdown
        .snapshot_task
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        task.abort();
    }
    *host.core.lock().unwrap_or_else(PoisonError::into_inner) = Some(core.clone());
    *host.plugins.lock().unwrap_or_else(PoisonError::into_inner) = plugins.clone();
    *host
        .direct_sources
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = direct_sources.clone();
    if should_bootstrap_plugins {
        let bootstrap_host = Arc::clone(host);
        tokio::spawn(async move {
            let service = bootstrap_host.plugins();
            if let Err(error) = service.refresh_all().await {
                crate::logging::warn(&format!(
                    "plugins: initial repository refresh failed: {error}"
                ));
            }
            bootstrap_host.refresh();
        });
    }
    if let Err(error) = host.downloads.resume_profile(&profile.id).await {
        logging::warn(&format!(
            "downloads: could not resume selected profile: {error}"
        ));
    }
    *host
        .profile_name
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = profile.name.clone();
    *host
        .profile_count
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = rows.len();
    host.set_view(SnapshotView::default());
    host.update_extras(|extras| {
        extras.active_profile_id = profile.id.clone();
        extras.profiles = profile_views(&rows, &profile.id);
        extras.player = Default::default();
    });
    refresh_download_snapshot(host).await;
    let local_manager = host.local_library.clone();
    if let Err(error) = local_manager.watch_enabled_roots().await {
        logging::warn(&format!(
            "local library: could not restore the selected profile's folder watchers: {error}"
        ));
    }
    let roots = match local_library::list_roots().await {
        Ok(roots) => roots,
        Err(error) => {
            logging::warn(&format!(
                "local library: could not enumerate the selected profile's folders: {error}"
            ));
            Vec::new()
        }
    };
    // Rescan the newly selected profile in the background. Root records are
    // captured while that profile is active, so a rapid subsequent profile
    // switch cannot redirect this scan into a different profile's index.
    let scan_manager = local_manager.clone();
    let scan_host = Arc::clone(host);
    tokio::spawn(async move {
        for root in roots.into_iter().filter(|root| root.enabled) {
            if let Err(error) = scan_manager.scan(root).await {
                logging::warn(&format!(
                    "local library: profile-switch scan failed: {error}"
                ));
            }
            if scan_host.is_closed() {
                return;
            }
        }
        let progress = scan_manager.subscribe().borrow().clone();
        refresh_local_library_snapshot(&scan_host, progress).await;
    });
    let progress = local_manager.subscribe().borrow().clone();
    refresh_local_library_snapshot(host, progress).await;
    for scope in [
        PaginationScope::Discover,
        PaginationScope::Library,
        PaginationScope::Board,
        PaginationScope::Search,
        PaginationScope::Addons,
    ] {
        gate().reset(scope);
    }
    let snapshot = project_snapshot(&core, host);
    host.publish(snapshot);
    let task = tokio::spawn(snapshot_loop(Arc::clone(host), core.clone(), events));
    *host
        .shutdown
        .snapshot_task
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(task);
    dispatch_initial_loads(&core);
    logging::info(&format!(
        "services: switched to profile {:?} ({})",
        profile.name, profile.id
    ));
    Ok(())
}

#[derive(Clone)]
struct ProfileRow {
    id: String,
    name: String,
    role: String,
    has_pin: bool,
}

fn profile_views(rows: &[ProfileRow], active_id: &str) -> Vec<ProfileView> {
    rows.iter()
        .map(|row| ProfileView {
            id: row.id.clone(),
            name: row.name.clone(),
            role: row.role.clone(),
            has_pin: row.has_pin,
            active: row.id == active_id,
        })
        .collect()
}

async fn export_secret_entries(
    host: &ServiceHost,
) -> anyhow::Result<Vec<crate::backup::SecretExportEntry>> {
    let mut entries = Vec::new();
    let rows = load_profile_rows().await.unwrap_or_default();
    for profile in rows {
        let reference = match credential_store::CredentialRef::stremio_auth(&profile.id) {
            Ok(reference) => reference,
            Err(_) => continue,
        };
        match host.credentials.get(&reference).await {
            Ok(value) => entries.push(crate::backup::SecretExportEntry {
                credential_ref: reference.expose_id().to_owned(),
                kind: credential_store::SecretKind::StremioAuth,
                value: value.into_bytes(),
            }),
            Err(credential_store::CredentialError::Missing) => {}
            Err(error) => {
                logging::warn(&format!(
                    "backup: could not export credential {}: {error}",
                    reference.expose_id()
                ));
            }
        }
    }
    Ok(entries)
}

async fn import_secret_entries(
    host: &ServiceHost,
    entries: Vec<crate::backup::SecretExportEntry>,
) -> anyhow::Result<()> {
    for entry in entries {
        let reference = credential_store::CredentialRef::new(entry.credential_ref)
            .map_err(|error| anyhow::anyhow!("invalid credential reference in backup: {error}"))?;
        host.credentials
            .put(
                &reference,
                entry.kind,
                credential_store::SecretValue::new(entry.value),
            )
            .await
            .map_err(|error| anyhow::anyhow!("could not restore credential: {error}"))?;
    }
    Ok(())
}

async fn active_profile_role(host: &ServiceHost) -> String {
    let active = host.extras().active_profile_id.clone();
    match load_profile_rows().await {
        Ok(rows) => rows
            .into_iter()
            .find(|row| row.id == active)
            .map(|row| row.role)
            .unwrap_or_else(|| "standard".to_owned()),
        Err(_) => "standard".to_owned(),
    }
}

async fn ensure_not_kids(host: &ServiceHost, action: &str) -> anyhow::Result<()> {
    if active_profile_role(host).await == "kids" {
        anyhow::bail!("Kids profiles cannot {action}.");
    }
    Ok(())
}

async fn load_profile_rows() -> anyhow::Result<Vec<ProfileRow>> {
    let connection = senzo_storage::db::get_conn()
        .await
        .context("could not acquire the SENZO database connection")?;
    let mut rows = connection
        .query(
            "SELECT id, name, role, pin_hash FROM local_profiles ORDER BY created_at, id",
            (),
        )
        .await
        .context("could not read local profiles")?;
    let mut profiles = Vec::new();
    while let Some(row) = rows.next().await? {
        let pin_hash: Option<String> = row.get(3)?;
        profiles.push(ProfileRow {
            id: row.get(0)?,
            name: row.get(1)?,
            role: row.get(2)?,
            has_pin: pin_hash.is_some_and(|hash| !hash.is_empty()),
        });
    }
    Ok(profiles)
}

async fn list_profile_views(active_id: &str) -> Vec<ProfileView> {
    match load_profile_rows().await {
        Ok(rows) => profile_views(&rows, active_id),
        Err(error) => {
            logging::warn(&format!("could not list local profiles: {error:#}"));
            Vec::new()
        }
    }
}

async fn refresh_profiles(host: &Arc<ServiceHost>) {
    let active_id = host.extras().active_profile_id;
    let views = list_profile_views(&active_id).await;
    host.update_extras(|extras| {
        extras.profiles = views;
    });
    host.refresh();
}

async fn create_profile(name: &str, role: &str) -> anyhow::Result<ProfileRow> {
    let name = name.trim();
    if name.is_empty() {
        anyhow::bail!("profile name cannot be empty");
    }
    if name.chars().count() > 40 {
        anyhow::bail!("profile name is too long (max 40 characters)");
    }
    let role = match role {
        "kids" => "kids",
        "standard" | "owner" => "standard",
        _ => "standard",
    };
    let now = chrono::Utc::now().timestamp_millis();
    let id = format!("profile-{now:x}-{:x}", std::process::id());
    let connection = senzo_storage::db::get_conn()
        .await
        .context("could not acquire the SENZO database connection")?;
    connection
        .execute(
            "INSERT INTO local_profiles (id, name, avatar, role, pin_hash, created_at, updated_at)
             VALUES (?1, ?2, NULL, ?3, NULL, ?4, ?4)",
            (id.clone(), name.to_owned(), role.to_owned(), now),
        )
        .await
        .context("could not create the local profile")?;
    Ok(ProfileRow {
        id,
        name: name.to_owned(),
        role: role.to_owned(),
        has_pin: false,
    })
}

async fn delete_profile(host: &Arc<ServiceHost>, profile_id: &str) -> anyhow::Result<String> {
    let rows = load_profile_rows().await?;
    let Some(row) = rows.iter().find(|row| row.id == profile_id) else {
        anyhow::bail!("profile no longer exists");
    };
    if row.role == "owner" {
        anyhow::bail!("the owner profile cannot be deleted");
    }
    if host.extras().active_profile_id == profile_id {
        anyhow::bail!("switch to another profile before deleting this one");
    }
    let connection = senzo_storage::db::get_conn()
        .await
        .context("could not acquire the SENZO database connection")?;
    connection
        .execute(
            "DELETE FROM local_profiles WHERE id = ?1",
            (profile_id.to_owned(),),
        )
        .await
        .context("could not delete the local profile")?;
    Ok(row.name.clone())
}

async fn load_profile_pin_hash(profile_id: &str) -> anyhow::Result<Option<String>> {
    let connection = senzo_storage::db::get_conn()
        .await
        .context("could not acquire the SENZO database connection")?;
    let mut rows = connection
        .query(
            "SELECT pin_hash FROM local_profiles WHERE id = ?1 LIMIT 1",
            (profile_id.to_owned(),),
        )
        .await
        .context("could not read profile PIN state")?;
    let Some(row) = rows
        .next()
        .await
        .context("could not read profile PIN row")?
    else {
        return Ok(None);
    };
    let hash = row
        .get::<String>(0)
        .ok()
        .filter(|value| !value.trim().is_empty());
    Ok(hash)
}

fn hash_profile_pin(pin: &str) -> anyhow::Result<String> {
    use argon2::PasswordHasher as _;
    let trimmed = pin.trim();
    if trimmed.len() < 4 || trimmed.len() > 12 || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        anyhow::bail!("PIN must be 4-12 digits.");
    }
    let salt =
        argon2::password_hash::SaltString::generate(&mut argon2::password_hash::rand_core::OsRng);
    let hash = argon2::Argon2::default()
        .hash_password(trimmed.as_bytes(), &salt)
        .map_err(|error| anyhow::anyhow!("could not hash profile PIN: {error}"))?
        .to_string();
    Ok(hash)
}

fn verify_profile_pin(pin: &str, stored: &str) -> bool {
    let Ok(parsed) = argon2::PasswordHash::new(stored) else {
        return false;
    };
    argon2::PasswordVerifier::verify_password(
        &argon2::Argon2::default(),
        pin.trim().as_bytes(),
        &parsed,
    )
    .is_ok()
}

async fn authorize_owner_pin(pin: &str) -> anyhow::Result<()> {
    let trimmed = pin.trim();
    if trimmed.len() < 4 || trimmed.len() > 12 || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        anyhow::bail!("PIN must be 4-12 digits.");
    }
    let connection = senzo_storage::db::get_conn()
        .await
        .context("could not acquire the SENZO database connection")?;
    let mut rows = connection
        .query(
            "SELECT id, pin_hash FROM local_profiles WHERE role = 'owner' ORDER BY created_at, id",
            (),
        )
        .await
        .context("could not load owner profiles")?;
    let mut owners: Vec<(String, Option<String>)> = Vec::new();
    while let Some(row) = rows
        .next()
        .await
        .context("could not read owner profile row")?
    {
        let id: String = row.get(0).context("owner id is invalid")?;
        let pin_hash: Option<String> = row.get(1).ok();
        owners.push((id, pin_hash));
    }
    if owners.is_empty() {
        anyhow::bail!("No owner profile is available.");
    }

    let protected: Vec<(String, String)> = owners
        .iter()
        .filter_map(|(id, hash)| hash.as_ref().map(|hash| (id.clone(), hash.clone())))
        .collect();
    if protected.is_empty() {
        let owner_id = owners[0].0.clone();
        set_profile_pin(&owner_id, trimmed).await?;
        return Ok(());
    }

    if protected
        .iter()
        .any(|(_, hash)| verify_profile_pin(trimmed, hash))
    {
        return Ok(());
    }

    anyhow::bail!("Incorrect owner PIN.");
}

async fn set_profile_pin(profile_id: &str, pin: &str) -> anyhow::Result<()> {
    let hash = hash_profile_pin(pin)?;
    let now = chrono::Utc::now().timestamp_millis();
    let connection = senzo_storage::db::get_conn()
        .await
        .context("could not acquire the SENZO database connection")?;
    connection
        .execute(
            "UPDATE local_profiles SET pin_hash = ?1, updated_at = ?2 WHERE id = ?3",
            (hash, now, profile_id.to_owned()),
        )
        .await
        .context("could not store profile PIN")?;
    Ok(())
}

async fn clear_profile_pin(profile_id: &str, pin: &str) -> anyhow::Result<()> {
    let Some(existing) = load_profile_pin_hash(profile_id).await? else {
        return Ok(());
    };
    if !verify_profile_pin(pin, &existing) {
        anyhow::bail!("Incorrect profile PIN.");
    }
    let now = chrono::Utc::now().timestamp_millis();
    let connection = senzo_storage::db::get_conn()
        .await
        .context("could not acquire the SENZO database connection")?;
    connection
        .execute(
            "UPDATE local_profiles SET pin_hash = NULL, updated_at = ?1 WHERE id = ?2",
            (now, profile_id.to_owned()),
        )
        .await
        .context("could not clear profile PIN")?;
    Ok(())
}

async fn load_app_settings() -> AppSettingsView {
    let living_room_mode = senzo_storage::db::get_setting(SETTING_LIVING_ROOM)
        .await
        .ok()
        .flatten()
        .is_some_and(|value| value == "1" || value == "true");
    let stored_bandwidth = senzo_storage::db::get_setting(SETTING_DOWNLOAD_BANDWIDTH)
        .await
        .ok()
        .flatten();
    let shader_preset = senzo_storage::db::get_setting(player_features::SETTING_SHADER_PRESET)
        .await
        .ok()
        .flatten()
        .as_deref()
        .map(player_features::preset_from_stored)
        .unwrap_or_default();
    let spatial_audio_mode =
        senzo_storage::db::get_setting(player_features::SETTING_SPATIAL_AUDIO_MODE)
            .await
            .ok()
            .flatten()
            .as_deref()
            .and_then(player_features::parse_spatial_audio_mode)
            .unwrap_or_default();
    let shortcut_palette = senzo_storage::db::get_setting(SETTING_SHORTCUT_PALETTE)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "ctrl+k".to_owned());
    let shortcut_fullscreen = senzo_storage::db::get_setting(SETTING_SHORTCUT_FULLSCREEN)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "f".to_owned());
    let shortcut_mute = senzo_storage::db::get_setting(SETTING_SHORTCUT_MUTE)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "m".to_owned());
    let shortcut_play_pause = senzo_storage::db::get_setting(SETTING_SHORTCUT_PLAY_PAUSE)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "space".to_owned());
    let discord_rpc_enabled = senzo_storage::db::get_setting(SETTING_DISCORD_RPC)
        .await
        .ok()
        .flatten()
        .is_some_and(|value| value == "1" || value == "true");
    AppSettingsView {
        living_room_mode,
        download_bandwidth_limit_bps: parse_download_bandwidth_limit(stored_bandwidth.as_deref()),
        shader_preset,
        spatial_audio_mode,
        shortcut_palette,
        shortcut_fullscreen,
        shortcut_mute,
        shortcut_play_pause,
        discord_rpc_enabled,
    }
}

fn dispatch_initial_loads(core: &CoreRuntime<DesktopEnv, AppModel>) {
    dispatch(
        core,
        Some(AppModelField::Discover),
        Action::Load(ActionLoad::CatalogWithFilters(None)),
    );
    dispatch(
        core,
        Some(AppModelField::Board),
        Action::Load(ActionLoad::CatalogsWithExtra(CatalogsWithExtraSelected {
            r#type: None,
            extra: vec![],
        })),
    );
    // Load the catalogs created by the previous action. Only the first four
    // shelves are requested up front; Home requests further ranges lazily.
    dispatch(
        core,
        Some(AppModelField::Board),
        Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(
            0..BOARD_PRELOAD_ROWS - 1,
        )),
    );
    dispatch(
        core,
        Some(AppModelField::LocalSearch),
        Action::Load(ActionLoad::LocalSearch),
    );
    dispatch(
        core,
        Some(AppModelField::Library),
        Action::Load(ActionLoad::LibraryWithFilters(LibrarySelected {
            request: LibraryRequest {
                r#type: None,
                sort: Sort::LastWatched,
                page: Default::default(),
            },
        })),
    );
    dispatch(
        core,
        Some(AppModelField::InstalledAddons),
        Action::Load(ActionLoad::InstalledAddonsWithFilters(InstalledSelected {
            request: InstalledAddonsRequest { r#type: None },
        })),
    );
    dispatch(
        core,
        Some(AppModelField::RemoteAddons),
        Action::Load(ActionLoad::CatalogWithFilters(None)),
    );
}

async fn load_active_profile() -> anyhow::Result<(String, String, usize)> {
    let connection = senzo_storage::db::get_conn()
        .await
        .context("could not acquire the SENZO database connection")?;
    let mut active_rows = connection
        .query(
            "SELECT p.id, p.name
             FROM local_profiles p
             INNER JOIN app_state s ON s.value = p.id
             WHERE s.key = 'active_profile_id'
             LIMIT 1",
            (),
        )
        .await
        .context("could not read the active local profile")?;
    let active = match active_rows.next().await? {
        Some(row) => Some((row.get::<String>(0)?, row.get::<String>(1)?)),
        None => None,
    };
    drop(active_rows);

    let (profile_id, profile_name) = match active {
        Some(found) => found,
        None => {
            let mut fallback_rows = connection
                .query(
                    "SELECT id, name FROM local_profiles ORDER BY created_at, id LIMIT 1",
                    (),
                )
                .await
                .context("could not read local profiles")?;
            let fallback = match fallback_rows.next().await? {
                Some(row) => Some((row.get::<String>(0)?, row.get::<String>(1)?)),
                None => None,
            };
            drop(fallback_rows);
            fallback.unwrap_or_else(|| ("default".to_owned(), "Local Profile".to_owned()))
        }
    };

    let mut count_rows = connection
        .query("SELECT COUNT(*) FROM local_profiles", ())
        .await
        .context("could not count local profiles")?;
    let profile_count = match count_rows.next().await? {
        Some(row) => row.get::<i64>(0)?.max(0) as usize,
        None => 0,
    };
    drop(count_rows);
    Ok((profile_id, profile_name, profile_count))
}

struct StartupStorage {
    profile: Profile,
    library: LibraryBucket,
    streams_bucket: StreamsBucket,
    server_urls: ServerUrlsBucket,
    notifications: NotificationsBucket,
    search_history: SearchHistoryBucket,
    dismissed_events: DismissedEventsBucket,
}

async fn load_startup_storage() -> StartupStorage {
    let profile = storage_value(
        PROFILE_STORAGE_KEY,
        DesktopEnv::get_storage::<Profile>(PROFILE_STORAGE_KEY).await,
    )
    .unwrap_or_default();

    let mut library = LibraryBucket::new(profile.uid(), vec![]);
    if let Some(recent_bucket) = storage_value(
        LIBRARY_RECENT_STORAGE_KEY,
        DesktopEnv::get_storage::<LibraryBucket>(LIBRARY_RECENT_STORAGE_KEY).await,
    ) {
        library.merge_bucket(recent_bucket);
    }
    if let Some(other_bucket) = storage_value(
        LIBRARY_STORAGE_KEY,
        DesktopEnv::get_storage::<LibraryBucket>(LIBRARY_STORAGE_KEY).await,
    ) {
        library.merge_bucket(other_bucket);
    }

    let streams_bucket = storage_value(
        STREAMS_STORAGE_KEY,
        DesktopEnv::get_storage::<StreamsBucket>(STREAMS_STORAGE_KEY).await,
    )
    .unwrap_or_else(|| StreamsBucket::new(profile.uid()));

    let mut server_urls = storage_value(
        STREAMING_SERVER_URLS_STORAGE_KEY,
        DesktopEnv::get_storage::<ServerUrlsBucket>(STREAMING_SERVER_URLS_STORAGE_KEY).await,
    );
    if server_urls.is_none() {
        server_urls = storage_value(
            "server_urls",
            DesktopEnv::get_storage::<ServerUrlsBucket>("server_urls").await,
        );
    }
    let server_urls =
        server_urls.unwrap_or_else(|| ServerUrlsBucket::new::<DesktopEnv>(profile.uid()));

    let notifications = storage_value(
        NOTIFICATIONS_STORAGE_KEY,
        DesktopEnv::get_storage::<NotificationsBucket>(NOTIFICATIONS_STORAGE_KEY).await,
    )
    .unwrap_or_else(|| NotificationsBucket::new::<DesktopEnv>(profile.uid(), vec![]));

    let search_history = storage_value(
        SEARCH_HISTORY_STORAGE_KEY,
        DesktopEnv::get_storage::<SearchHistoryBucket>(SEARCH_HISTORY_STORAGE_KEY).await,
    )
    .unwrap_or_else(|| SearchHistoryBucket::new(profile.uid()));

    let dismissed_events = storage_value(
        DISMISSED_EVENTS_STORAGE_KEY,
        DesktopEnv::get_storage::<DismissedEventsBucket>(DISMISSED_EVENTS_STORAGE_KEY).await,
    )
    .unwrap_or_else(|| DismissedEventsBucket::new(profile.uid()));

    StartupStorage {
        profile,
        library,
        streams_bucket,
        server_urls,
        notifications,
        search_history,
        dismissed_events,
    }
}

fn storage_value<T>(
    key: &str,
    result: Result<Option<T>, stremio_core::runtime::EnvError>,
) -> Option<T> {
    match result {
        Ok(value) => value,
        Err(error) => {
            logging::warn(&format!(
                "startup storage bucket '{key}' could not be read: {error}"
            ));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_input_classifies_deep_links_without_faking_search() {
        assert_eq!(classify_search_input("   "), SearchInput::Empty);
        assert_eq!(
            classify_search_input("  magnet:?xt=urn:btih:abc  "),
            SearchInput::DeepLink("magnet:?xt=urn:btih:abc".to_owned())
        );
        assert_eq!(
            classify_search_input("stremio://detail/movie/tt1"),
            SearchInput::DeepLink("stremio://detail/movie/tt1".to_owned())
        );
        assert_eq!(
            classify_search_input("https://example.com/video.torrent"),
            SearchInput::DeepLink("https://example.com/video.torrent".to_owned())
        );
        assert_eq!(
            classify_search_input("  the matrix "),
            SearchInput::Query("the matrix".to_owned())
        );
    }

    #[test]
    fn download_bandwidth_limit_parses_stored_setting_safely() {
        assert_eq!(parse_download_bandwidth_limit(None), 0);
        assert_eq!(parse_download_bandwidth_limit(Some("")), 0);
        assert_eq!(parse_download_bandwidth_limit(Some("not-a-number")), 0);
        assert_eq!(parse_download_bandwidth_limit(Some(" 5242880 ")), 5_242_880);
        assert_eq!(parse_download_bandwidth_limit(Some("0")), 0);
    }

    #[test]
    fn details_selection_builds_stream_path_only_for_explicit_video() {
        let meta_path = ResourcePath {
            resource: "meta".to_owned(),
            r#type: "series".to_owned(),
            id: "tt1".to_owned(),
            extra: vec![],
        };
        let metadata_only = details_selection(meta_path.clone(), None);
        assert!(metadata_only.stream_path.is_none());
        assert!(metadata_only.guess_stream);
        let empty = details_selection(meta_path.clone(), Some(String::new()));
        assert!(empty.stream_path.is_none());

        let episode = details_selection(meta_path, Some("tt1:1:2".to_owned()));
        let stream_path = episode.stream_path.expect("stream path");
        assert_eq!(stream_path.resource, "stream");
        assert_eq!(stream_path.id, "tt1:1:2");
        assert_eq!(stream_path.r#type, "series");
        assert!(episode.guess_stream);
    }

    #[tokio::test]
    async fn shutdown_gate_is_idempotent_and_cancels_background_work() {
        let hub = EventHub::new();
        let mut subscription = hub.subscribe(TopicFilter::all());
        let debounce = Arc::new(DebouncedTask::new());
        debounce.schedule(Duration::from_secs(60), async {});
        let task = tokio::spawn(async {
            tokio::time::sleep(Duration::from_secs(60)).await;
        });
        let gate = ShutdownGate {
            hub: Arc::clone(&hub),
            debounce: Arc::clone(&debounce),
            snapshot_task: Mutex::new(Some(task)),
            closed: AtomicBool::new(false),
        };

        assert!(!gate.is_closed());
        assert!(gate.begin());
        assert!(!gate.begin(), "second shutdown request is ignored");
        assert!(gate.is_closed());
        gate.cancel_local();

        assert!(hub.is_closed());
        assert!(!debounce.is_scheduled());
        assert!(subscription.recv().await.is_none());
        assert!(gate.snapshot_task.lock().unwrap().is_none());
    }

    #[tokio::test]
    async fn shutdown_aborts_snapshot_task() {
        let hub = EventHub::new();
        let debounce = Arc::new(DebouncedTask::new());
        let task = tokio::spawn(async {
            tokio::time::sleep(Duration::from_secs(60)).await;
        });
        let handle = task.abort_handle();
        let gate = ShutdownGate {
            hub,
            debounce,
            snapshot_task: Mutex::new(Some(task)),
            closed: AtomicBool::new(false),
        };
        gate.cancel_local();
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(handle.is_finished());
    }
}
