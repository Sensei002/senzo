# SENZO Windows GPUI Migration — M1 Feature & UX Audit

> **Status:** Complete — code-level audit and reference screenshots in `docs/reference-gpui/`; implementation status updated in §9 and in `docs/WINDOWS-GPUI-MIGRATION.md` §6
> **Baseline inspected:** `dev-gpui` at `a3b4d28` (code snapshot equivalent to the green CI baseline `4066f6997b6bfabe52c918160634210be0315fa5`, run `52079040405`)
> **Reference implementation:** the existing Slint desktop app (`app/`) remains the behavioral and visual source of truth until the GPUI cutover is approved.

This audit records what the existing Windows SENZO application actually does, which source files implement each behavior, and how much of it the GPUI frontend has genuinely ported. It is the working checklist for M2–M13.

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

- Horizontal tab rail with 8 destinations: Board, Discover, Library, Calendar, Add-ons, Plugins, Downloads, Settings.
- Discover category chips cover All, Movies, Shows, Anime, Kids; Search, Details, Player, and Add-on Details are real routes.
- Route history with Back/Forward, toasts, modals, and fullscreen/close player shortcuts are implemented.
- Direct Sources and Theme Studio remain unported (M8/M11); Plugins and Downloads are honest placeholders.

## 3. Page inventory

### 3.1 Board / Home (`pages/board.slint`, 582 lines)

- Cinematic hero carousel (max 6 titles with backdrop artwork, logo, release info, IMDb rating, play/details actions, auto-rotation/motion).
- Continue Watching shelf: play, remove/dismiss, see-all.
- Catalog shelves: title, loading skeleton, error state, poster cards with progress/checkmark/new-video badges, see-all navigation, lazy catalog visibility loading (`board-catalog-visible`), poster requests.
- Streaming-server warning banner with dismiss/reload/open-settings actions.
- Console/remote navigation mode (`console-mode`, move/activate tokens).
- Projection logic: `app/src/models/board.rs` (`sync`, fingerprinting, catalog-name index, hero projection, continue-watching mapping).
- **GPUI status:** real Board catalogs, Continue Watching shelf, hero from first ready item with backdrop, catalog loading/error/empty states, Refresh catalogs (real `Unload` + `CatalogsWithExtra` reload), poster images via rustls HTTP client. Missing: hero carousel rotation, see-all navigation, remove Continue Watching, streaming-server banner, console mode, lazy visibility pagination, virtualized shelves, search/profile header.

### 3.2 Discover / Movies / Shows / Anime / Kids (`pages/discover.slint`, 545 lines)

- Type filter (movie/series/anime), catalog selector, genre selector, extra filters, sort/filter drawers, selected filter chips, pagination (`discover-load-next-page`), poster grid with configurable column count.
- Preview panel actions: play preview, toggle library, toggle watched, play trailer, install selected add-on, metadata filter selection, open add-ons.
- State: `app/src/models/discover.rs`, `catalog_with_filters.rs`.
- **GPUI status:** placeholder only (M6).

### 3.3 Search (`pages/search.slint`, 163 lines + `components/search.slint`)

- Global search box with debounce, suggestions, submit, result shelves across connected catalogs, local search results, result count, loading state, empty state, open add-ons affordance.
- State: `app/src/models/search.rs`, `catalogs_with_extra.rs` (`Selected { extra: search }`), `local_search.rs`.
- **GPUI status:** non-functional label in header only (M6).

### 3.4 Details (`pages/details.slint`, 1260 lines)

- Movie/series metadata: backdrop, poster, logo, title, description, release info, runtime, genres, IMDb/ratings links, cast/crew/attribution links, trailers.
- Library toggle, watched toggle, notifications toggle, share/social prompt, copy links.
- Seasons selector, episode list, episode search, episode watched toggle, manual episode selection, next-episode behavior.
- Stream selection drawer: provider grouping/filter, ranking mode (Smart/Quality/Smallest/Seeders/Original), show-filtered toggle, seeders/quality/source badges, reload sources, copy stream/magnet/download link, download action, play action, play-best.
- In-stream view and error/loading states.
- State: `app/src/models/details.rs`, `meta_details.rs`, `playback.rs`, `stream_ranking`, `integrations.rs`, `nuvio_plugins.rs`, `direct_sources`.
- **GPUI status:** partial read-only details panel showing real catalog metadata (title, type, artwork, description, release info, IMDb rating) with working Back navigation. No seasons/episodes, library/watched actions, streams, playback handoff, or trailers (M7/M10).

