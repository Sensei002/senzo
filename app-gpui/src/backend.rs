//! GPUI-facing service host.
//!
//! Owns the Tokio runtime, opens SENZO's existing local database, hydrates the
//! real Stremio core buckets, constructs the same `AppModel` used by the Slint
//! frontend, and projects immutable snapshots to the GPUI entity.

use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::Context as _;
use core_env::DesktopEnv;
use futures::StreamExt as _;
use stremio_core::{
    constants::{
        DISMISSED_EVENTS_STORAGE_KEY, LIBRARY_RECENT_STORAGE_KEY, LIBRARY_STORAGE_KEY,
        NOTIFICATIONS_STORAGE_KEY, PROFILE_STORAGE_KEY, SEARCH_HISTORY_STORAGE_KEY,
        STREAMING_SERVER_URLS_STORAGE_KEY, STREAMS_STORAGE_KEY,
    },
    models::{
        calendar::Calendar,
        catalog_with_filters::CatalogWithFilters,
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
        player::Player,
        streaming_server::StreamingServer,
    },
    runtime::{
        Env as _, Runtime as CoreRuntime, RuntimeAction,
        msg::{
            Action, ActionCatalogWithFilters, ActionCatalogsWithExtra, ActionCtx,
            ActionLibraryWithFilters, ActionLoad, ActionSearch,
        },
    },
    types::{
        addon::{Descriptor, ExtraValue, ResourcePath},
        events::DismissedEventsBucket,
        library::LibraryBucket,
        notifications::NotificationsBucket,
        profile::Profile,
        resource::MetaItemPreview,
        search_history::SearchHistoryBucket,
        server_urls::ServerUrlsBucket,
        streams::StreamsBucket,
    },
};
use tokio::{
    runtime::{Builder, Runtime as TokioRuntime},
    sync::watch,
};

use crate::services::{
    model::{AppModel, AppModelField},
    snapshot::{AppSnapshot, build_snapshot},
};

static SERVICE_RUNTIME: OnceLock<TokioRuntime> = OnceLock::new();
static SEARCH_GENERATION: OnceLock<Arc<AtomicU64>> = OnceLock::new();

/// Typed user intents dispatched from GPUI views to the real core runtime.
#[derive(Clone, Debug)]
pub enum ServiceCommand {
    ReloadBoard,
    LocalSearchChanged(String),
    SubmitSearch(String),
    SearchNextPage,
    SelectDiscoverType(usize),
    SelectDiscoverTypeByValue(String),
    SelectDiscoverGenre(String),
    SelectDiscoverCatalog(usize),
    SelectDiscoverExtra {
        extra_index: usize,
        option_index: usize,
    },
    ReloadDiscover,
    DiscoverNextPage,
    ClearSearch,
    OpenDetails {
        id: String,
        media_type: String,
        video_id: Option<String>,
    },
    CloseDetails,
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
    SelectLibraryType(usize),
    SelectLibrarySort(usize),
    LibraryNextPage,
    CalendarOpen,
    CalendarPrev,
    CalendarNext,
}

pub struct BackendHandle {
    runtime: CoreRuntime<DesktopEnv, AppModel>,
    pub snapshots: watch::Receiver<AppSnapshot>,
}

impl BackendHandle {
    /// Dispatches a typed UI intent on the service runtime so the GPUI render
    /// thread never performs model updates or core I/O.
    pub fn send(&self, command: ServiceCommand) {
        let runtime = self.runtime.clone();
        let Some(service_runtime) = SERVICE_RUNTIME.get() else {
            return;
        };
        service_runtime.spawn(async move { dispatch_command(&runtime, command).await });
    }

    /// Re-requests the Board catalogs from the live core runtime. Used by the
    /// Home refresh affordance and as a real retry path after network errors.
    pub fn reload_board(&self) {
        self.send(ServiceCommand::ReloadBoard);
    }
}

