> **Status:** Complete - this is the Slint feature inventory, behavior map, and reference-screenshot audit. GPUI implementation status below is reconciled to `dev-gpui` through pushed `f227fa6` (green CI `52458449821`) plus the current local M10/M11 completion pass (embedded `stream-server` startup/shutdown in GPUI backend, Appearance settings section with theme preset/export/import/reset JSON). The milestone roadmap in `docs/WINDOWS-GPUI-MIGRATION.md` is authoritative if details change.
> **Original audit baseline:** `dev-gpui` at `a3b4d28` (code snapshot equivalent to the green CI baseline `4066f6997b6bfabe52c918160634210be0315fa5`, run `52079040405`); this is a historical audit baseline, not the current implementation snapshot.
> **Reference implementation:** the existing Slint desktop app (`app/`) remains the behavioral and visual source of truth until the GPUI cutover is approved.

This audit records what the existing Windows SENZO application does and where its behavior lives. It also summarizes the GPUI port as of the reconciliation commit above. Use the migration roadmap for milestone definitions, completion criteria, and the latest CI state.

## 1. Method and current limitation

Inspected directly:

- `app/ui/app.slint`, `app/ui/theme.slint`, every page in `app/ui/pages/`, and every reusable component in `app/ui/components/`.
- `app/src/main.rs`, `navigation.rs`, `callbacks.rs`, `event_loop.rs`, `app_model.rs`, `models/*`, `playback.rs`, `mpv_integration.rs`, `downloads.rs`, `profiles.rs`, `shortcuts.rs`, `direct_sources/*`, `plugin_runtime/*`, `nuvio_plugins`/`plugins.rs`, `tray/*`, `single_instance.rs`, `deep_link.rs`, `updater.rs`, `backup.rs`, `secure_settings.rs`, `media_session.rs`, `taskbar_media.rs`, `discord.rs`, `integrations.rs`, `runtime_host.rs`.
- `core-env/`, `playback-mpv/`, `senzo-storage/`, and the GPUI package `app-gpui/`.

**Reference screenshots:** `docs/reference-gpui/` contains Board (1280×720, 1366×768, 1920×1080), Discover, Library, Calendar, Add-ons, and Settings captures at 1366×768. The general capture procedure is recorded in §11 for additional states.

## 2. Navigation and route map

The Slint shell keeps a root tab plus a route stack (`app/src/navigation.rs`).

| Tab index | Tab | Slint page | Core model / source |
|---|---|---|---|
| 0 | Board (Home) | `pages/board.slint` | `board: CatalogsWithExtra`, `continue_watching_preview`, `ctx.profile.addons` |
| 1 | Discover | `pages/discover.slint` | `discover: CatalogWithFilters<MetaItemPreview>` |
| 2 | Library | `pages/library.slint` | `library: LibraryWithFilters<NotRemovedFilter>`, `continue_watching: LibraryWithFilters<ContinueWatchingFilter>`, local media |
| 3 | Add-ons | `pages/addons.slint` | `installed_addons: InstalledAddonsWithFilters`, `remote_addons: CatalogWithFilters<Descriptor>`, `addon_details: AddonDetails`, community add-on catalog |
| 4 | Settings | `pages/settings.slint` | `ctx.profile.settings`, `streaming_server`, app config, secure settings, integrations, updater, logs |
| 5 | Calendar | `pages/calendar.slint` | `calendar: Calendar` |
| 6 | Search (route) | `pages/search.slint` | `search: CatalogsWithExtra`, `local_search: LocalSearch` |
| 7 | Downloads | `pages/downloads.slint` | `downloads::DownloadManager`, local library |
| 8 | Movies | `pages/discover.slint` (Discover with `type=movie`) | `discover` |
| 9 | Shows | Discover with `type=series` | `discover` |
| 10 | Anime | Discover with `type=anime` | `discover` |
| 11 | Kids | Discover with `type=movie` + `genre=Family` | `discover` |
| 12 | Plugins | `pages/plugins.slint` | `plugin_runtime/*`, `plugins.rs`, `nuvio_plugins.rs`, provider repositories |
| — | Details (route) | `pages/details.slint` | `meta_details: MetaDetails`, `player: Player`, `playback::PlaybackSelections` |
| — | Player (route) | `pages/player.slint` | `player: Player`, `mpv_integration.rs`, `playback-mpv` |
| — | Direct Sources | `pages/direct_sources.slint` (overlay/page) | `direct_sources/*` |
| — | Theme Studio | `pages/theme.slint` (overlay tab 10) | `config::AppConfig.theme`, `theme_studio.rs`, `color_picker.rs` |
| — | Add-on details | overlay inside `pages/addons.slint` | `addon_details`, manifest configuration |