### 3.5 Library (`pages/library.slint`, 259 lines)

- Type filter (All/Movie/Series), sort (Last Watched/Name/Added), search, continue-watching mode, paged poster grid, remove item, watched toggle, play item, dismiss notification, open Discover.
- Local media section: add root folder, rescan, local rows, play local file, root path/scan status.
- State: `app/src/models/library.rs`, `library_with_filters.rs`, `local_library.rs`.
- **GPUI status:** placeholder only; sidebar shows real library item count (M7).

### 3.6 Calendar (`pages/calendar.slint`, 256 lines)

- Month navigation (previous/next), calendar grid with per-day media items, item selection opens details/player.
- State: `app/src/models/calendar.rs`.
- **GPUI status:** not in sidebar; not ported (M7).

### 3.7 Add-ons (`pages/addons.slint`, 961 lines)

- Installed add-ons list: enable/disable, uninstall, configure, share, drag-reorder, open details, search/filter, pagination.
- Add-on details: manifest info, resources/catalogs, configuration required/configurable, install feedback.
- Community add-ons catalog: sort, category, adult unlock via owner PIN, paging, install.
- Share/social actions.
- State: `app/src/models/addons.rs`, `community_addons.rs`, `installed_addons_with_filters.rs`, `addon_details.rs`.
- **GPUI status:** placeholder only (M8).

### 3.8 Plugins (`pages/plugins.slint`, 799 lines)

- Repository management (add/refresh/remove/enable), provider list per repository, provider filter/query, group toggles, enable/disable, test provider, provider settings edit/save, refresh all, remove, error/feedback states.
- State: `app/src/plugins.rs`, `plugin_runtime/*`, `nuvio_plugins.rs`.
- **GPUI status:** placeholder only (M8).

### 3.9 Direct Sources (`pages/direct_sources.slint`, 659 lines)

- Master enable toggle, built-in provider cards (toggle/validate), custom source CRUD form (id, name, URL, type, content types, formats, enabled, validation error), discovery by domain, add discovered source.
- State: `app/src/direct_sources/*` (archive, commons, custom, discover, matching, net, types).
- **GPUI status:** not present (M8).

### 3.10 Downloads (`pages/downloads.slint`, 208 lines)

- Job list with states: queued, resolving, downloading, paused, completed, failed, cancelled.
- Per-job progress, speed, size, destination; pause/resume/cancel/delete/play/reveal; retry; restart persistence.
- State: `app/src/downloads.rs` (DownloadManager, 2 concurrent workers, bandwidth limit).
- **GPUI status:** placeholder only (M9).

### 3.11 Player (`pages/player.slint`, 3369 lines)

- Full player surface: video area, loading/buffering/error overlays, auto-hiding chrome, play/pause, seek bar with hover time preview/thumbnail timeline, skip, volume/mute, speed, fullscreen, next episode, audio track selection, primary + secondary subtitle tracks, subtitle delay/size/offset, audio delay, chapters, stats for nerds/diagnostics, shader/preset selection, HDR/hardware-decoding indicators, spatial audio/Omniphony settings, cast devices, stream info, subtitles search/loading, binge-watching popup, keyboard shortcuts overlay.
- State: `app/src/playback.rs`, `mpv_integration.rs`, `player_features.rs`, `shaders.rs`, `thumbnail_preview.rs`, `watch_progress.rs`, `playback-mpv/*`.
- **GPUI status:** not ported; native video surface is the M3 gate (M10).

### 3.12 Settings (`pages/settings.slint`, 1912 lines)