async fn dispatch_command(core: &CoreRuntime<DesktopEnv, AppModel>, command: ServiceCommand) {
    match command {
        ServiceCommand::ReloadBoard => {
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Board),
                action: Action::Unload,
            });
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Board),
                action: Action::Load(ActionLoad::CatalogsWithExtra(CatalogsWithExtraSelected {
                    r#type: None,
                    extra: vec![],
                })),
            });
            // Catalogs start as content: None and only fetch once a range is
            // requested (the Slint frontend does this from its visibility
            // loader). Request the full board range for the Home slice.
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Board),
                action: Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(
                    0..usize::MAX,
                )),
            });
        }
        ServiceCommand::LocalSearchChanged(query) => {
            let Some(generation) = SEARCH_GENERATION.get() else {
                return;
            };
            let current = generation.fetch_add(1, Ordering::AcqRel) + 1;
            tokio::time::sleep(Duration::from_millis(250)).await;
            if generation.load(Ordering::Acquire) != current {
                return;
            }
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::LocalSearch),
                action: Action::Search(ActionSearch::Search {
                    search_query: query,
                    max_results: 5,
                }),
            });
        }
        ServiceCommand::SubmitSearch(query) => {
            if let Some(generation) = SEARCH_GENERATION.get() {
                generation.fetch_add(1, Ordering::AcqRel);
            }
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Search),
                action: Action::Unload,
            });
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Search),
                action: Action::Load(ActionLoad::CatalogsWithExtra(CatalogsWithExtraSelected {
                    r#type: None,
                    extra: vec![ExtraValue {
                        name: "search".to_owned(),
                        value: query,
                    }],
                })),
            });
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Search),
                action: Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(
                    0..usize::MAX,
                )),
            });
        }
        ServiceCommand::SearchNextPage => {
            let count = core
                .model()
                .ok()
                .map(|model| model.search.catalogs.len())
                .unwrap_or_default();
            if count > 0 {
                core.dispatch(RuntimeAction {
                    field: Some(AppModelField::Search),
                    action: Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(0..count)),
                });
            }
        }
        ServiceCommand::SelectDiscoverType(index) => {
            let request = core.model().ok().and_then(|model| {
                model
                    .discover
                    .selectable
                    .types
                    .get(index)
                    .map(|option| option.request.clone())
            });
            if let Some(request) = request {
                core.dispatch(RuntimeAction {
                    field: None,
                    action: Action::Load(ActionLoad::CatalogWithFilters(Some(
                        stremio_core::models::catalog_with_filters::Selected { request },
                    ))),
                });
            }
        }
        ServiceCommand::SelectDiscoverTypeByValue(value) => {
            let index = core.model().ok().and_then(|model| {
                model
                    .discover
                    .selectable
                    .types
                    .iter()
                    .position(|option| option.r#type == value)
            });
            if let Some(index) = index {
                dispatch_command(core, ServiceCommand::SelectDiscoverType(index)).await;
            }
        }
        ServiceCommand::SelectDiscoverGenre(value) => {
            let indices = core.model().ok().and_then(|model| {
                model
                    .discover
                    .selectable
                    .extra
                    .iter()
                    .position(|extra| extra.name == "genre")
                    .and_then(|extra_index| {
                        model.discover.selectable.extra[extra_index]
                            .options
                            .iter()
                            .position(|option| option.value.as_deref() == Some(value.as_str()))
                            .map(|option_index| (extra_index, option_index))
                    })
            });
            if let Some((extra_index, option_index)) = indices {
                dispatch_command(
                    core,
                    ServiceCommand::SelectDiscoverExtra {
                        extra_index,
                        option_index,
                    },
                )
                .await;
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
                core.dispatch(RuntimeAction {
                    field: None,
                    action: Action::Load(ActionLoad::CatalogWithFilters(Some(
                        stremio_core::models::catalog_with_filters::Selected { request },
                    ))),
                });
            }
        }
        ServiceCommand::SelectDiscoverExtra {
            extra_index,
            option_index,
        } => {
            let request = core.model().ok().and_then(|model| {
                model
                    .discover
                    .selectable
                    .extra
                    .get(extra_index)
                    .and_then(|extra| extra.options.get(option_index))
                    .map(|option| option.request.clone())
            });
            if let Some(request) = request {
                core.dispatch(RuntimeAction {
                    field: None,
                    action: Action::Load(ActionLoad::CatalogWithFilters(Some(
                        stremio_core::models::catalog_with_filters::Selected { request },
                    ))),
                });
            }
        }
        ServiceCommand::ReloadDiscover => {
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Discover),
                action: Action::Unload,
            });
            core.dispatch(RuntimeAction {
                field: None,
                action: Action::Load(ActionLoad::CatalogWithFilters(None)),
            });
        }
        ServiceCommand::ClearSearch => {
            if let Some(generation) = SEARCH_GENERATION.get() {
                generation.fetch_add(1, Ordering::AcqRel);
            }
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Search),
                action: Action::Unload,
            });
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::LocalSearch),
                action: Action::Search(ActionSearch::Search {
                    search_query: String::new(),
                    max_results: 5,
                }),
            });
        }
        ServiceCommand::DiscoverNextPage => {
            core.dispatch(RuntimeAction {
                field: None,
                action: Action::CatalogWithFilters(ActionCatalogWithFilters::LoadNextPage),
            });
        }
        ServiceCommand::OpenDetails {
            id,
            media_type,
            video_id,
        } => {
            let meta_path = ResourcePath {
                resource: "meta".to_owned(),
                r#type: media_type.clone(),
                id,
                extra: vec![],
            };
            let stream_path = video_id
                .filter(|value| !value.is_empty())
                .map(|id| ResourcePath {
                    resource: "stream".to_owned(),
                    r#type: media_type,
                    id,
                    extra: vec![],
                });
            core.dispatch(RuntimeAction {
                field: None,
                action: Action::Load(ActionLoad::MetaDetails(
                    stremio_core::models::meta_details::Selected {
                        meta_path,
                        stream_path,
                        guess_stream: true,
                    },
                )),
            });
        }
        ServiceCommand::CloseDetails => {
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::MetaDetails),
                action: Action::Unload,
            });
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
                    model
                        .meta_details
                        .meta_items
                        .iter()
                        .find_map(|resource| resource.content.as_ref().and_then(Loadable::ready))
                        .filter(|meta| meta.preview.id == id)
                        .map(|meta| meta.preview.clone())
                        .or_else(|| {
                            model
                                .discover
                                .catalog
                                .iter()
                                .find_map(|page| {
                                    page.content
                                        .as_ref()
                                        .and_then(Loadable::ready)
                                        .and_then(|items| items.iter().find(|item| item.id == id))
                                })
                                .cloned()
                        })
                        .map(Decision::Add)
                        .or_else(|| {
                            // Fall back to a preview built from the card the user
                            // clicked when no full metadata response is loaded.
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
                Some(Decision::Remove(id)) => core.dispatch(RuntimeAction {
                    field: None,
                    action: Action::Ctx(ActionCtx::RemoveFromLibrary(id)),
                }),
                Some(Decision::Add(preview)) => core.dispatch(RuntimeAction {
                    field: None,
                    action: Action::Ctx(ActionCtx::AddToLibrary(preview)),
                }),
                None => {}
            }
        }
        ServiceCommand::ToggleWatched { id, watched } => {
            core.dispatch(RuntimeAction {
                field: None,
                action: Action::Ctx(ActionCtx::LibraryItemMarkAsWatched {
                    id,
                    is_watched: watched,
                }),
            });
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
                core.dispatch(RuntimeAction {
                    field: None,
                    action: Action::Load(ActionLoad::LibraryWithFilters(LibrarySelected {
                        request,
                    })),
                });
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
                core.dispatch(RuntimeAction {
                    field: None,
                    action: Action::Load(ActionLoad::LibraryWithFilters(LibrarySelected {
                        request,
                    })),
                });
            }
        }
        ServiceCommand::LibraryNextPage => {
            core.dispatch(RuntimeAction {
                field: None,
                action: Action::LibraryWithFilters(ActionLibraryWithFilters::LoadNextPage),
            });
        }
        ServiceCommand::CalendarOpen => {
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Calendar),
                action: Action::Load(ActionLoad::Calendar(None)),
            });
        }
        ServiceCommand::CalendarPrev => {
            let selected = core
                .model()
                .ok()
                .map(|model| model.calendar.selectable.prev.clone());
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Calendar),
                action: Action::Load(ActionLoad::Calendar(selected)),
            });
        }
        ServiceCommand::CalendarNext => {
            let selected = core
                .model()
                .ok()
                .map(|model| model.calendar.selectable.next.clone());
            core.dispatch(RuntimeAction {
                field: Some(AppModelField::Calendar),
                action: Action::Load(ActionLoad::Calendar(selected)),
            });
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
    let _ = SEARCH_GENERATION.set(Arc::new(AtomicU64::new(0)));
    let service_runtime = SERVICE_RUNTIME
        .get()
        .expect("service runtime was just installed");
    core_env::install_runtime_handle(service_runtime.handle().clone());
    let (core, snapshots) = service_runtime.block_on(initialize_services())?;
    Ok(BackendHandle {
        runtime: core,
        snapshots,
    })
}