`NavigationController` supports `SelectTab`, `OpenSearch`, `OpenDetails`, `OpenAddonDetails`, `SelectDiscoverPreview`, `OpenPlayer`, `Back`, `Forward` with history entries, `discover_preview_id` tracking, and a route revision counter (`navigation.rs`). Details presentation can be `Preview` or `Full`.

### GPUI navigation status

- Responsive horizontal tab rail exposes Board, Discover, Library, Calendar, Add-ons, Plugins, Downloads, and Settings; compact windows abbreviate visible labels while preserving full accessible names. The Plugins tab hosts Nuvio-compatible plugin repository/provider management and Direct Sources management; the Downloads tab hosts the download queue and local media library controls, and the Library page also surfaces local media roots/scan/play actions.
- Tab and Shift-Tab keyboard navigation, focus-visible outlines, keyboard activation for focusable controls, and route history Back/Forward are implemented. Discover category chips cover All, Movies, Shows, Anime, and Kids. Search, Details, Player, and Add-on Details are implemented routes.
- The shell includes toasts, modals, profile controls/PIN prompts, fullscreen/close-player shortcuts, command palette, onboarding, and rebindable shortcut settings.
- Backup/restore, diagnostics export, manifest update check/download+verify/stage+launch-on-quit, restart, and deep-link/startup command forwarding are implemented. Discord Rich Presence toggle/activity sync, minimal Win32 tray icon/menu, taskbar thumbnail play/pause+progress, and SMTC/media-key integration (title/album/poster metadata + best-effort local cover cache) are wired. Crash-report upload is manual and also auto-attempted on next startup when a crash marker exists and `SENZO_CRASH_REPORT_ENDPOINT` is configured (no default endpoint). Full Theme Studio/custom window chrome editor and real Windows installer/update validation remain follow-ups.

## 3. Page inventory

### 3.1 Board / Home (`pages/board.slint`, 582 lines)

- Cinematic hero carousel (max 6 titles with backdrop artwork, logo, release info, IMDb rating, play/details actions, auto-rotation/motion).
- Continue Watching shelf: play, remove/dismiss, see-all.
- Catalog shelves: title, loading skeleton, error state, poster cards with progress/checkmark/new-video badges, see-all navigation, lazy catalog visibility loading (`board-catalog-visible`), poster requests.
- Streaming-server warning banner with dismiss/reload/open-settings actions.
- Console/remote navigation mode (`console-mode`, move/activate tokens).
- Projection logic: `app/src/models/board.rs` (`sync`, fingerprinting, catalog-name index, hero projection, continue-watching mapping).
- **GPUI status:** implemented with real Board catalogs, a rotating hero carousel (including pause-on-hover), Continue Watching actions, poster artwork, lazy catalog-range loading, See all/details navigation, refresh, and loading/empty/error states. The streaming-server warning offers retry and dismissal actions. Large-catalog scrolling/virtualization and console/remote-navigation parity still need performance validation or implementation.

### 3.2 Discover / Movies / Shows / Anime / Kids (`pages/discover.slint`, 545 lines)

- Type filter (movie/series/anime), catalog selector, genre selector, extra filters, sort/filter drawers, selected filter chips, pagination (`discover-load-next-page`), poster grid with configurable column count.
- Preview panel actions: play preview, toggle library, toggle watched, play trailer, install selected add-on, metadata filter selection, open add-ons.
- State: `app/src/models/discover.rs`, `catalog_with_filters.rs`.
- **GPUI status:** implemented with real catalog data, category routes (Movies, Shows, Anime, Kids), type/catalog/genre/extra filters, sorting, selected-filter presentation, poster grid, pagination, metadata preview, and empty/error states. See M6 in the migration roadmap for remaining acceptance criteria.

### 3.3 Search (`pages/search.slint`, 163 lines + `components/search.slint`)

- Global search box with debounce, suggestions, submit, result shelves across connected catalogs, local search results, result count, loading state, empty state, open add-ons affordance.
- State: `app/src/models/search.rs`, `catalogs_with_extra.rs` (`Selected { extra: search }`), `local_search.rs`.
- **GPUI status:** implemented global/local search with debounced suggestions, catalog result shelves, metadata lookup, per-catalog pagination, result navigation, and empty/error states.

### 3.4 Details (`pages/details.slint`, 1260 lines)

