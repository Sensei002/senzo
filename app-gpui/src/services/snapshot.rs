//! Immutable projection from the live Stremio core model into GPUI snapshots.
// Some projection helpers are only exercised by unit tests.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};

use stremio_core::{
    models::{
        calendar::Calendar,
        catalogs_with_extra::CatalogsWithExtra,
        common::{Loadable, ResourceError},
        library_with_filters::{LibraryFilter, LibraryWithFilters},
        local_search::Searchable,
    },
    types::{
        addon::{Descriptor, ManifestResource},
        library::LibraryItem,
        profile::Settings as ProfileSettings,
        resource::{MetaItem, MetaItemPreview, PosterShape, Stream, StreamSource},
        streams::StreamsItemKey,
    },
};

use crate::{
    direct_sources::DirectSourcesSnapshot, plugins::PluginsSnapshot, services::model::AppModel,
};

/// Maximum number of cards projected for one shelf in the GPUI frontend.
/// The core still keeps its full catalog preview; rendering bounds are a UI
/// concern and will move to a virtualized shelf in the performance milestone.
const SHELF_PROJECTION_LIMIT: usize = 24;
const HERO_SLIDE_LIMIT: usize = 6;
const SUGGESTION_LIMIT: usize = 5;

/// UI-owned navigation state that is not part of the Stremio core model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnapshotView {
    /// Id and media type of the Discover item currently shown in the preview
    /// drawer (or loading in `meta_details`).
    pub selected_discover_preview: Option<(String, String)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PosterShapeView {
    Poster,
    #[default]
    Landscape,
    Square,
}