async fn initialize_services() -> anyhow::Result<(
    CoreRuntime<DesktopEnv, AppModel>,
    watch::Receiver<AppSnapshot>,
)> {
    let paths = senzo_storage::paths::initialize()
        .context("could not initialize the SENZO application data directory")?;
    senzo_storage::db::init_db(paths.database())
        .await
        .context("could not open the existing SENZO local database")?;

    let credential_store: Arc<dyn credential_store::CredentialStore> =
        Arc::new(credential_store::PlatformCredentialStore::default());
    core_env::install_credential_store(credential_store);

    let (profile_id, profile_name, profile_count) = load_active_profile().await?;
    core_env::set_active_profile_scope(profile_id);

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
            eprintln!("could not clear legacy Stremio session from the local profile: {error}");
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

    let (core, mut events) = CoreRuntime::<DesktopEnv, AppModel>::new(model, all_effects, 1000);
    let initial_snapshot = match core.model() {
        Ok(model) => build_snapshot(&model, &profile_name, profile_count),
        Err(_) => AppSnapshot {
            profile_name: profile_name.clone(),
            profile_count,
            ..Default::default()
        },
    };
    let (snapshot_tx, snapshot_rx) = watch::channel(initial_snapshot);

    let event_runtime = core.clone();
    let event_profile_name = profile_name.clone();
    tokio::spawn(async move {
        while events.next().await.is_some() {
            let snapshot = match event_runtime.model() {
                Ok(model) => build_snapshot(&model, &event_profile_name, profile_count),
                Err(_) => break,
            };
            if snapshot_tx.send(snapshot).is_err() {
                break;
            }
        }
    });

    dispatch_initial_loads(&core);
    Ok((core, snapshot_rx))
}