- Movie/series metadata: backdrop, poster, logo, title, description, release info, runtime, genres, IMDb/ratings links, cast/crew/attribution links, trailers.
- Library toggle, watched toggle, notifications toggle, share/social prompt, copy links.
- Seasons selector, episode list, episode search, episode watched toggle, manual episode selection, next-episode behavior.
- Stream selection drawer: provider grouping/filter, ranking mode (Smart/Quality/Smallest/Seeders/Original), show-filtered toggle, seeders/quality/source badges, reload sources, copy stream/magnet/download link, download action, play action, play-best.
- In-stream view and error/loading states.
- State: `app/src/models/details.rs`, `meta_details.rs`, `playback.rs`, `stream_ranking`, `integrations.rs`, `nuvio_plugins.rs`, `direct_sources`.
- **GPUI status:** data-backed details are implemented for movie/series metadata, artwork, cast/crew, spoiler control, Library and watched actions, seasons/episode search, stream filtering/selection, Copy link, and Play handoff. Advanced stream-detail controls and some player-adjacent workflows remain part of M10.

### 3.5 Library (`pages/library.slint`, 259 lines)

- Type filter (All/Movie/Series), sort (Last Watched/Name/Added), search, continue-watching mode, paged poster grid, remove item, watched toggle, play item, dismiss notification, open Discover.
- Local media section: add root folder, rescan, local rows, play local file, root path/scan status.
- State: `app/src/models/library.rs`, `library_with_filters.rs`, `local_library.rs`.
- **GPUI status:** Library and Calendar are implemented with real profile-scoped data, type/sort filters, watched/remove actions, paging, month navigation, and details navigation. Local media roots/scanning/indexing/playback are implemented in GPUI and surfaced in both the Downloads tab (`pages/settings.rs::render_downloads`) and the Library page local-media section.

### 3.6 Calendar (`pages/calendar.slint`, 256 lines)

- Month navigation (previous/next), calendar grid with per-day media items, item selection opens details/player.
- State: `app/src/models/calendar.rs`.
- **GPUI status:** Calendar is present as a primary navigation destination with month navigation and media-item/details navigation.

### 3.7 Add-ons (`pages/addons.slint`, 961 lines)

- Installed add-ons list: enable/disable, uninstall, configure, share, drag-reorder, open details, search/filter, pagination.
- Add-on details: manifest info, resources/catalogs, configuration required/configurable, install feedback.
- Community add-ons catalog: sort, category, adult unlock via owner PIN, paging, install.
- Share/social actions.
- State: `app/src/models/addons.rs`, `community_addons.rs`, `installed_addons_with_filters.rs`, `addon_details.rs`.
- **GPUI status:** Add-ons workflow is implemented: installed/remote catalog views, install by URL, uninstall, upgrade, per-profile reorder controls, add-on details/resource information, and protected-add-on badges. This local pass adds a real stremio-addons.net Directory tab (search/sort/category/pagination/loading/error/retry/installed status), configure/open-config flow with HTTPS+host validation, and configured-manifest identity/host matching in install/detail projection. Still needs owner-PIN NSFW unlock UI, end-to-end real configured-manifest install QA, and full desktop parity QA.

### 3.8 Plugins (`pages/plugins.slint`, 799 lines)

- Repository management (add/refresh/remove/enable), provider list per repository, provider filter/query, group toggles, enable/disable, test provider, provider settings edit/save, refresh all, remove, error/feedback states.
- State: `app/src/plugins.rs`, `plugin_runtime/*`, `nuvio_plugins.rs`.
- **GPUI status:** implemented in the Plugins tab: repository add/refresh/remove/enable, provider list/grouping/filter, provider enable/disable, test, refresh, and provider settings persisted through the OS credential vault. This local pass adds per-repo Enable all / Disable all, global Enable all / Disable all sources, manifest-disabled blocking/count feedback, provider search + type/enabled/repo filters, grouped/flat counts, and busy guards for refresh/test actions. The Nuvio-compatible QuickJS plugin runtime (`app-gpui/src/plugin_runtime/*`) runs on the service runtime and feeds plugin stream rows into Details with Copy/Play/Download. Manual QA of malformed responses/timeouts/cancellation and reported plugin-stream playback remains (M8).

### 3.9 Direct Sources (`pages/direct_sources.slint`, 659 lines)

- Master enable toggle, built-in provider cards (toggle/validate), custom source CRUD form (id, name, URL, type, content types, formats, enabled, validation error), discovery by domain, add discovered source.
- State: `app/src/direct_sources/*` (archive, commons, custom, discover, matching, net, types).
- **GPUI status:** implemented under Plugins → Direct Sources: master toggle, built-in provider cards with toggle/validate, custom M3U/JSON source CRUD and validation, domain-restricted robots.txt-aware discovery, HTTPS/private-host guards, and Direct Sources result rows in Details with Copy/Play (headers forwarded to MPV) and Download. Manual desktop QA remains (M8).