- Sections and controls: application/build versions, hardware acceleration, thumbnail previews, living-room mode, ESC exits fullscreen, motion enabled, pause on minimize, quit on close, play in background, interface/subtitle/audio languages, subtitles (auto-select, font, size, bold, offset, ASS styling, colors), seek durations, next-video popup duration, external player, binge watching, hide spoilers, gamepad support, Discord RPC, TIDB API key + intro/recap/credits/preview toggles, streaming server URLs (add/delete/copy/remote HTTPS/transcode profile), torrent settings (port, seeding, DHT, PEX, LSD, cache size, profile), spatial audio/Omniphony options, profile management, appearance/Theme Studio, backup/restore, diagnostics, logs, updates, shortcuts editor, onboarding.
- State: `config.rs`, `models/settings.rs`, `secure_settings.rs`, `backup.rs`, `diagnostics.rs`, `updater.rs`, `customization.rs`, `theme_studio.rs`.
- **GPUI status:** placeholder only (M11).

### 3.13 Theme Studio (`pages/theme.slint`, 1580 lines)

- Preset selection, per-token color editing, gradient editing, live preview, reset defaults, persisted customization.
- State: `theme_studio.rs`, `color_picker.rs`, `customization.rs`, `theme.slint` tokens.
- **GPUI status:** theme constants mirror the official palette; no Theme Studio UI (M11).

## 4. Component inventory (`app/ui/components/`)

| Component | Purpose | GPUI equivalent |
|---|---|---|
| `sidebar.slint` | Primary navigation, narrow icon rail, double-click, accessibility | Partial (7 of 12 tabs) |
| `button.slint`, `chip.slint` | Variants, pressed/hover/disabled/focus states, motion | Not yet |
| `text_input.slint`, `search.slint`, `select.slint`, `checkbox.slint`, `toggle.slint`, `slider.slint`, `number_input.slint`, `radio_button.slint`, `color_input.slint` | Form controls | Not yet |
| `media_card.slint`, `media_carousel.slint`, `media_rows.slint`, `hero_carousel.slint`, `horizontal_scroll.slint`, `fallback_image.slint`, `meta_preview.slint`, `meta_row.slint` | Media presentation & shelves | Partial (poster card, shelf scroll, hero panel) |
| `loading_placeholders.slint`, `boot_screen.slint`, `transition.slint` | Loading/boot/motion | Partial (static skeleton cards) |
| `toast.slint`, `feedback.slint`, `overlays.slint` (PopupMenuSurface, ModalDialog, BottomSheet, ContextMenuSurface), `share_prompt.slint`, `event_modal.slint` | Feedback & overlays | Not yet |
| `command_palette.slint`, `shortcuts.slint`, `hotkey_editor.slint`, `app_debug_menu.slint`, `motion_lab.slint` | Power-user UX | Not yet |
| `profile_picker.slint`, `profile_manager.slint`, `onboarding.slint` | Profile & first-run flows | Read-only profile summary |
| `settings_option.slint`, `integrations_manager.slint`, `operations_manager.slint`, `update_banner.slint` | Settings/integrations/ops/updates | Not yet |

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

GPUI currently implements the Board/Home loading, empty, per-catalog failure and refresh states, plus a startup-failure panel. Everything else is pending.

## 7. Input, window, and platform behavior

- **Hotkey actions** (`shortcuts.rs`): toggle fullscreen, toggle pause, temporary double speed, seek backward/forward (long/short), volume up/down, toggle mute, subtitle size/delay up/down, speed up/down, toggle subtitles, open subtitles/audio/episodes/speed/stats, next episode, picture-in-picture, capture frame, close overlay/player. Contexts: Global, Player; behaviors: Press, Hold; user-rebindable with conflict detection and reset.
- **Global shortcuts** (`app.slint`): shortcuts modal, gamepad modal, command palette, escape closes overlays, console/remote navigation mode.
- **Focus/accessibility:** accessible names, focus-on-tab-navigation control, keyboard traversal in lists/shelves, pressed/hover/disabled/selected/focus visual states, `focus-outline-size`.
- **Window:** custom title bar/caption colors, resize behavior (narrow sidebar collapses to icon rail), fullscreen restore bounds, minimize/pause rules, quit-on-close vs tray, living-room mode.
- **Drag/drop:** add-on reordering, external drag support (`start_external_drag`), file/folder drop for local media.
- **System integration:** tray menu/panel, SMTC media session + taskbar buttons, Discord RPC, single-instance command forwarding, deep links, updater installer handoff, crash handler helper/dialog.

## 8. Slint coupling and extraction map

**Already framework-neutral (usable by GPUI):**