fn dispatch_initial_loads(core: &CoreRuntime<DesktopEnv, AppModel>) {
    core.dispatch(RuntimeAction {
        field: None,
        action: Action::Load(ActionLoad::CatalogWithFilters(None)),
    });
    core.dispatch(RuntimeAction {
        field: Some(AppModelField::Board),
        action: Action::Load(ActionLoad::CatalogsWithExtra(CatalogsWithExtraSelected {
            r#type: None,
            extra: vec![],
        })),
    });
    // Load the catalogs created by the previous action. Without this range
    // request the core leaves every Board catalog at `content: None`.
    core.dispatch(RuntimeAction {
        field: Some(AppModelField::Board),
        action: Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(0..usize::MAX)),
    });
    core.dispatch(RuntimeAction {
        field: Some(AppModelField::LocalSearch),
        action: Action::Load(ActionLoad::LocalSearch),
    });
    core.dispatch(RuntimeAction {
        field: None,
        action: Action::Load(ActionLoad::LibraryWithFilters(LibrarySelected {
            request: LibraryRequest {
                r#type: None,
                sort: Sort::LastWatched,
                page: Default::default(),
            },
        })),
    });
    core.dispatch(RuntimeAction {
        field: None,
        action: Action::Load(ActionLoad::InstalledAddonsWithFilters(InstalledSelected {
            request: InstalledAddonsRequest { r#type: None },
        })),
    });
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
            eprintln!("startup storage bucket '{key}' could not be read: {error}");
            None
        }
    }
}