### 3.10 Downloads (`pages/downloads.slint`, 208 lines)

- Job list with states: queued, resolving, downloading, paused, completed, failed, cancelled.
- Per-job progress, speed, size, destination; pause/resume/cancel/delete/play/reveal; retry; restart persistence.
- State: `app/src/downloads.rs` (DownloadManager, 2 concurrent workers, bandwidth limit).
- **GPUI status:** implemented in the Downloads tab: persistent per-profile queue, all job states, progress/live speed/size/destination, Pause/Resume/Retry/Cancel/Delete/Play, bandwidth-limit controls, restart recovery, and credential-vault-backed source headers. Local media roots, scan/watcher, indexing (filename episodes, NFO, subtitles), indexed media list, and playback are also surfaced in the Library page. Manual disk/permission/interruption QA remains (M9/M13).

### 3.11 Player (`pages/player.slint`, 3369 lines)

- Full player surface: video area, loading/buffering/error overlays, auto-hiding chrome, play/pause, seek bar with hover time preview/thumbnail timeline, skip, volume/mute, speed, fullscreen, next episode, audio track selection, primary + secondary subtitle tracks, subtitle delay/size/offset, audio delay, chapters, stats for nerds/diagnostics, shader/preset selection, HDR/hardware-decoding indicators, spatial audio/Omniphony settings, cast devices, stream info, subtitles search/loading, binge-watching popup, keyboard shortcuts overlay.
- State: `app/src/playback.rs`, `mpv_integration.rs`, `player_features.rs`, `shaders.rs`, `thumbnail_preview.rs`, `watch_progress.rs`, `playback-mpv/*`.
- **GPUI status (M10 code in progress, physical QA pending):** native in-window MPV playback is implemented using a Win32 child HWND and MPV `vo=gpu`/`wid`; the video surface is docked above a GPUI controls strip because child-window z-order prevents GPUI controls from overlaying it. Implemented controls include play/pause, seek/skip, speed, volume/mute, audio/subtitle track selection, subtitle/audio delay, subtitle size/offset/bold, audio passthrough, HDR mode, spatial-audio mode with status/fallback, shader preset selection, chapters/tracks/stats/stream panels, next-episode button and EOF core-stream advance, fullscreen, shortcuts, watch-progress sync, and seek-bar thumbnail preview runtime/UI. Direct HTTP streams from add-ons, plugin providers, and Direct Sources play with forwarded headers. The GPUI backend starts the embedded stream-server (same default local endpoint/storage as Slint) and shuts it down on quit; torrent/magnet/archive/plugin torrent-infohash streams resolve through the streaming-server URL path. This local pass fixes fullscreen/ESC UX: ESC exits fullscreen reliably using actual window state, fullscreen shows explicit `Back (Esc)` / primary `Exit fullscreen (Esc)` controls, and leaving/closing player clears fullscreen. Still missing physical Windows QA and parity gaps: torrent/archive playback validation, subtitle loading/search polish, secondary subtitle track selection, full main-branch control-surface parity within the embedded-HWND constraint, DPI 100/125/150% matrix, explicit device-loss testing, and end-to-end playback/device validation (M13).

### 3.12 Settings (`pages/settings.slint`, 1912 lines)

- Sections and controls: application/build versions, hardware acceleration, thumbnail previews, living-room mode, ESC exits fullscreen, motion enabled, pause on minimize, quit on close, play in background, interface/subtitle/audio languages, subtitles (auto-select, font, size, bold, offset, ASS styling, colors), seek durations, next-video popup duration, external player, binge watching, hide spoilers, gamepad support, Discord RPC, TIDB API key + intro/recap/credits/preview toggles, streaming server URLs (add/delete/copy/remote HTTPS/transcode profile), torrent settings (port, seeding, DHT, PEX, LSD, cache size, profile), spatial audio/Omniphony options, profile management, appearance/Theme Studio, backup/restore, diagnostics, logs, updates, shortcuts editor, onboarding.
- State: `config.rs`, `models/settings.rs`, `secure_settings.rs`, `backup.rs`, `diagnostics.rs`, `updater.rs`, `customization.rs`, `theme_studio.rs`.
- **GPUI status:** General, Player, Appearance, Profiles, Shortcuts, and About settings are present; core settings persist; profile create/switch/delete/PIN set-clear/PIN-gated switch are wired to shared storage; search-history clearing is supported. Plugins/Direct Sources and Downloads/local media have their own tabs with real controls. Playback settings expose shader preset and spatial-audio mode controls; subtitle size/bold and audio passthrough are applied to the active MPV session. Shortcuts are rebindable for key actions, and About includes backup/restore, diagnostics export, logs, manual update check/download+install, and restart. Appearance provides theme preset/export/import/reset JSON (`gpui-theme.json`); full hot token editor/custom window chrome remains follow-up because the shell uses static `theme::` constants. Discord Rich Presence toggle/activity sync, minimal Win32 tray, taskbar thumbnail controls, and SMTC/media-key integration (title/album/poster metadata + best-effort local cover cache) are wired. Crash-report upload is manual and auto-attempted on next startup when a crash marker exists and endpoint is configured (no default endpoint). Real Windows installer/update validation and physical QA remain (M13).