impl PosterShapeView {
    pub fn from_core(shape: PosterShape) -> Self {
        match shape {
            PosterShape::Square => Self::Square,
            PosterShape::Landscape => Self::Landscape,
            PosterShape::Poster => Self::Poster,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Poster => "poster",
            Self::Landscape => "landscape",
            Self::Square => "square",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppSnapshot {
    pub profile_name: String,
    pub profile_count: usize,
    pub addon_count: usize,
    pub library_count: usize,
    pub catalogs: Vec<CatalogSnapshot>,
    pub continue_watching: Vec<MediaCard>,
    pub hero_slides: Vec<MediaCard>,
    pub board_loading: bool,
    pub board_error_count: usize,
    pub show_server_warning: bool,
    pub streaming_server_available: bool,
    pub streaming_server_error: Option<String>,
    pub discover: DiscoverSnapshot,
    pub search: SearchSnapshot,
    pub library: LibrarySnapshot,
    pub calendar: CalendarSnapshot,
    pub details: Option<DetailsSnapshot>,
    pub addons: AddonsSnapshot,
    pub plugins: PluginsSnapshot,
    pub direct_sources: DirectSourcesSnapshot,
    pub downloads: DownloadsSnapshot,
    pub local_library: LocalLibrarySnapshot,
    pub settings: SettingsSnapshot,
    pub player: PlayerSnapshot,
}

impl AppSnapshot {
    pub fn hero(&self) -> Option<&MediaCard> {
        if let Some(slide) = self.hero_slides.first() {
            return Some(slide);
        }
        let mut first_ready: Option<&MediaCard> = None;
        for catalog in &self.catalogs {
            let CatalogState::Ready(items) = &catalog.state else {
                continue;
            };
            if let Some(with_art) = items.iter().find(|item| item.background.is_some()) {
                return Some(with_art);
            }
            if first_ready.is_none() {
                first_ready = items.first();
            }
        }
        first_ready
    }

    /// Index of the first catalog whose first page has never been requested.
    pub fn first_unloaded_catalog(&self) -> Option<usize> {
        self.catalogs
            .iter()
            .filter(|catalog| catalog.is_unloaded)
            .map(|catalog| catalog.index)
            .min()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatalogSnapshot {
    /// Position of this catalog in the core catalogs vector, used for ranged
    /// board loading and per-catalog search pagination.
    pub index: usize,
    pub id: String,
    pub title: String,
    pub state: CatalogState,
    pub poster_shape: PosterShapeView,
    pub has_next_page: bool,
    /// True while the first page is still planned but never requested
    /// (`content == None`). UI uses this to request lazy board ranges.
    pub is_unloaded: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum CatalogState {
    #[default]
    Loading,
    Ready(Vec<MediaCard>),
    Empty,
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaCard {
    pub id: String,
    pub media_type: String,
    pub name: String,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub logo: Option<String>,
    pub description: Option<String>,
    pub release_info: Option<String>,
    pub imdb_rating: Option<String>,
    /// Watch progress as a 0.0..=1.0 fraction for Continue Watching cards.
    pub progress: Option<f32>,
    /// Number of new video notifications for this item.
    pub new_videos: usize,
    pub is_watched: bool,
    pub in_library: bool,
    pub can_play: bool,
    /// Preferred video id when opening details/playback (default or resume).
    pub video_id: Option<String>,
    pub poster_shape: PosterShapeView,
}

impl MediaCard {
    pub(crate) fn from_preview(item: &MetaItemPreview) -> Self {
        Self {
            id: item.id.clone(),
            media_type: item.r#type.clone(),
            name: item.name.clone(),
            poster: item.poster.as_ref().map(ToString::to_string),
            background: item.background.as_ref().map(ToString::to_string),
            logo: item.logo.as_ref().map(ToString::to_string),
            description: item.description.clone(),
            release_info: item.release_info.clone(),
            imdb_rating: item
                .links
                .iter()
                .find(|link| link.category == "imdb")
                .map(|link| link.name.clone()),
            progress: None,
            new_videos: 0,
            is_watched: false,
            in_library: false,
            can_play: false,
            video_id: item.behavior_hints.default_video_id.clone(),
            poster_shape: PosterShapeView::from_core(item.poster_shape.clone()),
        }
    }

    fn from_library_item(item: &LibraryItem) -> Self {
        Self {
            id: item.id.clone(),
            media_type: item.r#type.clone(),
            name: item.name.clone(),
            poster: item.poster.as_ref().map(ToString::to_string),
            background: None,
            logo: None,
            description: None,
            release_info: None,
            imdb_rating: None,
            progress: Some((item.progress() / 100.0).clamp(0.0, 1.0) as f32),
            new_videos: 0,
            is_watched: item.watched(),
            in_library: !item.removed || item.temp,
            can_play: false,
            video_id: item.state.video_id.clone(),
            poster_shape: PosterShapeView::from_core(item.poster_shape.clone()),
        }
    }

    fn from_searchable(item: &Searchable) -> Self {
        Self {
            id: item.id.clone(),
            media_type: item.r#type.clone(),
            name: item.name.clone(),
            poster: item.poster.as_ref().map(ToString::to_string),
            background: None,
            logo: None,
            description: None,
            release_info: item.release_info.clone(),
            imdb_rating: item
                .imdb_rating
                .map(|rating| format!("{:.1}", rating.to_f64())),
            progress: None,
            new_videos: 0,
            is_watched: false,
            in_library: false,
            can_play: false,
            video_id: None,
            poster_shape: PosterShapeView::Poster,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectableOption {
    pub label: String,
    /// Raw value or request identifier behind this option.
    pub value: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtraGroup {
    pub name: String,
    pub label: String,
    pub options: Vec<SelectableOption>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActiveFilterKind {
    Type,
    Catalog,
    Genre,
    Extra(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveFilter {
    pub label: String,
    pub kind: ActiveFilterKind,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscoverPreview {
    pub id: String,
    pub media_type: String,
    pub name: String,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub logo: Option<String>,
    pub description: Option<String>,
    pub release_info: Option<String>,
    pub runtime: Option<String>,
    pub imdb_rating: Option<String>,
    pub genres: Vec<String>,
    pub cast: Vec<String>,
    pub directors: Vec<String>,
    pub is_in_library: bool,
    pub is_watched: bool,
    pub trailer_url: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscoverSnapshot {
    pub types: Vec<SelectableOption>,
    pub catalogs: Vec<SelectableOption>,
    /// Genres including the leading "Genre" / all-genres option.
    pub genres: Vec<SelectableOption>,
    /// Extra filters (excluding search and genre) with prettified labels.
    pub extras: Vec<ExtraGroup>,
    pub active_type: String,
    pub active_catalog: String,
    pub active_genre: String,
    pub active_filters: Vec<ActiveFilter>,
    pub state: CatalogState,
    pub loading: bool,
    pub has_next_page: bool,
    pub selected_addon_installed: bool,
    pub selected_addon_name: String,
    pub selected_preview_id: Option<String>,
    pub preview: Option<DiscoverPreview>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchSnapshot {
    pub query: String,
    pub suggestions: Vec<MediaCard>,
    pub catalogs: Vec<CatalogSnapshot>,
    /// Number of planned search catalogs (mirrors Slint's catalog_count).
    pub catalog_count: usize,
    pub loading: bool,
    pub has_results: bool,
    pub has_addons: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibrarySnapshot {
    pub items: Vec<MediaCard>,
    pub types: Vec<SelectableOption>,
    pub sorts: Vec<SelectableOption>,
    pub loading: bool,
    pub has_next_page: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalendarSnapshot {
    pub month_label: String,
    pub days: Vec<CalendarDay>,
    pub loading: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalendarDay {
    pub day: u32,
    pub items: Vec<MediaCard>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EpisodeView {
    pub id: String,
    pub season: u32,
    pub episode: u32,
    pub title: String,
    pub overview: Option<String>,
    pub thumbnail: Option<String>,
    pub released: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetailsSnapshot {
    pub id: String,
    pub media_type: String,
    pub name: String,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub logo: Option<String>,
    pub description: Option<String>,
    pub release_info: Option<String>,
    pub runtime: Option<String>,
    pub imdb_rating: Option<String>,
    pub genres: Vec<String>,
    pub cast: Vec<String>,
    pub directors: Vec<String>,
    pub trailer_url: Option<String>,
    pub is_in_library: bool,
    pub is_watched: bool,
    pub selected_video_id: Option<String>,
    pub seasons: Vec<u32>,
    pub episodes: Vec<EpisodeView>,
    pub streams: Vec<StreamView>,
    pub plugin_streams: Vec<PluginStreamView>,
    pub direct_streams: Vec<DirectStreamView>,
    pub external_sources_loading: bool,
    pub external_sources_error: Option<String>,
    pub streams_loading: bool,
    pub stream_count: usize,
    pub loading: bool,
    pub error: Option<String>,
}

/// One playable stream reported by a connected add-on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamView {
    pub addon: String,
    pub name: String,
    pub description: String,
    pub url: Option<String>,
    pub info_hash: Option<String>,
    pub file_idx: Option<u16>,
    pub is_torrent: bool,
    pub is_youtube: bool,
    pub not_web_ready: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginStreamView {
    pub provider_name: String,
    pub name: String,
    pub description: String,
    pub url: Option<String>,
    pub info_hash: Option<String>,
    pub file_idx: Option<u16>,
    pub format: Option<String>,
    pub headers: Vec<(String, String)>,
    pub subtitles: Vec<String>,
    pub seeders: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirectStreamView {
    pub provider_name: String,
    pub name: String,
    pub url: String,
    pub quality: String,
    pub language: String,
    pub video_format: String,
    pub subtitles: Vec<String>,
    pub headers: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadJobView {
    pub id: String,
    pub title: String,
    pub filename: String,
    pub destination: String,
    pub status: String,
    pub bytes_downloaded: u64,
    pub bytes_total: Option<u64>,
    pub bytes_per_second: u64,
    pub progress: f32,
    pub can_pause: bool,
    pub can_resume: bool,
    pub can_cancel: bool,
    pub can_delete: bool,
    pub can_play: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadsSnapshot {
    pub loading: bool,
    pub error: Option<String>,
    pub jobs: Vec<DownloadJobView>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalRootView {
    pub id: String,
    pub path: String,
    pub enabled: bool,
    pub recursive: bool,
    pub last_scan_at: Option<i64>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalMediaView {
    pub id: String,
    pub root_id: String,
    pub title: String,
    pub path: String,
    pub size_bytes: u64,
    pub media_type: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub subtitles: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalScanView {
    pub root_id: String,
    pub visited: u64,
    pub matched: u64,
    pub complete: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalLibrarySnapshot {
    pub loading: bool,
    pub error: Option<String>,
    pub roots: Vec<LocalRootView>,
    pub items: Vec<LocalMediaView>,
    pub scan: LocalScanView,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddonView {
    pub transport_url: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub logo: Option<String>,
    pub types: Vec<String>,
    pub resources: Vec<String>,
    pub catalog_count: usize,
    pub official: bool,
    pub protected: bool,
    pub installed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddonDetailsView {
    pub transport_url: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub logo: Option<String>,
    pub types: Vec<String>,
    pub resources: Vec<String>,
    pub catalogs: Vec<String>,
    pub installed: bool,
    pub local: bool,
    pub update_available: bool,
    pub latest_version: Option<String>,
    pub configuration_required: bool,
    pub configurable: bool,
    pub configuration_url: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommunityAddonView {
    pub name: String,
    pub description: String,
    pub manifest_url: String,
    pub logo: Option<String>,
    pub version: String,
    pub resource_types: Vec<String>,
    pub categories: Vec<String>,
    pub stars: u64,
    pub recent_stars: Option<u64>,
    pub adult: bool,
    pub configurable: bool,
    pub configuration_required: bool,
    pub configuration_url: Option<String>,
    pub installed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddonsSnapshot {
    pub installed: Vec<AddonView>,
    pub remote: Vec<AddonView>,
    pub remote_loading: bool,
    pub remote_has_next: bool,
    pub remote_error: Option<String>,
    pub directory: Vec<CommunityAddonView>,
    pub directory_loading: bool,
    pub directory_has_next: bool,
    pub directory_error: Option<String>,
    pub directory_page: u32,
    pub directory_adult_unlocked: bool,
    pub details: Option<AddonDetailsView>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileView {
    pub id: String,
    pub name: String,
    pub role: String,
    pub has_pin: bool,
    pub active: bool,
}

/// GPUI-owned preferences stored in the shared SENZO settings table.
#[derive(Clone, Debug, PartialEq)]
pub struct AppSettingsView {
    pub living_room_mode: bool,
    pub download_bandwidth_limit_bps: u64,
    pub shader_preset: crate::player_features::ShaderPreset,
    pub spatial_audio_mode: playback_mpv::SpatialAudioMode,
    pub shortcut_palette: String,
    pub shortcut_fullscreen: String,
    pub shortcut_mute: String,
    pub shortcut_play_pause: String,
    pub discord_rpc_enabled: bool,
}

impl Default for AppSettingsView {
    fn default() -> Self {
        Self {
            living_room_mode: false,
            download_bandwidth_limit_bps: 0,
            shader_preset: crate::player_features::ShaderPreset::default(),
            spatial_audio_mode: playback_mpv::SpatialAudioMode::default(),
            shortcut_palette: "ctrl+k".to_owned(),
            shortcut_fullscreen: "f".to_owned(),
            shortcut_mute: "m".to_owned(),
            shortcut_play_pause: "space".to_owned(),
            discord_rpc_enabled: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingsSnapshot {
    pub core: ProfileSettings,
    pub app: AppSettingsView,
    pub profiles: Vec<ProfileView>,
    pub active_profile_id: String,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerTrackView {
    pub id: String,
    pub label: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerChapterView {
    pub index: usize,
    pub title: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Latest seek-bar thumbnail preview state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerThumbnailPreview {
    pub request_id: u64,
    pub requested_seconds: f64,
    pub image_path: String,
    pub status: String,
}

/// Live state of the embedded player host. Filled by the service host from
/// the playback runtime; stays inactive when no playback is running.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerSnapshot {
    pub active: bool,
    pub loading: bool,
    pub title: String,
    pub subtitle: String,
    pub poster: Option<String>,
    pub paused: bool,
    pub buffering: bool,
    pub seeking: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub buffered_until_ms: u64,
    pub cache_buffering_percent: f64,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub audio_tracks: Vec<PlayerTrackView>,
    pub audio_track: Option<String>,
    pub subtitle_tracks: Vec<PlayerTrackView>,
    pub subtitle_track: Option<String>,
    pub secondary_subtitle_track: Option<String>,
    pub subtitle_delay_ms: i64,
    pub audio_delay_ms: i64,
    pub subtitle_scale_percent: u32,
    pub subtitle_offset_percent: f32,
    pub subtitle_bold: bool,
    pub audio_passthrough: bool,
    pub chapters: Vec<PlayerChapterView>,
    pub ab_loop_a_ms: Option<u64>,
    pub ab_loop_b_ms: Option<u64>,
    pub hdr_mode: playback_mpv::HdrMode,
    pub hdr_content: bool,
    pub hdr_passthrough_available: bool,
    pub spatial_audio_requested: playback_mpv::SpatialAudioMode,
    pub spatial_audio_applied: playback_mpv::SpatialAudioMode,
    pub spatial_audio_status: String,
    pub shader_preset: crate::player_features::ShaderPreset,
    pub shader_status: String,
    pub shader_availability: [bool; crate::player_features::SHADER_PRESET_COUNT],
    pub next_episode_title: Option<String>,
    pub can_play_next: bool,
    pub stream_source: String,
    pub stream_details: String,
    pub status_message: String,
    pub filename: String,
    pub file_size: Option<u64>,
    pub file_format: String,
    pub video_format: String,
    pub audio_format: String,
    pub hardware_decoder: String,
    pub error: Option<String>,
    pub ended: bool,
    pub fullscreen: bool,
    pub thumbnail_preview: PlayerThumbnailPreview,
}

/// Host-owned state that is not part of the Stremio core model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnapshotExtras {
    pub app_settings: AppSettingsView,
    pub profiles: Vec<ProfileView>,
    pub active_profile_id: String,
    pub player: PlayerSnapshot,
    pub version: String,
    pub addon_directory: Vec<CommunityAddonView>,
    pub addon_directory_loading: bool,
    pub addon_directory_has_next: bool,
    pub addon_directory_error: Option<String>,
    pub addon_directory_page: u32,
    pub addon_directory_adult_unlocked: bool,
}

/// Full projection including host-owned state (add-ons, settings, profiles,
/// and live player status).
pub fn build_snapshot_full(
    model: &AppModel,
    profile_name: &str,
    profile_count: usize,
    view: &SnapshotView,
    extras: &SnapshotExtras,
) -> AppSnapshot {
    let catalog_names = catalog_name_index(&model.ctx.profile.addons);
    let (catalogs, board_loading, board_error_count) =
        project_catalogs(&model.board, &catalog_names, &model.ctx.profile);

    let continue_watching = project_continue_watching(model);
    let hero_slides = project_hero_slides(&catalogs);
    let discover = project_discover(model, &catalog_names, view);
    let search = project_search(model, &catalog_names);
    let library = project_library(&model.library, model);
    let calendar = project_calendar(&model.calendar);
    let details = project_details(model);
    let mut addons = project_addons(model);
    addons.directory = extras.addon_directory.clone();
    addons.directory_loading = extras.addon_directory_loading;
    addons.directory_has_next = extras.addon_directory_has_next;
    addons.directory_error = extras.addon_directory_error.clone();
    addons.directory_page = extras.addon_directory_page;
    addons.directory_adult_unlocked = extras.addon_directory_adult_unlocked;
    // Keep installed status in directory in sync with installed addons (identity/host match).
    let installed_urls: Vec<String> = addons
        .installed
        .iter()
        .map(|addon| addon.transport_url.clone())
        .collect();
    for item in &mut addons.directory {
        item.installed = installed_urls
            .iter()
            .any(|installed| crate::community_addons::addon_matches(installed, &item.manifest_url));
    }
    let settings = SettingsSnapshot {
        core: model.ctx.profile.settings.clone(),
        app: extras.app_settings.clone(),
        profiles: extras.profiles.clone(),
        active_profile_id: extras.active_profile_id.clone(),
        version: extras.version.clone(),
    };

    let (show_server_warning, streaming_server_available, streaming_server_error) =
        project_streaming_server(model);

    AppSnapshot {
        profile_name: profile_name.to_owned(),
        profile_count,
        addon_count: model.ctx.profile.addons.len(),
        library_count: model.ctx.library.items.len(),
        catalogs,
        continue_watching,
        hero_slides,
        board_loading,
        board_error_count,
        show_server_warning,
        streaming_server_available,
        streaming_server_error,
        discover,
        search,
        library,
        calendar,
        details,
        addons,
        plugins: PluginsSnapshot::default(),
        direct_sources: DirectSourcesSnapshot::default(),
        downloads: DownloadsSnapshot::default(),
        local_library: LocalLibrarySnapshot::default(),
        settings,
        player: extras.player.clone(),
    }
}

fn project_streaming_server(model: &AppModel) -> (bool, bool, Option<String>) {
    let dismissed = model
        .ctx
        .profile
        .settings
        .streaming_server_warning_dismissed;
    let settings_failed = matches!(model.streaming_server.settings, Loadable::Err(_));
    let show_warning = dismissed.is_none_or(|until| until < chrono::Utc::now()) && settings_failed;
    let (available, error) = match &model.streaming_server.settings {
        Loadable::Ready(_) => (true, None),
        Loadable::Err(error) => (false, Some(error.to_string())),
        Loadable::Loading => (false, None),
    };
    (show_warning, available, error)
}

fn project_continue_watching(model: &AppModel) -> Vec<MediaCard> {
    model
        .continue_watching_preview
        .items
        .iter()
        .map(|item| {
            let library_item = &item.library_item;
            let mut card = MediaCard::from_library_item(library_item);
            card.video_id = library_details_video_id(
                library_item.state.video_id.as_deref(),
                library_item.state.time_offset,
                library_item.behavior_hints.default_video_id.as_deref(),
                false,
            )
            .map(str::to_owned);
            card.new_videos = item.notifications;
            card.can_play = card.video_id.as_ref().is_some_and(|video_id| {
                model.ctx.streams.items.contains_key(&StreamsItemKey {
                    meta_id: library_item.id.clone(),
                    video_id: video_id.clone(),
                })
            });
            card
        })
        .collect()
}

/// Reproduces the deep-link video-video selection rule used by the Slint
/// client: Continue Watching prefers the progressed video and then Core's
/// default video before falling back to metadata-only details.
pub fn library_details_video_id<'a>(
    state_video_id: Option<&'a str>,
    time_offset: u64,
    default_video_id: Option<&'a str>,
    videos_first: bool,
) -> Option<&'a str> {
    if videos_first {
        default_video_id
    } else {
        state_video_id
            .filter(|_| time_offset > 0)
            .or(default_video_id)
    }
}

fn project_hero_slides(catalogs: &[CatalogSnapshot]) -> Vec<MediaCard> {
    let mut seen = HashSet::new();
    let mut slides = Vec::new();
    for catalog in catalogs {
        let CatalogState::Ready(items) = &catalog.state else {
            continue;
        };
        for item in items {
            if item.background.is_none() {
                continue;
            }
            if seen.insert((item.id.clone(), item.media_type.clone())) {
                slides.push(item.clone());
                if slides.len() >= HERO_SLIDE_LIMIT {
                    return slides;
                }
            }
        }
    }
    slides
}

pub(crate) fn catalog_name_index(addons: &[Descriptor]) -> HashMap<(&str, &str, &str), &str> {
    let entry_count = addons
        .iter()
        .map(|addon| addon.manifest.catalogs.len())
        .sum();
    let mut names = HashMap::with_capacity(entry_count);
    for addon in addons {
        for catalog in &addon.manifest.catalogs {
            names.insert(
                (
                    addon.transport_url.as_str(),
                    catalog.id.as_str(),
                    catalog.r#type.as_str(),
                ),
                catalog.name.as_deref().unwrap_or(catalog.id.as_str()),
            );
        }
    }
    names
}

fn project_catalogs(
    board: &CatalogsWithExtra,
    catalog_names: &HashMap<(&str, &str, &str), &str>,
    profile: &stremio_core::types::profile::Profile,
) -> (Vec<CatalogSnapshot>, bool, usize) {
    let mut catalogs = Vec::with_capacity(board.catalogs.len());
    let mut loading = false;
    let mut error_count = 0;

    for (index, catalog) in board.catalogs.iter().enumerate() {
        let Some(page) = catalog.first() else {
            continue;
        };
        let title = catalog_names
            .get(&(
                page.request.base.as_str(),
                page.request.path.id.as_str(),
                page.request.path.r#type.as_str(),
            ))
            .map(|name| (*name).to_owned())
            .unwrap_or_else(|| page.request.path.id.clone());
        let mut is_unloaded = false;
        let state = match &page.content {
            None => {
                loading = true;
                is_unloaded = true;
                CatalogState::Loading
            }
            Some(Loadable::Loading) => {
                loading = true;
                CatalogState::Loading
            }
            // Add-ons without a usable catalog response are omitted, matching
            // the Slint board projection instead of showing an error shelf.
            Some(Loadable::Err(ResourceError::EmptyContent)) => continue,
            Some(Loadable::Err(error)) => {
                error_count += 1;
                CatalogState::Failed(error.to_string())
            }
            Some(Loadable::Ready(_)) => {
                // Search pagination appends pages to the same catalog, so the
                // projected shelf flattens every ready page (bounded by the
                // same projection limit as Slint's catalog section).
                let items: Vec<MediaCard> = catalog
                    .iter()
                    .filter_map(|page| page.content.as_ref().and_then(Loadable::ready))
                    .flatten()
                    .take(SHELF_PROJECTION_LIMIT)
                    .map(catalog_card)
                    .collect();
                if items.is_empty() {
                    CatalogState::Empty
                } else {
                    CatalogState::Ready(items)
                }
            }
        };
        let mut media_type = page.request.path.r#type.clone();
        if let Some(first) = media_type.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        let poster_shape = catalog
            .iter()
            .filter_map(|page| page.content.as_ref().and_then(Loadable::ready))
            .flatten()
            .next()
            .map(|item| PosterShapeView::from_core(item.poster_shape.clone()))
            .unwrap_or(PosterShapeView::Poster);
        catalogs.push(CatalogSnapshot {
            index,
            id: page.request.path.id.clone(),
            title: format!("{title} – {media_type}"),
            state,
            poster_shape,
            has_next_page: catalog_has_next_page(catalog, profile),
            is_unloaded,
        });
    }
    (catalogs, loading, error_count)
}

fn catalog_has_next_page(
    catalog: &[stremio_core::models::catalogs_with_extra::CatalogPage<MetaItemPreview>],
    profile: &stremio_core::types::profile::Profile,
) -> bool {
    let Some(last) = catalog.last() else {
        return false;
    };
    let Some(Loadable::Ready(items)) = &last.content else {
        return false;
    };
    if items.is_empty() {
        return false;
    }
    let request = &last.request;
    profile
        .addons
        .iter()
        .find(|addon| addon.transport_url == request.base)
        .and_then(|addon| {
            addon.manifest.catalogs.iter().find(|manifest_catalog| {
                manifest_catalog.id == request.path.id
                    && manifest_catalog.r#type == request.path.r#type
            })
        })
        .is_some_and(|manifest_catalog| {
            manifest_catalog
                .extra
                .iter()
                .any(|extra| extra.name == "skip")
        })
}

fn catalog_card(item: &MetaItemPreview) -> MediaCard {
    MediaCard::from_preview(item)
}

fn model_card(model: &AppModel, item: &MetaItemPreview) -> MediaCard {
    let mut card = MediaCard::from_preview(item);
    if let Some(library_item) = model.ctx.library.items.get(&item.id) {
        card.in_library = !library_item.removed || library_item.temp;
        card.is_watched = library_item.watched();
    }
    card
}

fn projected_links(preview: &MetaItemPreview, categories: &[&str]) -> Vec<String> {
    preview
        .links
        .iter()
        .filter(|link| categories.iter().any(|category| link.category == *category))
        .map(|link| link.name.clone())
        .collect()
}

fn trailer_url(streams: &[Stream]) -> Option<String> {
    streams.iter().find_map(|stream| match &stream.source {
        StreamSource::YouTube { yt_id } => Some(format!("https://www.youtube.com/watch?v={yt_id}")),
        StreamSource::Url { url } => Some(url.to_string()),
        _ => None,
    })
}

fn project_discover(
    model: &AppModel,
    catalog_names: &HashMap<(&str, &str, &str), &str>,
    view: &SnapshotView,
) -> DiscoverSnapshot {
    let discover = &model.discover;
    let types = discover
        .selectable
        .types
        .iter()
        .map(|option| {
            let mut label = option.r#type.clone();
            if let Some(first) = label.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            SelectableOption {
                label,
                value: option.r#type.clone(),
                selected: option.selected,
            }
        })
        .collect();
    let catalogs = discover
        .selectable
        .catalogs
        .iter()
        .map(|option| SelectableOption {
            label: option.catalog.clone(),
            value: option.catalog.clone(),
            selected: option.selected,
        })
        .collect();

    let genre_extra = discover
        .selectable
        .extra
        .iter()
        .find(|extra| extra.name == "genre");
    let active_genre = genre_extra
        .and_then(|extra| {
            extra
                .options
                .iter()
                .find(|option| option.selected && option.value.is_some())
                .and_then(|option| option.value.clone())
        })
        .unwrap_or_default();
    let mut genres = vec![SelectableOption {
        label: "Genre".to_owned(),
        value: String::new(),
        selected: !genre_extra.is_some_and(|extra| {
            extra
                .options
                .iter()
                .any(|option| option.selected && option.value.is_some())
        }),
    }];
    if let Some(extra) = genre_extra {
        for option in &extra.options {
            let Some(value) = option.value.as_ref() else {
                continue;
            };
            genres.push(SelectableOption {
                label: value.clone(),
                value: value.clone(),
                selected: option.selected,
            });
        }
    }

    let extras = discover
        .selectable
        .extra
        .iter()
        .filter(|extra| extra.name != "search" && extra.name != "genre")
        .map(|extra| ExtraGroup {
            name: extra.name.clone(),
            label: prettify_extra_name(&extra.name),
            options: extra
                .options
                .iter()
                .map(|option| SelectableOption {
                    label: option.value.clone().unwrap_or_else(|| "All".to_owned()),
                    value: option.value.clone().unwrap_or_default(),
                    selected: option.selected,
                })
                .collect(),
        })
        .collect();

    let active_type = discover
        .selected
        .as_ref()
        .map(|selected| selected.request.path.r#type.clone())
        .unwrap_or_else(|| "movie".to_owned());
    let mut active_type_label = active_type.clone();
    if let Some(first) = active_type_label.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    let active_catalog = discover
        .selectable
        .catalogs
        .iter()
        .find(|option| option.selected)
        .map(|option| option.catalog.clone())
        .unwrap_or_default();

    let mut active_filters = Vec::new();
    if !active_type_label.is_empty() {
        active_filters.push(ActiveFilter {
            label: active_type_label.clone(),
            kind: ActiveFilterKind::Type,
        });
    }
    if !active_catalog.is_empty() {
        active_filters.push(ActiveFilter {
            label: active_catalog.clone(),
            kind: ActiveFilterKind::Catalog,
        });
    }
    if !active_genre.is_empty() {
        active_filters.push(ActiveFilter {
            label: active_genre.clone(),
            kind: ActiveFilterKind::Genre,
        });
    }
    for extra in discover
        .selectable
        .extra
        .iter()
        .filter(|extra| extra.name != "search" && extra.name != "genre")
    {
        if let Some(option) = extra
            .options
            .iter()
            .find(|option| option.selected && option.value.is_some())
            && let Some(value) = option.value.as_ref()
        {
            active_filters.push(ActiveFilter {
                label: format!("{}: {value}", prettify_extra_name(&extra.name)),
                kind: ActiveFilterKind::Extra(extra.name.clone()),
            });
        }
    }

    let mut items = Vec::new();
    let mut loading = false;
    let mut error = None;
    for page in &discover.catalog {
        match &page.content {
            None | Some(Loadable::Loading) => loading = true,
            Some(Loadable::Err(ResourceError::EmptyContent)) => {}
            Some(Loadable::Err(err)) => {
                if error.is_none() {
                    error = Some(err.to_string());
                }
            }
            Some(Loadable::Ready(ready)) => {
                items.extend(ready.iter().map(|item| model_card(model, item)));
            }
        }
    }
    let state = if items.is_empty() {
        if loading {
            CatalogState::Loading
        } else if let Some(error) = error {
            CatalogState::Failed(error)
        } else {
            CatalogState::Empty
        }
    } else {
        CatalogState::Ready(items)
    };

    let selected_base = discover
        .selected
        .as_ref()
        .map(|selected| &selected.request.base);
    let selected_addon_installed = selected_base.is_none_or(|base| {
        model
            .ctx
            .profile
            .addons
            .iter()
            .any(|addon| &addon.transport_url == base)
    });
    let selected_addon_name = selected_base
        .and_then(|base| {
            model
                .remote_addons
                .catalog
                .iter()
                .filter_map(|page| page.content.as_ref().and_then(Loadable::ready))
                .flatten()
                .find(|addon| &addon.transport_url == base)
                .map(|addon| addon.manifest.name.clone())
        })
        .unwrap_or_default();

    let (selected_preview_id, preview) = view
        .selected_discover_preview
        .as_ref()
        .filter(|(id, media_type)| {
            discover.catalog.iter().any(|page| {
                page.content
                    .as_ref()
                    .and_then(Loadable::ready)
                    .is_some_and(|items| {
                        items
                            .iter()
                            .any(|item| item.id == *id && item.r#type == *media_type)
                    })
            })
        })
        .map(|(id, media_type)| {
            (
                Some(id.clone()),
                Some(project_discover_preview(model, id, media_type)),
            )
        })
        .unwrap_or((None, None));

    let _ = catalog_names;
    DiscoverSnapshot {
        types,
        catalogs,
        genres,
        extras,
        active_type: active_type_label,
        active_catalog,
        active_genre,
        active_filters,
        state,
        loading,
        has_next_page: discover.selectable.next_page.is_some(),
        selected_addon_installed,
        selected_addon_name,
        selected_preview_id,
        preview,
    }
}

fn project_discover_preview(model: &AppModel, id: &str, media_type: &str) -> DiscoverPreview {
    let selected_matches = model
        .meta_details
        .selected
        .as_ref()
        .is_some_and(|selected| {
            selected.meta_path.id == id && selected.meta_path.r#type == media_type
        });
    let meta_ready = selected_matches.then(|| {
        model
            .meta_details
            .meta_items
            .iter()
            .find_map(|item| item.content.as_ref().and_then(Loadable::ready))
            .filter(|meta| meta.preview.id == id)
    });
    let loading = selected_matches
        && model
            .meta_details
            .meta_items
            .iter()
            .any(|item| matches!(item.content, None | Some(Loadable::Loading)))
        && meta_ready.as_ref().and_then(|meta| *meta).is_none();
    let error = selected_matches
        .then(|| {
            model
                .meta_details
                .meta_items
                .iter()
                .find_map(|item| match item.content.as_ref() {
                    Some(Loadable::Err(error)) => Some(error.to_string()),
                    _ => None,
                })
        })
        .flatten();

    if let Some(Some(meta)) = meta_ready {
        return preview_from_meta(model, meta);
    }

    let mut preview = DiscoverPreview {
        id: id.to_owned(),
        media_type: media_type.to_owned(),
        name: id.to_owned(),
        loading,
        error,
        ..Default::default()
    };
    if let Some(item) = model.discover.catalog.iter().find_map(|page| {
        page.content
            .as_ref()
            .and_then(Loadable::ready)
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.id == id && item.r#type == media_type)
            })
    }) {
        preview.name = item.name.clone();
        preview.poster = item.poster.as_ref().map(ToString::to_string);
        preview.background = item.background.as_ref().map(ToString::to_string);
        preview.logo = item.logo.as_ref().map(ToString::to_string);
        preview.release_info = item.release_info.clone();
        preview.imdb_rating = item
            .links
            .iter()
            .find(|link| link.category == "imdb")
            .map(|link| link.name.clone());
    }
    preview
}

fn preview_from_meta(model: &AppModel, meta: &MetaItem) -> DiscoverPreview {
    let preview = &meta.preview;
    let library_item = model.meta_details.library_item.as_ref().or_else(|| {
        model
            .ctx
            .library
            .items
            .get(&preview.id)
            .filter(|item| !item.removed)
    });
    let is_in_library = model
        .meta_details
        .library_item
        .as_ref()
        .is_some_and(|item| !item.removed)
        || model
            .ctx
            .library
            .items
            .get(&preview.id)
            .is_some_and(|item| !item.removed);
    DiscoverPreview {
        id: preview.id.clone(),
        media_type: preview.r#type.clone(),
        name: preview.name.clone(),
        poster: preview.poster.as_ref().map(ToString::to_string),
        background: preview.background.as_ref().map(ToString::to_string),
        logo: preview.logo.as_ref().map(ToString::to_string),
        description: preview.description.clone(),
        release_info: preview.release_info.clone(),
        runtime: preview.runtime.clone(),
        imdb_rating: preview
            .links
            .iter()
            .find(|link| link.category == "imdb")
            .map(|link| link.name.clone()),
        genres: projected_links(preview, &["genre", "genres"]),
        cast: projected_links(preview, &["actor", "actors", "cast"]),
        directors: projected_links(preview, &["director", "directors"]),
        is_in_library,
        is_watched: library_item.is_some_and(LibraryItem::watched),
        trailer_url: trailer_url(&preview.trailer_streams),
        loading: false,
        error: None,
    }
}

fn project_search(
    model: &AppModel,
    catalog_names: &HashMap<(&str, &str, &str), &str>,
) -> SearchSnapshot {
    let mut seen_names = HashSet::new();
    let suggestions = model
        .local_search
        .search_results
        .iter()
        .filter(|item| seen_names.insert(item.name.clone()))
        .take(SUGGESTION_LIMIT)
        .map(|item| {
            let mut card = MediaCard::from_searchable(item);
            if let Some(library_item) = model.ctx.library.items.get(&item.id) {
                card.in_library = !library_item.removed || library_item.temp;
                card.is_watched = library_item.watched();
            }
            card
        })
        .collect();
    let (catalogs, loading, _) = project_catalogs(&model.search, catalog_names, &model.ctx.profile);
    let has_results = catalogs
        .iter()
        .any(|catalog| matches!(&catalog.state, CatalogState::Ready(items) if !items.is_empty()));
    let error = catalogs.iter().find_map(|catalog| match &catalog.state {
        CatalogState::Failed(error) => Some(error.clone()),
        _ => None,
    });
    // Mirrors Slint's `search_catalog_count`: the number of planned search
    // catalogs, even when every one of them failed with empty content.
    let catalog_count = model.search.catalogs.len();
    SearchSnapshot {
        query: model
            .search
            .selected
            .as_ref()
            .and_then(|selected| {
                selected
                    .extra
                    .iter()
                    .find(|extra| extra.name == "search")
                    .map(|extra| extra.value.clone())
            })
            .unwrap_or_default(),
        suggestions,
        catalogs,
        catalog_count,
        loading,
        has_results,
        has_addons: !model.ctx.profile.addons.is_empty(),
        error,
    }
}

fn project_library<F: LibraryFilter>(
    library: &LibraryWithFilters<F>,
    model: &AppModel,
) -> LibrarySnapshot {
    let types = library
        .selectable
        .types
        .iter()
        .map(|option| SelectableOption {
            label: option.r#type.clone().unwrap_or_else(|| "All".to_owned()),
            value: option.r#type.clone().unwrap_or_default(),
            selected: option.selected,
        })
        .collect();
    let sorts = library
        .selectable
        .sorts
        .iter()
        .map(|option| SelectableOption {
            label: format!("{:?}", option.sort),
            value: format!("{:?}", option.sort),
            selected: option.selected,
        })
        .collect();
    let items = library
        .catalog
        .iter()
        .take(SHELF_PROJECTION_LIMIT * 3)
        .map(|item| {
            let mut card = MediaCard::from_library_item(item);
            card.video_id = library_details_video_id(
                item.state.video_id.as_deref(),
                item.state.time_offset,
                item.behavior_hints.default_video_id.as_deref(),
                true,
            )
            .map(str::to_owned);
            card.can_play = card.video_id.as_ref().is_some_and(|video_id| {
                model.ctx.streams.items.contains_key(&StreamsItemKey {
                    meta_id: item.id.clone(),
                    video_id: video_id.clone(),
                })
            });
            card
        })
        .collect();
    LibrarySnapshot {
        items,
        types,
        sorts,
        loading: false,
        has_next_page: library.selectable.next_page.is_some(),
    }
}

fn project_calendar(calendar: &Calendar) -> CalendarSnapshot {
    let month_label = match &calendar.selected {
        Some(selected) => format!("{:04}-{:02}", selected.year, selected.month),
        None => chrono::Utc::now().format("%Y-%m").to_string(),
    };
    let days = calendar
        .items
        .iter()
        .map(|item| CalendarDay {
            day: item.date.day,
            items: item
                .items
                .iter()
                .take(8)
                .map(|content| {
                    let mut card = MediaCard::from_preview(&content.meta_item.preview);
                    if !content.video.title.is_empty() {
                        card.name = format!("{} · {}", card.name, content.video.title);
                    }
                    card.description = content.video.overview.clone();
                    card.release_info = content
                        .video
                        .released
                        .map(|date| date.format("%Y-%m-%d").to_string());
                    if !content.video.id.is_empty() {
                        card.video_id = Some(content.video.id.clone());
                    }
                    card
                })
                .collect(),
        })
        .collect();
    CalendarSnapshot {
        month_label,
        days,
        loading: calendar
            .meta_items
            .iter()
            .any(|page| matches!(page.content, None | Some(Loadable::Loading))),
    }
}

fn project_details(model: &AppModel) -> Option<DetailsSnapshot> {
    let selected = model.meta_details.selected.as_ref()?;
    let meta: Option<&MetaItem> = model
        .meta_details
        .meta_items
        .iter()
        .find_map(|item| item.content.as_ref().and_then(Loadable::ready));
    let loading = model
        .meta_details
        .meta_items
        .iter()
        .any(|item| matches!(item.content, None | Some(Loadable::Loading)));
    let error = model
        .meta_details
        .meta_items
        .iter()
        .find_map(|item| match item.content.as_ref() {
            Some(Loadable::Err(error)) => Some(error.to_string()),
            _ => None,
        });

    let Some(meta) = meta else {
        return Some(DetailsSnapshot {
            id: selected.meta_path.id.clone(),
            media_type: selected.meta_path.r#type.clone(),
            name: selected.meta_path.id.clone(),
            selected_video_id: selected.stream_path.as_ref().map(|path| path.id.clone()),
            loading,
            error,
            ..Default::default()
        });
    };

    let preview = &meta.preview;
    let mut card = MediaCard::from_preview(preview);
    let genres = projected_links(preview, &["genre", "genres"]);
    let cast = projected_links(preview, &["actor", "actors", "cast"]);
    let directors = projected_links(preview, &["director", "directors"]);

    let mut seasons: Vec<u32> = meta
        .videos
        .iter()
        .filter_map(|video| video.series_info.as_ref().map(|info| info.season))
        .collect();
    seasons.sort_unstable();
    seasons.dedup();

    let episodes = meta
        .videos
        .iter()
        .filter_map(|video| {
            let info = video.series_info.as_ref()?;
            Some(EpisodeView {
                id: video.id.clone(),
                season: info.season,
                episode: info.episode,
                title: video.title.clone(),
                overview: video.overview.clone(),
                thumbnail: video.thumbnail.clone(),
                released: video
                    .released
                    .map(|date| date.format("%Y-%m-%d").to_string()),
            })
        })
        .collect();

    let stream_count = model
        .meta_details
        .streams
        .iter()
        .filter_map(|item| item.content.as_ref().and_then(Loadable::ready))
        .map(Vec::len)
        .sum();
    let streams_loading = model
        .meta_details
        .streams
        .iter()
        .any(|item| matches!(item.content, None | Some(Loadable::Loading)));
    let mut streams = Vec::with_capacity(stream_count);
    for item in &model.meta_details.streams {
        let Some(ready) = item.content.as_ref().and_then(Loadable::ready) else {
            continue;
        };
        for stream in ready {
            streams.push(stream_view(&item.request.base, stream));
        }
    }

    let library_item = model.meta_details.library_item.as_ref().or_else(|| {
        model
            .ctx
            .library
            .items
            .get(&preview.id)
            .filter(|item| !item.removed)
    });
    let is_in_library = model
        .meta_details
        .library_item
        .as_ref()
        .is_some_and(|item| !item.removed)
        || model
            .ctx
            .library
            .items
            .get(&preview.id)
            .is_some_and(|item| !item.removed);
    let is_watched = library_item.is_some_and(LibraryItem::watched);

    card.description = preview.description.clone();
    card.release_info = preview.release_info.clone();
    card.imdb_rating = preview
        .links
        .iter()
        .find(|link| link.category == "imdb")
        .map(|link| link.name.clone());

    Some(DetailsSnapshot {
        id: card.id.clone(),
        media_type: card.media_type.clone(),
        name: card.name.clone(),
        poster: card.poster.clone(),
        background: card.background.clone(),
        logo: preview.logo.as_ref().map(ToString::to_string),
        description: preview.description.clone(),
        release_info: preview.release_info.clone(),
        runtime: preview.runtime.clone(),
        imdb_rating: card.imdb_rating.clone(),
        genres,
        cast,
        directors,
        trailer_url: trailer_url(&preview.trailer_streams),
        is_in_library,
        is_watched,
        selected_video_id: selected.stream_path.as_ref().map(|path| path.id.clone()),
        seasons,
        episodes,
        streams,
        plugin_streams: Vec::new(),
        direct_streams: Vec::new(),
        external_sources_loading: false,
        external_sources_error: None,
        streams_loading,
        stream_count,
        loading,
        error,
    })
}

fn stream_view(addon_base: &url::Url, stream: &Stream) -> StreamView {
    let addon = addon_base
        .host_str()
        .map(str::to_owned)
        .unwrap_or_else(|| addon_base.to_string());
    let (url, info_hash, file_idx, is_torrent, is_youtube) = match &stream.source {
        StreamSource::Url { url } => (Some(url.to_string()), None, None, false, false),
        StreamSource::YouTube { yt_id } => (
            Some(format!("https://www.youtube.com/watch?v={yt_id}")),
            None,
            None,
            false,
            true,
        ),
        StreamSource::Torrent {
            info_hash,
            file_idx,
            ..
        } => (
            None,
            Some(
                info_hash
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>(),
            ),
            *file_idx,
            true,
            false,
        ),
        _ => (None, None, None, false, false),
    };
    StreamView {
        addon,
        name: stream.name.clone().unwrap_or_default(),
        description: stream.description.clone().unwrap_or_default(),
        url,
        info_hash,
        file_idx,
        is_torrent,
        is_youtube,
        not_web_ready: stream.behavior_hints.not_web_ready,
    }
}

fn manifest_resource_label(resource: &ManifestResource) -> String {
    match resource {
        ManifestResource::Short(name) => name.clone(),
        ManifestResource::Full { name, .. } => name.clone(),
    }
}

fn addon_view(descriptor: &Descriptor, installed: bool) -> AddonView {
    let manifest = &descriptor.manifest;
    AddonView {
        transport_url: descriptor.transport_url.to_string(),
        name: manifest.name.clone(),
        version: manifest.version.to_string(),
        description: manifest.description.clone().unwrap_or_default(),
        logo: manifest.logo.as_ref().map(ToString::to_string),
        types: manifest.types.clone(),
        resources: manifest
            .resources
            .iter()
            .map(manifest_resource_label)
            .collect(),
        catalog_count: manifest.catalogs.len(),
        official: descriptor.flags.official,
        protected: descriptor.flags.protected,
        installed,
    }
}

fn project_addons(model: &AppModel) -> AddonsSnapshot {
    let installed: Vec<AddonView> = model
        .ctx
        .profile
        .addons
        .iter()
        .map(|descriptor| addon_view(descriptor, true))
        .collect();

    let mut seen = HashSet::new();
    let mut remote = Vec::new();
    let mut remote_loading = false;
    let mut remote_error = None;
    for page in &model.remote_addons.catalog {
        match &page.content {
            None | Some(Loadable::Loading) => remote_loading = true,
            Some(Loadable::Err(error)) => {
                if remote_error.is_none() {
                    remote_error = Some(error.to_string());
                }
            }
            Some(Loadable::Ready(descriptors)) => {
                for descriptor in descriptors {
                    let key = descriptor.transport_url.to_string();
                    if !seen.insert(key) {
                        continue;
                    }
                    let installed = model.ctx.profile.addons.iter().any(|addon| {
                        crate::community_addons::addon_matches(
                            addon.transport_url.as_str(),
                            descriptor.transport_url.as_str(),
                        )
                    });
                    remote.push(addon_view(descriptor, installed));
                }
            }
        }
    }

    let details = project_addon_details(model);
    AddonsSnapshot {
        installed,
        remote,
        remote_loading,
        remote_has_next: model.remote_addons.selectable.next_page.is_some(),
        remote_error,
        directory: Vec::new(),
        directory_loading: false,
        directory_has_next: false,
        directory_error: None,
        directory_page: 1,
        directory_adult_unlocked: false,
        details,
    }
}

fn project_addon_details(model: &AppModel) -> Option<AddonDetailsView> {
    let selected = model.addon_details.selected.as_ref()?;
    let transport_url = selected.transport_url.to_string();
    let local = model.addon_details.local_addon.as_ref();
    let remote = model.addon_details.remote_addon.as_ref();
    let remote_descriptor = remote.and_then(|loadable| loadable.content.ready());
    let loading = local.is_none()
        && remote.is_some_and(|loadable| matches!(loadable.content, Loadable::Loading));
    let error = remote.and_then(|loadable| match &loadable.content {
        Loadable::Err(error) => Some(error.to_string()),
        _ => None,
    });
    let update_available = local
        .zip(remote_descriptor)
        .is_some_and(|(installed, latest)| {
            installed.transport_url == latest.transport_url
                && installed.manifest.id == latest.manifest.id
                && latest.manifest.version > installed.manifest.version
        });
    let latest_version =
        remote_descriptor.map(|descriptor| descriptor.manifest.version.to_string());
    let descriptor = local.or(remote_descriptor);
    let Some(descriptor) = descriptor else {
        return Some(AddonDetailsView {
            transport_url,
            loading,
            error,
            ..Default::default()
        });
    };
    let manifest = &descriptor.manifest;
    let installed = model.ctx.profile.addons.iter().any(|addon| {
        crate::community_addons::addon_matches(
            addon.transport_url.as_str(),
            selected.transport_url.as_str(),
        )
    });
    let configuration_url =
        if manifest.behavior_hints.configurable || manifest.behavior_hints.configuration_required {
            let candidate = transport_url.replace("manifest.json", "configure");
            crate::community_addons::validate_configuration_url(&transport_url, &candidate)
                .ok()
                .map(|url| url.to_string())
        } else {
            None
        };
    Some(AddonDetailsView {
        transport_url,
        name: manifest.name.clone(),
        version: manifest.version.to_string(),
        description: manifest.description.clone().unwrap_or_default(),
        logo: manifest.logo.as_ref().map(ToString::to_string),
        types: manifest.types.clone(),
        resources: manifest
            .resources
            .iter()
            .map(manifest_resource_label)
            .collect(),
        catalogs: manifest
            .catalogs
            .iter()
            .map(|catalog| {
                format!(
                    "{} ({})",
                    catalog.name.as_deref().unwrap_or(catalog.id.as_str()),
                    catalog.r#type
                )
            })
            .collect(),
        installed,
        local: local.is_some(),
        update_available,
        latest_version,
        configuration_required: manifest.behavior_hints.configuration_required,
        configurable: manifest.behavior_hints.configurable,
        configuration_url,
        loading: false,
        error: None,
    })
}

pub fn prettify_extra_name(name: &str) -> String {
    let mut label = name.replace(['_', '-'], " ");
    if let Some(first) = label.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(json: serde_json::Value) -> MetaItemPreview {
        serde_json::from_value(json).expect("valid MetaItemPreview fixture")
    }

    #[test]
    fn media_card_from_preview_extracts_imdb_rating_and_artwork() {
        let item = preview(serde_json::json!({
            "id": "tt0133093",
            "type": "movie",
            "name": "The Matrix",
            "poster": "https://images.metahub.space/poster/small/tt0133093/img",
            "background": "https://images.metahub.space/background/medium/tt0133093/img",
            "logo": "https://images.metahub.space/logo/medium/tt0133093/img",
            "description": "A hacker learns the truth.",
            "releaseInfo": "1999",
            "imdbRating": "8.7",
            "posterShape": "landscape"
        }));
        let card = MediaCard::from_preview(&item);
        assert_eq!(card.id, "tt0133093");
        assert_eq!(card.name, "The Matrix");
        assert_eq!(card.imdb_rating.as_deref(), Some("8.7"));
        assert_eq!(
            card.logo.as_deref(),
            Some("https://images.metahub.space/logo/medium/tt0133093/img")
        );
        assert_eq!(card.poster_shape, PosterShapeView::Landscape);
        assert!(card.background.is_some());
        assert_eq!(card.progress, None);
        assert!(!card.can_play);
    }

    #[test]
    fn hero_prefers_first_ready_item_with_background() {
        let no_art = preview(serde_json::json!({"id": "1", "type": "movie", "name": "No Art"}));
        let with_art = preview(serde_json::json!({
            "id": "2", "type": "movie", "name": "With Art",
            "background": "https://example.com/art.jpg"
        }));
        let snapshot = AppSnapshot {
            catalogs: vec![
                CatalogSnapshot {
                    id: "a".to_owned(),
                    title: "A".to_owned(),
                    state: CatalogState::Ready(vec![MediaCard::from_preview(&no_art)]),
                    ..Default::default()
                },
                CatalogSnapshot {
                    id: "b".to_owned(),
                    title: "B".to_owned(),
                    state: CatalogState::Ready(vec![MediaCard::from_preview(&with_art)]),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(snapshot.hero().expect("hero").name, "With Art");
    }

    #[test]
    fn hero_slides_are_unique_with_background_and_bounded() {
        let mut items = Vec::new();
        for index in 0..10 {
            items.push(MediaCard::from_preview(&preview(serde_json::json!({
                "id": format!("item-{index}"),
                "type": "movie",
                "name": format!("Item {index}"),
                "background": format!("https://example.com/{index}.jpg")
            }))));
        }
        // Duplicate the first item in a second row: it must not repeat.
        items.push(items[0].clone());
        let catalogs = vec![CatalogSnapshot {
            index: 0,
            id: "a".to_owned(),
            title: "A".to_owned(),
            state: CatalogState::Ready(items),
            ..Default::default()
        }];
        let slides = project_hero_slides(&catalogs);
        assert_eq!(slides.len(), HERO_SLIDE_LIMIT);
        assert_eq!(slides[0].id, "item-0");
        assert_eq!(slides[5].id, "item-5");
    }

    #[test]
    fn catalog_name_index_is_empty_without_addons() {
        assert!(catalog_name_index(&[]).is_empty());
    }

    #[test]
    fn extra_names_are_prettified_like_the_slint_client() {
        assert_eq!(prettify_extra_name("release_year"), "Release year");
        assert_eq!(prettify_extra_name("imdb-rating"), "Imdb rating");
        assert_eq!(prettify_extra_name(""), "");
    }

    #[test]
    fn projected_links_filter_categories_and_trailers_resolve_urls() {
        let item = preview(serde_json::json!({
            "id": "tt1",
            "type": "movie",
            "name": "Links",
            "links": [
                {"name": "Sci-Fi", "category": "genres", "url": "https://example.com/genre"},
                {"name": "Keanu Reeves", "category": "actors", "url": "https://example.com/actor"},
                {"name": "Lana Wachowski", "category": "directors", "url": "https://example.com/director"},
                {"name": "Person", "category": "writers", "url": "https://example.com/writer"}
            ],
            "trailerStreams": [
                {"ytId": "abc123"},
                {"url": "https://example.com/trailer.mp4"}
            ]
        }));
        assert_eq!(projected_links(&item, &["genre", "genres"]), vec!["Sci-Fi"]);
        assert_eq!(
            projected_links(&item, &["actor", "actors", "cast"]),
            vec!["Keanu Reeves"]
        );
        assert_eq!(
            projected_links(&item, &["director", "directors"]),
            vec!["Lana Wachowski"]
        );
        assert_eq!(
            trailer_url(&item.trailer_streams).as_deref(),
            Some("https://www.youtube.com/watch?v=abc123")
        );
    }

    #[test]
    fn library_details_video_id_prefers_progress_for_continue_watching() {
        assert_eq!(
            library_details_video_id(Some("s1e2"), 10, Some("s1e1"), false),
            Some("s1e2")
        );
        assert_eq!(
            library_details_video_id(Some("s1e2"), 0, Some("s1e1"), false),
            Some("s1e1")
        );
        assert_eq!(
            library_details_video_id(Some("s1e2"), 10, Some("s1e1"), true),
            Some("s1e1")
        );
    }

    #[test]
    fn discover_snapshot_defaults_are_capitalized_and_empty() {
        let discover = DiscoverSnapshot::default();
        assert!(discover.active_type.is_empty());
        assert!(!discover.has_next_page);
        assert!(!discover.selected_addon_installed);
        assert!(discover.preview.is_none());
    }

    #[test]
    fn search_snapshot_defaults_are_consistent() {
        let search = SearchSnapshot::default();
        assert_eq!(search.catalog_count, 0);
        assert!(!search.has_results);
        assert!(search.error.is_none());
    }
}