- `core-env` (`DesktopEnv`: fetch, HTTP cache, Turso profile storage, credential vault, sequential/concurrent executors). `stream-server` is now optional behind the `in-process` feature so GPUI can reuse `DesktopEnv` without the native torrent stack.
- `senzo-storage` (shared DB schema, migrations, settings, logs, paths, local profile tables).
- `credential-store` (OS vault abstraction).
- `stremio-core` models/runtime and the shared `AppModel` composition.
- `playback-mpv` (FFI, actor/controller, OpenGL render context, preview/thumbnail, spatial audio) — host-neutral except that its render context needs an OpenGL FBO provider.
- `stream-ranking`, `debrid`, `media-integrations`, `server-connector`, `core-env` HTTP cache.
- Pure logic modules that only need app types untangled: `backup.rs`, `diagnostics.rs`, `secure_settings.rs`, `downloads.rs`, `profiles.rs`, `config.rs`, `direct_sources/*`, `plugin_runtime/*`, `watch_progress.rs`, `customization.rs`, `theme_studio.rs`, `shortcuts.rs` (key parsing/definitions).

**Coupled to Slint (need neutral extraction or GPUI adapters):**

- `app/src/models/*` — projection/sync functions take `MainWindow` and Slint model types; the underlying core models are neutral, so GPUI projects snapshots directly from `AppModel`.
- `app/src/mpv_integration.rs` — uses Slint winit OpenGL accessors and borrowed OpenGL textures; needs a GPUI surface adapter.
- `event_loop.rs`, `callbacks.rs`, `window_events.rs`, `window_hooks.rs`, `window_style.rs` — Slint callbacks/window handles.
- `media_session.rs`, `taskbar_media.rs`, `tray/*` — Slint window/UI types in current signatures; the OS APIs (SMTC, tray) are reusable with a neutral callback/window-handle abstraction.
- `image_cache.rs` — Slint image callbacks; GPUI uses its own `img` + `HttpClient` path (implemented).

**Extraction order for GPUI:** core runtime/services (done for Board/Home slice) → playback surface (M3) → settings/backup/credentials → add-ons/plugins/direct sources → downloads/local library → Windows integrations.

## 9. Feature parity checklist

| Capability | Slint source | GPUI status | Milestone |
|---|---|---|---|
| Real DB + active profile read | `senzo-storage`, `profiles.rs` | Done | M0/M2 |
| Real core runtime + typed service facade | `app_model.rs`, `main.rs`, `backend.rs` | Done (39 unit tests) | M2 |
| Real Board catalogs + hero carousel | `models/board.rs`, `pages/board.slint` | Done | M5 |
| Real Continue Watching data | `models/board.rs` | Done (display + remove) | M5 |
| Poster image loading/caching | `image_cache.rs` | GPUI image cache + rustls client | M4/M12 |
| Details metadata + streams + episodes | `models/details.rs`, `pages/details.slint` | Done (core features) | M7 |
| Discover/categories | `models/discover.rs` | Done (filters + preview + pagination) | M6 |
| Global/local search | `models/search.rs` | Done (debounced suggestions + catalog results) | M6 |
| Library/calendar | `models/library.rs`, `models/calendar.rs` | Done | M7 |
| Add-ons | `models/addons.rs` | Done (install/uninstall/details/provider browsing) | M8 |
| Plugins/direct sources | `plugins.rs`, `direct_sources/*` | Not started (honest placeholder) | M8 |
| Downloads/local media | `downloads.rs`, `local_library.rs` | Not started (honest placeholder) | M9 |
| MPV in-window playback (direct streams) | `mpv_integration.rs`, `playback-mpv` | Done (child HWND + `vo=gpu`, desktop verified); advanced features pending | M3/M10 |
| Settings/profiles/shortcuts list | `pages/settings.slint`, `profiles.rs` | Done (core settings + profile CRUD); Theme Studio / secure settings pending | M11 |
| Windows integrations | `tray/*`, `media_session.rs`, `discord.rs`, etc. | Partial (single-instance, logging, deep-link notice); rest pending | M11 |
| Motion/performance polish | `theme.slint` motion tokens | Lazy loading + debounce + caching; motion system/profiling pending | M12 |
| Packaging/cutover | `setup/`, workflows | Not started | M13 |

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