### 3.13 Theme Studio (`pages/theme.slint`, 1580 lines)

- Preset selection, per-token color editing, gradient editing, live preview, reset defaults, persisted customization.
- State: `theme_studio.rs`, `color_picker.rs`, `customization.rs`, `theme.slint` tokens.
- **GPUI status:** official SENZO theme tokens are implemented. Settings now includes an Appearance section with preset selection plus theme JSON export/import/reset (`gpui-theme.json`) for parity/control. The interactive live Theme Studio, per-token hot editing, gradient editing, and custom window chrome editor are not yet ported because GPUI still renders static `theme::` constants (M11 follow-up).

## 4. Component inventory (`app/ui/components/`)

| Component | Purpose | GPUI equivalent |
|---|---|---|
| `sidebar.slint` | Primary navigation, narrow icon rail, double-click, accessibility | Responsive horizontal tab rail, compact labels with full accessible names, and Tab/Shift-Tab navigation implemented; physical DPI/keyboard QA tracked in M13 |
| `button.slint`, `chip.slint` | Variants, pressed/hover/disabled/focus states, motion | Common variants now include hover, pressed, keyboard focus-visible, tab stop, and selected states; shared disabled control style is available. Motion polish remains M12 |
| `text_input.slint`, `search.slint`, `select.slint`, `checkbox.slint`, `toggle.slint`, `slider.slint`, `number_input.slint`, `radio_button.slint`, `color_input.slint` | Form controls | Text/search inputs are tab stops with focus-visible and invalid-state styling; toggle/filter controls are implemented per page. The full Slint control inventory (select, number/radio/color inputs) remains outside M4 |
| `media_card.slint`, `media_carousel.slint`, `media_rows.slint`, `hero_carousel.slint`, `horizontal_scroll.slint`, `fallback_image.slint`, `meta_preview.slint`, `meta_row.slint` | Media presentation & shelves | Poster cards, hero carousel, shelf scrolling, artwork loading and metadata previews implemented; large-list virtualization/performance validation pending |
| `loading_placeholders.slint`, `boot_screen.slint`, `transition.slint` | Loading/boot/motion | Startup/error panels and loading skeletons implemented; coherent route/dialog motion system pending |
| `toast.slint`, `feedback.slint`, `overlays.slint` (PopupMenuSurface, ModalDialog, BottomSheet, ContextMenuSurface), `share_prompt.slint`, `event_modal.slint` | Feedback & overlays | Toasts and common modals implemented; remaining specialized dialogs/surfaces pending |
| `command_palette.slint`, `shortcuts.slint`, `hotkey_editor.slint`, `app_debug_menu.slint`, `motion_lab.slint` | Power-user UX | Shortcut reference and core keyboard actions implemented; command palette, full editor, debug/motion tools pending |
| `profile_picker.slint`, `profile_manager.slint`, `onboarding.slint` | Profile & first-run flows | Profile create/switch/delete flows implemented; PIN/role/parental flows and onboarding parity pending |
| `settings_option.slint`, `integrations_manager.slint`, `operations_manager.slint`, `update_banner.slint` | Settings/integrations/ops/updates | Core settings sections implemented; secure settings, integrations, operations and update UX pending |

## 5. Core user workflows to preserve

1. **Startup:** single-instance acquisition → app paths/logging → stale torrent cache cleanup → DB open/migrations → active profile selection (profile picker when needed) → secure settings/integrations → stream-server start → storage hydration → core model construction → initial loads (Board, Discover, Library, Continue Watching, Installed Add-ons, Local search) → window shown.
2. **Profile management:** create (Owner/Standard/Kids), PIN set/verify/authorize owner, role rules, parental rating decisions, profile switching via runtime host rebuild/rollback (`runtime_host.rs`), per-profile settings/storage/library isolation.
3. **Browse & discover:** Home shelves/hero → details preview → library/watched actions; Discover filters/pagination; category tabs (Movies/Shows/Anime/Kids).
4. **Search:** debounced global catalog search + local search, suggestions, submit, result navigation.
5. **Details → streams:** metadata load, season/episode selection, stream resolution across add-ons/plugins/direct sources, ranking/filtering, debrid annotation/restriction, download or play.
6. **Playback:** resolve stream → prepare stream switch → MPV runtime (torrent/embedded server/direct URL) → in-window render → controls/tracks/subtitles/chapters/stats/shaders/HDR → watch-progress updates → next episode → clean shutdown.
7. **Library/Calendar:** add/remove, watched state, continue watching, notifications/dismiss, calendar navigation.
8. **Add-ons/Plugins/Direct Sources:** install/uninstall/reorder/configure, plugin repositories/providers/testing/settings, custom provider CRUD/discovery.
9. **Downloads/local media:** queue, pause/resume/cancel/retry, progress/speed, persistence across restart, local roots/scans/playback.
10. **Settings/theme/backup:** persisted config, secure credentials (OS vault), backup/restore with checksum/encryption, diagnostics export, logs, updates.
11. **Windows integrations:** tray, taskbar/SMTC media controls, Discord Rich Presence, deep links, forwarded startup commands, single instance, updater handoff, crash handler/minidump dialog, custom window style/titlebar.

## 6. Loading / empty / offline / error states

| Surface | Loading | Empty | Error/Offline | Retry |
|---|---|---|---|---|
| Board catalogs | Skeleton rows per shelf | “No catalogs” guidance | Per-catalog error card | Reload catalogs |
| Continue Watching | Hidden until loaded | Section omitted | Falls back to library | Core reload |
| Discover | Skeleton grid | Empty catalog message | Error + retry | Reload request |
| Search | Spinner/skeleton, debounce | “No results” + add-ons hint | Catalog error sections | Resubmit |
| Details | Loading metadata/skeleton | N/A | Error message + reload | Reload metadata/streams |
| Library | Loading rows | Empty library CTA to Discover | Local scan error/status | Reload/rescan |
| Add-ons | Loading list/skeleton | Empty installed/community states | Install/load feedback banner | Refresh |
| Plugins | Loading repositories | Empty repository state | Test/refresh failure feedback | Retry/test |
| Direct Sources | Busy state/status text | No providers/discoveries | Validation/status errors | Validate/retry |
| Downloads | Resolving state | Empty state | Failed job + retry | Retry |
| Player | Buffering/loading overlay | N/A | Playback failure overlay | Retry/close |
| Settings | Version/log loading | N/A | Update/log errors | Refresh/action |
| App startup | Boot screen | N/A | Error banner | Restart/fix |

GPUI now covers loading/empty/error and retry states across the completed Board, Discover, Search, Details and core playback flows; Add-ons, Plugins/Direct Sources, Downloads/local media and Settings also have their own feedback and status states. M8/M9/M10/M11 code paths are implemented (including download retry/bandwidth controls, local-media projection in Library, seek thumbnail preview wiring, embedded streaming-server startup/shutdown, manifest updater, and Appearance JSON preset/export/import/reset). Remaining gaps are physical Windows edge-case QA (torrent/magnet/archive playback, DPI/HDR/device-loss/perf), full hot Theme Studio/custom chrome editing, and real installer/update validation for the manifest updater flow.

## 7. Input, window, and platform behavior

- **Hotkey actions** (`shortcuts.rs`): toggle fullscreen, toggle pause, temporary double speed, seek backward/forward (long/short), volume up/down, toggle mute, subtitle size/delay up/down, speed up/down, toggle subtitles, open subtitles/audio/episodes/speed/stats, next episode, picture-in-picture, capture frame, close overlay/player. Contexts: Global, Player; behaviors: Press, Hold; user-rebindable with conflict detection and reset.
- **Global shortcuts** (`app.slint`): shortcuts modal, gamepad modal, command palette, escape closes overlays, console/remote navigation mode.
- **Focus/accessibility:** accessible names, focus-on-tab-navigation control, keyboard traversal in lists/shelves, pressed/hover/disabled/selected/focus visual states, `focus-outline-size`.
- **Window:** custom title bar/caption colors, resize behavior (narrow sidebar collapses to icon rail), fullscreen restore bounds, minimize/pause rules, quit-on-close vs tray, living-room mode.
- **Drag/drop:** add-on reordering, external drag support (`start_external_drag`), file/folder drop for local media.
- **System integration:** tray menu/panel, SMTC media session + taskbar buttons, Discord RPC, single-instance command forwarding, deep links, updater installer handoff, crash handler helper/dialog. *(GPUI now wires minimal Win32 tray, taskbar thumbnail controls, SMTC/media keys, manifest updater staged-installer handoff, and crash-marker auto-upload when endpoint configured; real Windows validation remains.)*

## 8. Slint coupling and extraction map

**Already framework-neutral (usable by GPUI):**

- `core-env` (`DesktopEnv`: fetch, HTTP cache, Turso profile storage, credential vault, sequential/concurrent executors). `stream-server` is now optional behind the `in-process` feature so GPUI can reuse `DesktopEnv` without the native torrent stack.
- `senzo-storage` (shared DB schema, migrations, settings, logs, paths, local profile tables).
- `credential-store` (OS vault abstraction).
- `stremio-core` models/runtime and the shared `AppModel` composition.
- `playback-mpv` (FFI, actor/controller, events/state, track handling and shutdown) — shared by both frontends. Slint continues to use the OpenGL render-context path; GPUI uses the embedded-window mode (`vo=gpu` + native child HWND) and does not borrow Slint's OpenGL FBO.
- `stream-ranking`, `debrid`, `media-integrations`, `server-connector`, `core-env` HTTP cache.
- Pure logic modules that only need app types untangled: `backup.rs`, `diagnostics.rs`, `secure_settings.rs`, `downloads.rs`, `profiles.rs`, `config.rs`, `direct_sources/*`, `plugin_runtime/*`, `watch_progress.rs`, `customization.rs`, `theme_studio.rs`, `shortcuts.rs` (key parsing/definitions).

**Coupled to Slint (need neutral extraction or GPUI adapters):**

- `app/src/models/*` — projection/sync functions take `MainWindow` and Slint model types; the underlying core models are neutral, so GPUI projects snapshots directly from `AppModel`.
- `app/src/mpv_integration.rs` — the existing Slint OpenGL texture bridge remains Slint-specific; GPUI's separate embedded-HWND host lives in `app-gpui/src/platform/win32.rs` and `app-gpui/src/pages/player.rs`.
- `event_loop.rs`, `callbacks.rs`, `window_events.rs`, `window_hooks.rs`, `window_style.rs` — Slint callbacks/window handles.
- `media_session.rs`, `taskbar_media.rs`, `tray/*` — Slint window/UI types in current signatures; the OS APIs (SMTC, tray) are reusable with a neutral callback/window-handle abstraction.
- `image_cache.rs` — Slint image callbacks; GPUI uses its own `img` + `HttpClient` path (implemented).

**Extraction status:** core runtime and typed services are implemented; the M3 embedded MPV child-HWND path is implemented and manually validated; Add-ons, Plugins (QuickJS runtime + OS-vault provider settings), Direct Sources, downloads, local media, and Settings/profile flows are present in GPUI. Remaining port work is advanced player features (M10), appearance/secure settings/backup/diagnostics and Windows integrations (M11), motion/performance polish (M12), and packaging/cutover (M13).

## 9. Feature parity checklist

| Capability | Slint source | GPUI status at `0baf126` | Milestone |
|---|---|---|---|
| Shared DB + application paths + active profile | `senzo-storage`, `profiles.rs` | Implemented; opens existing SENZO data | M0/M2 |
| Real core runtime + typed service/event facade | `app_model.rs`, `main.rs`, `backend.rs` | Implemented; 96 unit tests pass in green CI run `52252644898` | M2 |
| Home / Board catalogs, hero and shelves | `models/board.rs`, `pages/board.slint` | Implemented with lazy ranges, hero rotation, shelf actions and loading/error states; large-catalog performance validation pending | M5 |
| Discover, categories and global/local search | `models/discover.rs`, `models/search.rs` | Implemented with filters, pagination, debounce, suggestions and real catalog results | M6 |
| Details, episodes, library and calendar | `models/details.rs`, `models/library.rs`, `models/calendar.rs` | Implemented core workflows, including episode selection, library/watched actions and calendar navigation | M7 |
| Add-ons | `models/addons.rs` | Installed/remote browsing, install, uninstall, upgrade, per-profile reorder, details and feedback implemented; desktop QA/full community parity pending | M8 |
| Plugins and Direct Sources | `plugins.rs`, `direct_sources/*` | Plugin repos/providers, OS-vault settings, QuickJS runtime, built-in/custom Direct Sources, discovery and Details Play/Download implemented; manual QA pending | M8 |
| Downloads and local media | `downloads.rs`, `local_library.rs` | Persistent queue with restart recovery, live speed, Resume (also retries failed/cancelled), Pause/Cancel/Delete/Play; local roots/scan/index/playback in Downloads tab; bandwidth-limit UI and Library projection pending; manual QA pending | M9 |
| Embedded MPV direct-stream playback | `mpv_integration.rs`, `playback-mpv` | Native child HWND + `vo=gpu` manually verified; controls/tracks/progress/thumbnails implemented; add-on/plugin/Direct Sources HTTP streams play with headers; embedded streaming-server startup/shutdown and torrent/magnet/archive/plugin-infohash core-player resolution are wired in code; physical Windows torrent/HDR/DPI/device-loss validation remains | M3/M10/M13 |
| Settings and profiles | `pages/settings.slint`, `profiles.rs` | General/Player/Appearance/Profiles/Shortcuts/About settings, profile create/switch/delete/PIN, Plugins/Direct Sources, Downloads/local-media, shortcuts, backup/restore, diagnostics, update check/install, Appearance JSON preset/export/import/reset, and SMTC/tray/taskbar integrations implemented in GPUI; full hot Theme Studio/custom chrome and real Windows validation pending | M11/M13 |
| Windows integrations | `tray/*`, `media_session.rs`, `discord.rs`, etc. | Partial-but-real: single-instance/deep links, file logging/panic capture, OS-vault credentials, Discord RPC, minimal Win32 tray, taskbar thumbnail controls, SMTC/media keys, manifest updater staged-installer handoff, embedded streaming-server startup/shutdown, and crash-marker auto-upload when endpoint configured; real Windows validation remains | M10/M11/M13 |
| Motion/performance polish | `theme.slint` motion tokens | Lazy loading, debounce and image caching present; motion system, profiling and low-end hardware validation pending | M12 |
| Packaging/cutover | `setup/`, workflows | Not started; MSVC CI build is green at `0baf126` (run `52252644898`); packaging, upgrade, full-device QA and cutover remain | M13 |

## 10. Verification plan

- **Service layer:** unit/integration tests for snapshot projection, refresh/unload, profile scope, DB hydration fallback, startup error paths.
- **Core vertical slice:** launch GPUI against a real SENZO data directory; verify active profile name, add-on count, library count, real catalog shelves from installed add-ons, loading → ready transitions, offline/error → refresh recovery, poster image rendering, details open/back.
- **Each page milestone:** real data, empty state, offline/error state, stale-request cancellation, navigation correctness, and screenshot comparison at 1280×720, 1366×768, 1920×1080 and 100/125/150% scaling.
- **Playback:** local video, resize, fullscreen, repeated open/close, audio stop, device-loss recovery, tracks/subtitles/progress.
- **Upgrade:** existing Slint data directory opened unchanged by GPUI; profiles/settings/library/history/credentials/downloads preserved.
- **Cross-platform:** Linux/macOS Slint and Android Compose builds unaffected.

## 11. Reference screenshot capture procedure (remaining states)

On a Windows machine with the Slint build and a populated SENZO data directory:

1. Build/run the existing Slint app (`cargo run --release` in the root workspace, or the packaged Windows build).
2. Set the window to each size: 1280×720, 1366×768, 1920×1080 (100% scaling, plus 125%/150% on a HiDPI display).
3. Capture: Board (loaded + loading + offline), Discover, Search, Details (movie + series + streams drawer), Library, Calendar, Add-ons, Plugins, Direct Sources, Downloads, Player (controls visible/hidden), Settings sections, Theme Studio, profile picker/manager, onboarding, command palette, shortcuts modal, toasts/overlays.
4. Store captures under `docs/reference-gpui/` with a README naming viewport, scale factor and state, then check off the M1 screenshot items in `docs/WINDOWS-GPUI-MIGRATION.md`.

## 12. Latest evidence (local follow-up)

- CI green for pushed code: `52580724926` (`c289985`, 2026-12-30), 112 passed / 0 failed / 1 ignored.
- Manual smoke (downloaded CI artifact, this machine): app launched, embedded streaming server started on `127.0.0.1:11470`, search "Spider-Man Brand New Day" loaded details with 500 streams including visible Torrentio streams. GPUI exposed no UIA descendants, so in-app button clicks for plugin/Torrentio playback were not reliably automatable; no playback-start log line was observed from blind clicks (inconclusive).
- 4KHDHUB plugin sanity check (outside app): executing `providers/4khdhub.js` for TMDB `969681` movie returned 10 playable direct URLs (`.mkv`, workers.dev/R2 signed links, no required headers). This confirms provider resolution works; in-app playback still needs a real manual repro/log trace.
- Local code follow-up in this pass (pending CI/push): added owner-PIN adult directory unlock UI/command and wired `include_nsfw` through GPUI directory loading; added playback/external-source file logging to diagnose plugin-play failures.


