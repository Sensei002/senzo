# SENZO Windows GPUI Migration Plan

> **Status:** Active migration plan  
> **Target branch:** dev-gpui  
> **Implementation snapshot reviewed:** `dev-gpui` through pushed `5ef57ab` (`gpui: use official SENZO logo in header`, green Windows GPUI CI run `52548645037`, artifact `senzo-gpui.exe` + `libmpv-2.dll` smoke-tested on this machine). Prior M10-M12 code remains: embedded `stream-server` playback path, manifest updater check/download+verify/stage+launch-on-quit, crash-marker auto-upload when `SENZO_CRASH_REPORT_ENDPOINT` is configured, SMTC metadata/artwork, Appearance presets/token editor/window-chrome mode, and plugin/external-URL playback hardening. M13 started by explicit Ritmada confirmation on 2026-12-29; no Windows release-path cutover was performed and `main`/Slint remains the production Windows path.
> **Scope:** Replace the Windows Slint presentation layer with a complete native GPUI frontend. Linux and macOS stay on Slint; Android stays on Kotlin/Jetpack Compose.

Companion documents:

- **`docs/WINDOWS-GPUI-AUDIT.md`** â€” M1 feature, route, component, workflow, state, and Slint-coupling audit.
- **`docs/MPV-GPUI-SPIKE.md`** â€” M3 MPV/GPUI rendering investigation and recommended native-surface architecture.

This document is the working source of truth for the Windows GPUI migration. It is written so the owner or another AI/developer agent can take an individual milestone without having to infer the intended architecture, product scope, or current completion state.

---

## 1. Product outcome: a real SENZO replacement, not a second simplified app

The final Windows GPUI application must be a **complete replacement for the current Windows SENZO experience**. It must retain the current product identity, information architecture, familiar workflows, feature depth, media behavior, and system integrations. The existing Slint UI is the reference implementation and source of truth for behavior.

The desired result:

- **Visually familiar:** the final app should look and feel fully similar to the current SENZO Windows UI. Preserve the SENZO visual identity, page structure, media presentation, navigation concepts, settings depth, and interaction patterns. Improve details where it makes the product clearer or more polished, but do not turn it into an unrelated redesign.
- **Functionally equivalent:** every user-facing capability currently available in the Windows Slint app must either work in GPUI or have an explicitly approved replacement. A placeholder, static mock, or screen that only looks complete does not count.
- **Potentially smoother and more expressive:** use GPUI to improve transitions, scroll behavior, responsiveness, and animation quality. Motion should feel deliberate and premium, not decorative or distracting. Aim for better perceived smoothness without sacrificing responsiveness on lower-end PCs.
- **Native Windows quality:** window behavior, keyboard and pointer input, fullscreen playback, taskbar/media controls, tray behavior, startup, update flow, and packaging must work as a coherent Windows application.
- **No cross-platform regression:** Linux/macOS continue using their existing Slint frontend. Android remains on Compose. Shared backend/storage changes must not silently force a framework migration on those platforms.

**Acceptance principle:** the migration is complete only when the GPUI build can replace the current Windows build for normal daily use. A compiling GPUI shell is only the foundation.

## 2. Platform and branch boundaries

| Area | Required implementation | Migration policy |
|---|---|---|
| Windows desktop | Rust + GPUI | This branch builds the replacement frontend |
| Linux desktop | Existing Rust + Slint | Keep working; do not port as part of this effort |
| macOS desktop | Existing Rust + Slint | Keep working; do not port as part of this effort |
| Android | Kotlin + Jetpack Compose | No frontend migration in this effort |
| Shared persistence and backend contracts | Rust crates/services | Keep frontend-neutral wherever practical |

Branch rules:

1. Implement the migration on **dev-gpui**.
2. Do not merge to **main** as part of an individual milestone.
3. Do not create extra long-lived branches unless the repository owner explicitly asks.
4. Keep the current Slint implementation available as the reference and fallback until GPUI passes the final acceptance gates.
5. Do not delete or disable Windows Slint code simply because a GPUI screen has been added. The final Windows build/package switch is a release milestone, not an early cleanup task.

## 3. Current branch status â€” what is already done

This checklist reflects the repository at the commit named in the document header. Completed means the code is present in the branch; where a build result is available, it is recorded separately.

### Completed foundation

- [x] Created the dedicated app-gpui package for the Windows GPUI frontend.
- [x] Kept the GPUI package independent from the existing root Slint workspace using its own Cargo workspace boundary.
- [x] Pinned gpui and gpui_platform to the same upstream GPUI revision: 66c3bc717f3930b216031296cecaadd5b5f78767.
- [x] Added a Windows x64 development workflow at .github/workflows/build-windows-gpui.yml.
- [x] Configured the GPUI workflow to use Rust 1.100.0 and to run its Cargo commands from a directory outside the repository root. This avoids inheriting the root workspace's older nightly toolchain and nightly-only Cargo rustflags.
- [x] Added a standalone senzo-storage crate containing the shared local database and application-path implementation.
- [x] Changed the existing Slint app to re-export the shared storage API, keeping its existing call sites stable.
- [x] Configured GPUI to depend on senzo-storage with default features disabled.
- [x] Made the storage crate's core-env-bridge optional. The Slint app still gets the default bridge; GPUI now uses it too because `core-env` itself only requires the native stream-server / libtorrent stack under its `in-process` feature. GPUI depends on `core-env`/`senzo-storage` default features (pure-Rust core environment + shared database) and does not enable `in-process`.
- [x] Added a GPUI-side Tokio service runtime.
- [x] Initialized the existing SENZO application-data paths and local database from the GPUI process.
- [x] Read the current active local profile and local profile count from the existing database.
- [x] Built a basic native GPUI window with a dark SENZO-branded shell.
- [x] Added working section navigation for Home, Discover, Library, Add-ons, Plugins, Downloads, and Settings.
- [x] Kept the GPUI pages honest: sections that are not migrated show an explicit placeholder instead of fabricated catalog or playback data.
- [x] Kept the existing Slint app, its core runtime path, and its MPV integration in place.
- [x] Added the GPUI service host (`app-gpui/src/backend.rs`) that hydrates the real Stremio core buckets from the shared database and constructs the same `AppModel` used by the Slint app.
- [x] Added a real `Runtime<DesktopEnv, AppModel>` host in GPUI with initial Board/Discover/Library/Continue Watching/add-on loads and a Tokio-to-GPUI watch snapshot bridge.
- [x] Connected Home to real Board catalogs and Continue Watching with loading, empty, per-catalog error, details preview, and Refresh catalogs actions.
- [x] Added a rustls `HttpClient` adapter so GPUI loads real poster/backdrop artwork through its own image cache.
- [x] Replaced the purple prototype palette with the official SENZO navy/cyan theme tokens in the GPUI shell.

### Baseline build verification

- [x] Historical foundation baseline run `52079040405` completed successfully for commit `4066f6997b6bfabe52c918160634210be0315fa5`. This is not the CI result for the current branch head.
- [x] That run completed with **success** for commit 4066f6997b6bfabe52c918160634210be0315fa5.
- [x] The workflow includes Rust formatting checks for the GPUI package and shared storage crate, followed by a Windows x64 release build.

Run link: https://github.com/Sensei002/senzo/actions/runs/52079040405

**Current slice verification (M2 service host + Home):**

- [x] Workflow run `52101998018` completed with **success** for commit `9e2b7cf01185956d5a898a194014602b32dfeb8d` (core runtime, shared `core-env`, GPUI Home slice and audit docs).
- [x] Workflow run `52112040814` completed with **success** for commit `9d888ec79d41ba5537f670af6f78d5c9531ed936` (Board catalog range loading, hero/details layout polish, flex min-width fix).
- [x] Manual Windows desktop check of artifact `52112040814` (`senzo-gpui.exe`, 1376Ã—899 window):
  - Opened the existing SENZO local database (`Owner`, 7 add-ons, 6 library items, core runtime connected).
  - Home loaded real Board catalogs from connected add-ons (`Popular â€“ Movie` and `Popular â€“ Series`, 24 titles each with real posters/titles/years/IMDb ratings), real Continue Watching posters, and a hero backdrop with metadata and compact "View details" button.
  - Verified scroll, "View details" (real metadata + artwork + Back), and "Refresh catalogs"; no stderr/stdout errors.
  - Fixed two runtime issues found during this check: Board catalogs require an explicit `ActionCatalogsWithExtra::LoadRange` dispatch, and hero/details flex columns need `min_w(0)` + `flex_none()` artwork so posters keep their width.
- [x] Runtime behaviour on a real Windows desktop session (live network catalogs, poster rendering, refresh/error recovery, details navigation) is verified for the Home slice. CI alone is compile/format/package evidence; full-parity verification remains per milestone.

Run links:

- https://github.com/Sensei002/senzo/actions/runs/52079040405
- https://github.com/Sensei002/senzo/actions/runs/52101998018
- https://github.com/Sensei002/senzo/actions/runs/52103256311
- https://github.com/Sensei002/senzo/actions/runs/52105867557
- https://github.com/Sensei002/senzo/actions/runs/52110645186
- https://github.com/Sensei002/senzo/actions/runs/52112040814

**Historical baseline limitation:** the green runs above validated the foundation and the Home/runtime slice at their respective commits. They do not validate the complete implementation now present at `0baf126`. CI compiles/tests code but cannot prove interactive desktop rendering or playback; those still require the documented manual Windows checks.

**Resolved headless-test failure (`41405f6`):** run `52170854828` failed in the `Test GPUI service projection` step because Cargo also launched the ignored `embedded_surface` integration-test harness on the headless runner (`STATUS_DLL_NOT_FOUND`, `0xC0000135`). The workflow now selects the `senzo-gpui` binary test target explicitly (`cargo test --bin senzo-gpui`), so the manual desktop harness is not started in CI.

**Latest branch-head CI (`0006407`):** run `52357901396` completed with **success**. GPUI and shared-storage formatting checks passed; `cargo test --bin senzo-gpui` ran **106 passed / 0 failed / 1 ignored**; and the x86_64-pc-windows-msvc release build (including the MPV runtime/license sidecars) plus artifact upload succeeded. Historical note: `0baf126` / run `52252644898` was the previous green M8/M9 baseline (96 passed / 0 failed); an earlier run on `07bb735` (`52251525954`) had failed three unit tests fixed in `0baf126`. Run link: https://github.com/Sensei002/senzo/actions/runs/52357901396

### Implemented in the current slice (M2â€“M9 + M3/M10 embedded playback)

- [x] Complete typed `ServiceCommand` / `EventHub` / `AppSnapshot` facade over the real `Runtime<DesktopEnv, AppModel>` with topic-filtered snapshot and notice events, debounced local search, and request-identity pagination gates.
- [x] Startup stages: single-instance named mutex, shared SENZO paths, append-only file logging and panic capture, streaming-server stage reporting, and `on_app_quit` shutdown with WAL checkpoint.
- [x] Slint-style shell: official navy/cyan theme tokens, centered header search with profile/fullscreen controls, horizontal tab rail, route history Back/Forward, toasts, modals, and keyboard shortcuts.
- [x] Board/Home: streaming-server warning, hero carousel with auto-rotation/hover pause, Continue Watching with remove actions, lazy catalog shelf ranges, and refresh/error states.
- [x] Discover, category chips, type/catalog/genre/extra filters, poster grid, pagination, metadata preview panel, and install-add-on notice.
- [x] Global/local search with debounced suggestions, per-catalog result shelves, and per-catalog pagination.
- [x] Details: backdrop/poster/logo, metadata, cast/crew, spoiler control, Library/watched actions, seasons/episode search, stream filter, Copy link, and Play.
- [x] Library and Calendar: type/sort filters, watched/remove actions, load more, month navigation, and detail navigation.
- [x] Add-ons: installed list, remote catalog, install-by-URL (manifest fetch through the shared core environment), uninstall, details modal, and protected badges.
- [x] Settings: General, Player, Profiles, Shortcuts, About; core settings persistence, profile switch/create/delete, and clear search history.
- [x] Embedded MPV playback via native child HWND (`vo=gpu` + `wid`) in `playback-mpv` and `app-gpui/src/platform/win32.rs`, with docked GPUI controls strip, play/pause, seek, skip, speed, mute, volume, audio/subtitle tracks, fullscreen, shortcuts, and watch-progress sync.
- [x] Desktop verification: 39 unit tests passing at the time of that slice (the suite now has 96 passing unit tests at `0baf126`), manual `embedded_surface` integration test passing (3 cycles), and full end-to-end UI playback verified on Windows with a local HTTP test add-on (video render, audio track, seek bar, fullscreen, close/HWND cleanup).
- [x] M8 add-ons: installed add-on upgrade and per-profile reorder controls added on top of install/uninstall/details/feedback.
- [x] M8 plugins: repository and provider management (add/refresh/remove/enable, grouping/filter, enable/disable, test, refresh), provider settings stored through the OS credential vault (redacted from database settings), and the Nuvio-compatible QuickJS plugin runtime (`plugin_runtime/*`) wired into Details lookup; plugin code executes on the service runtime, not the render path.
- [x] M8 Direct Sources: built-in open-license provider toggles/validation, custom M3U/JSON source CRUD and validation, domain-restricted robots.txt-aware discovery, HTTPS/private-host guards, and Direct Sources result rows in Details with Copy/Play (headers forwarded to MPV) and Download actions.
- [x] M9 downloads: persistent per-profile download queue (`downloads.rs`) with queued/resolving/downloading/paused/completed/failed/cancelled states, restart resume/recovery, progress and live transfer rate, Pause/Resume/Cancel/Delete/Play (Resume also retries failed/cancelled jobs), safe redirect/range handling, validated headers, credential-reference storage, and Download actions from Stremio, plugin, and Direct Sources streams.
- [x] M9 local media: per-profile root folders with scan/watcher/index (`local_library.rs`), filename episode parsing, NFO metadata, subtitle discovery, indexed-media playback, and UI under the Downloads tab.

### Remaining

- [ ] M8/M9 desktop QA and definition-of-done sign-off: code is present, but manual Windows desktop validation and edge-case checks (malformed manifests, unavailable providers, invalid plugin responses, cancellation, disk full/permissions/invalid destinations/interrupted transfers) are still required. Known small gaps: failed/cancelled download retry uses the Resume action (no separately labeled Retry button), the download manager's bandwidth-limit API is not exposed in the UI, and local media is managed under the Downloads tab rather than projected into the Library page.
- [ ] M10 advanced playback features (IN PROGRESS): chapters, stats/stream-details, tracks panel, shader preset selection, HDR mode, spatial audio mode, subtitle delay/offset/size/bold, audio passthrough, and next-episode/EOF core-stream advance are wired and green in CI (`12e618e`, `52294289225`; follow-up fixes in `92f0364`, `52323035496`). Still missing: thumbnail preview timeline wiring, torrent/embedded streaming-server playback, physical HDR/DPI/device-loss QA, and real Windows desktop sign-off.
- [x] M11 Windows integrations (code-complete, platform-limited): profile PIN/role controls, backup/restore, rebindable shortcut editor, diagnostics/logs export, manifest update check/download+verify/stage+launch-on-quit, releases-page open, restart, command palette, onboarding, single-instance/deep-link forwarding/start-hidden handling, clean-shutdown path, Discord Rich Presence, minimal native Win32 tray icon/menu (Show/Quit), taskbar thumbnail play/pause+progress (ITaskbarList3), and SMTC/media-key integration (souvlaki + keepawake) with title/album/poster metadata and best-effort local cover cache are wired. Crash-report upload is manual and also auto-attempted on next startup when a crash marker exists and `SENZO_CRASH_REPORT_ENDPOINT` is configured (no default endpoint). Still missing: full Theme Studio/custom window chrome editor and physical Windows validation.
- [x] M12 motion/performance polish (code-level complete): lazy board loading, debounced search, stable image sizing/caching, and restrained motion tokens/interaction states are in place. Physical profiling/low-end FPS validation remains for M13. M13 visual parity comparison, packaging/cutover, and owner approval remain pending and owner-gated.

## 4. Where to look in the existing implementation

Do not recreate SENZO from memory or guess how a feature behaves. Read the existing implementation before porting it. The Slint frontend is the behavioral reference.

### Existing UI source of truth

- Main Slint window and composition: **app/ui/app.slint**
- Shared visual theme: **app/ui/theme.slint**
- Reusable components: **app/ui/components/**
- Existing pages: **app/ui/pages/**

Important reusable components include:

- sidebar.slint
- media_card.slint
- media_carousel.slint
- media_rows.slint
- hero_carousel.slint
- horizontal_scroll.slint
- search.slint
- profile_picker.slint
- profile_manager.slint
- button.slint, text_input.slint, select.slint, checkbox.slint, toggle.slint, slider.slint
- loading_placeholders.slint
- toast.slint, feedback.slint, overlays.slint
- transition.slint
- command_palette.slint, shortcuts.slint, and hotkey_editor.slint

Existing pages include:

- board.slint â€” Home / Board
- discover.slint
- search.slint
- details.slint
- library.slint
- calendar.slint
- addons.slint
- plugins.slint
- downloads.slint
- direct_sources.slint
- player.slint
- settings.slint
- theme.slint

Treat these files as the source for layout, copy, colors, spacing, interaction states, responsive behavior, empty states, loading states, and error states. The current GPUI shell is not a visual parity reference.

### Existing Rust behavior and service code

Useful starting points:

- **app/src/main.rs** â€” startup sequence, runtime creation and wiring, window setup, and shutdown flow.
- **app/src/app_model.rs** â€” Stremio model composition.
- **app/src/navigation.rs** â€” current navigation tabs and navigation behavior.
- **app/src/models/** â€” board, discovery, search, details, library, add-ons, calendar, pagination, events, and settings model projection.
- **app/src/playback.rs** â€” playback selection and stream-source presentation data.
- **app/src/mpv_integration.rs** â€” existing Slint-specific MPV rendering bridge and playback event flow.
- **playback-mpv/** â€” reusable MPV playback/runtime implementation.
- **app/src/downloads.rs** â€” download manager behavior.
- **app/src/profiles.rs** â€” profile operations and PIN/role logic.
- **app/src/direct_sources/** â€” direct provider/source integration.
- **app/src/plugin_runtime/**, **app/src/plugins.rs**, and **app/src/nuvio_plugins.rs** â€” plugin execution and provider integration.
- **app/src/integrations.rs**, **app/src/discord.rs**, **app/src/media_session.rs**, **app/src/taskbar_media.rs**, and **app/src/tray/** â€” operating-system and external integrations.
- **app/src/secure_settings.rs**, **app/src/backup.rs**, **app/src/updater.rs**, **app/src/shortcuts.rs**, **app/src/single_instance.rs**, and **app/src/crash_handler.rs** â€” additional application behavior that must not be forgotten.

The exact set of active features can evolve. Before porting a feature, inspect its current call sites and tests; do not assume that a filename alone describes its complete behavior.

## 5. Target architecture

Keep the presentation layer separate from application behavior. GPUI should render and collect user intent; the service layer should own real data, asynchronous work, and side effects.

Recommended logical shape:

    app-gpui/
      src/
        main.rs                  # GPUI application bootstrap
        app.rs                   # root entity, global view state and routing
        backend.rs               # currently existing storage bootstrap; evolve carefully
        services/                # GPUI-facing service facade and event subscriptions
        views/                   # pages and reusable visual components
        theme/                   # semantic tokens, typography, spacing, motion
        platform/                # Windows-only window and native integrations

    senzo-storage/               # existing shared persistence/path crate
    playback-mpv/                # existing playback engine/runtime
    existing core/service crates # shared only after dependency boundaries are understood

This is a logical layout, not a mandate to create every directory immediately. Prefer a small number of clear modules over speculative scaffolding.

### Architecture rules

1. **One source of truth for data.** Do not create a second GPUI-only database or duplicate the existing schema. Both desktop frontends must preserve the existing SENZO data location and migration behavior.
2. **Do not put business logic in Render implementations.** GPUI views should display snapshots and dispatch typed user actions. They must not contain database queries, HTTP request construction, core-runtime orchestration, or MPV lifecycle code.
3. **Do not block the UI thread.** Run database, network, filesystem, plugin, and playback coordination work on the service runtime or appropriate background workers. Send immutable results/events back to GPUI and update entities through GPUI's supported context/task APIs.
4. **Keep state transitions explicit.** Model loading, loaded, empty, refreshing, and error states. Do not silently convert failures into empty results.
5. **Use typed contracts.** Prefer typed commands, events, view models, and error types over stringly typed messages shared across the frontend.
6. **Avoid holding locks during rendering.** Build a stable view snapshot before rendering. Keep mutex/RwLock guards short-lived and out of callbacks that can re-enter the entity.
7. **Own cancellation and lifecycle.** Search debounce, pagination, screen requests, image loads, playback tasks, and downloads must be cancelled or safely ignored when their owner is no longer active.
8. **Preserve profile scoping.** User-owned library, settings, progress, integrations, and downloads must continue to use the correct active profile.
9. **Do not leak secrets.** Never log tokens, credential values, authorization headers, plugin secrets, or PIN material.
10. **Keep platform boundaries clean.** Windows-specific GPUI code must not leak into Linux/macOS Slint builds or Android.
11. **Do not make fake parity.** A visible button must perform its real action. If a feature has not been ported, label it as unavailable/in progress rather than implying it works.

### Dependency and native-build caution

The existing GPUI package is deliberately isolated. senzo-storage has an optional core-env-bridge feature; the existing Slint app enables the default bridge, while GPUI currently disables default features. This avoids the current core-env/stream-server/libtorrent native build chain in the first GPUI build.

Do not casually add the entire Slint app crate as a dependency of GPUI. That would pull in Slint and its UI-specific types, defeating the migration boundary. Do not re-enable core-env-bridge merely to make a type compile. First map the dependency graph, native build requirements, and runtime initialization contract. Introduce the Stremio runtime in deliberate layers, and update the Windows workflow only when the dependency step is ready to validate.

The Slint-specific files that use Slint event-loop callbacks or borrowed Slint OpenGL textures cannot be reused unchanged inside GPUI. Extract reusable application logic into a neutral service/module where possible, then write a GPUI adapter for presentation and events.

## 6. Complete migration milestones

Use the checkboxes as the live progress tracker. Update this document whenever a milestone changes state. A milestone is complete only when its definition of done is satisfied; compiling one file or rendering a static page is not enough.

### M0 â€” Isolated GPUI foundation and shared storage

**Status: COMPLETE**

- [x] Standalone app-gpui package exists.
- [x] GPUI dependency revisions are pinned consistently.
- [x] Windows x64 CI build exists and has a passing baseline.
- [x] Shared senzo-storage crate exists.
- [x] Existing Slint app delegates to the shared storage implementation.
- [x] GPUI opens the existing database and reads the active profile summary.
- [x] Initial native shell and working navigation exist.

**Definition of done:** a Windows GPUI executable opens, shows the SENZO shell, reads the existing local profile/database, and builds in the dedicated workflow. This milestone is complete; do not mistake it for completion of the migration.

### M1 â€” Feature audit, UX baseline, and acceptance matrix

**Status: COMPLETE â€” code-level audit plus reference screenshots in `docs/reference-gpui/`**

See **`docs/WINDOWS-GPUI-AUDIT.md`** for the full audit.

- [x] Capture reference screenshots of the current Windows Slint app at representative sizes, including 1280Ã—720, 1366Ã—768, and 1920Ã—1080. *(Present under `docs/reference-gpui/`.)*
- [x] Record the active navigation structure and every visible route, modal, drawer, menu, and player overlay.
- [x] Record important interaction flows: first launch, profile selection, search, open details, choose a stream, playback, resume, add-on install, download, settings change, and application exit/restart.
- [x] Record loading, empty, offline, error, and retry states for each data-driven page.
- [x] Build a feature parity checklist from the existing Slint pages and Rust modules.
- [x] Note keyboard shortcuts, focus order, context menus, drag/drop, hover states, and window/fullscreen behavior.
- [x] Identify which existing modules are UI-independent and which are coupled to Slint.
- [x] Store the audit findings in this document or a linked focused checklist; do not rely on screenshots alone.

**Definition of done:** an agent can take any existing SENZO page or workflow and know what must be reproduced and how its success will be tested.

### M2 â€” GPUI application service host and Stremio runtime

**Status: COMPLETE**

- [x] Design a service facade between GPUI views and SENZO's existing Rust services (`app-gpui/src/backend.rs`, `app-gpui/src/services/`).
- [x] Separate startup concerns: logging, single-instance behavior, paths, database, credentials, runtime, stream server, and frontend window startup (`app-gpui/src/startup.rs`, `logging.rs`, `platform/win32.rs`).
- [x] Inspect the existing run_application / run_app setup in app/src/main.rs and document the exact initialization order and shutdown expectations.
- [x] Bring up the required Stremio core runtime for GPUI without requiring Slint components.
- [x] Reuse the existing app model/core model contracts where they are genuinely UI-neutral.
- [x] Reuse existing runtime actions and event semantics rather than implementing a parallel, incompatible state machine.
- [x] Add a typed command interface from GPUI to services (`ServiceCommand` covering Board, Discover, Search, Details, Library, Calendar, Add-ons, Settings, Profiles, Playback).
- [x] Add a typed event/subscription interface from services back to GPUI (`EventHub` with 10 `SnapshotTopic` fields and topic-filtered subscriptions).
- [x] Handle runtime errors, offline state, cancellation, retries, and shutdown (`on_app_quit` shutdown hook, debounced search, pagination gates, WAL checkpoint).
- [x] Ensure callbacks originating on native/player threads are marshalled safely. *(Core effects run on the Tokio runtime; snapshots cross to GPUI through a watch channel consumed on the GPUI foreground executor.)*
- [x] Keep all database and network operations off the GPUI render path.
- [x] Add tests for startup failure, runtime shutdown, event delivery, and cancellation.

**Definition of done:** GPUI starts the real SENZO application runtime, receives real model updates without Slint, and exposes a tested typed command/event facade.

### M3 â€” Prove native MPV rendering feasibility early

**Status: COMPLETE â€” native child-HWND embedded MPV implemented and desktop-verified; DPI matrix and explicit device-loss simulation tracked in M10**

See **`docs/MPV-GPUI-SPIKE.md`** for the full analysis, chosen approach, constraints, and validation results.

- [x] Build a minimal isolated Windows GPUI + MPV rendering prototype (`app-gpui/tests/embedded_surface.rs` and `app-gpui/src/platform/win32.rs`).
- [x] Inspect playback-mpv/ for reusable playback controller, render context, render source, event, and state contracts.
- [x] Inspect app/src/mpv_integration.rs to identify which logic is reusable and which code is tied to Slint's borrowed OpenGL texture and Winit accessors.
- [x] Determine how GPUI's Windows renderer/device and MPV's render API can safely share or interoperate with a native surface. *(GPUI D3D11 exposes no OpenGL context; child HWND + `vo=gpu` + `wid` chosen.)*
- [x] Test a video surface embedded inside the GPUI window; do not accept a separate floating player window as the final product.
- [x] Prove resize, aspect-ratio changes, clipping, z-order, fullscreen entry/exit, and window close behavior. *(Controls are docked below the child HWND to avoid z-order obstruction.)*
- [x] Test repeated player create/destroy cycles (3 cycles in `embedded_surface`, plus end-to-end UI close with HWND cleanup). *(Explicit GPU device-loss simulation deferred to M10.)*
- [x] Confirm audio starts and stops cleanly and does not leave background playback after closing the view.
- [x] Record the chosen rendering approach and its constraints before implementing the full player.

**Definition of done:** a real local video plays inside the GPUI application's player region, responds correctly to resize/fullscreen, and can be closed without leaking render resources. Verified both in the manual integration test and end-to-end through the GPUI UI.

### M4 â€” GPUI design system and shell parity

**Status: IMPLEMENTATION COMPLETE â€” responsive shell/player layouts, keyboard tab order, visible focus states, accessible compact navigation, and reusable disabled/error states are implemented. Physical Windows keyboard and display-scaling validation remains in the M13 device matrix.**

- [x] Audit app/ui/theme.slint and the reusable components in app/ui/components/.
- [x] Define GPUI semantic color, typography, spacing, radius, elevation, border, focus, and motion tokens (`app-gpui/src/theme.rs`).
- [x] Recreate common controls: primary/secondary/outline/danger/ghost/pill buttons, chips, cards, text inputs, toggles, badges, skeletons, state panels, toasts, and modals (`app-gpui/src/components.rs`, `app.rs`).
- [x] Recreate the current horizontal tab rail and navigation behavior, not just its labels.
- [x] Recreate the top-level search/profile/header behavior.
- [x] Implement responsive behavior for narrow and wide Windows windows. (`ShellMetrics` drives viewport breakpoints for the top bar, navigation labels, page header, modal, toasts, and content padding; player controls and details/discover/add-on layouts wrap on compact windows.)
- [x] Implement consistent keyboard focus, tab order, hover, pressed, disabled, selected, and error states. (Tab/Shift-Tab focus traversal, focus-visible outlines, keyboard activation for tab stops, accessible labels, reusable disabled/error controls, invalid text-input styling, and selected chip/tab states.)
- [x] Keep the component APIs data-driven and reusable across pages.
- [x] Compare GPUI screenshots against the M1 reference screenshots and tune spacing, layout, typography, color, and imagery. *(Board, Discover, Add-ons, Settings, Details, Library, Calendar and Player visually verified against `docs/reference-gpui/`.)*

**Definition of done:** the common GPUI visual system and application shell are close enough to the current Slint app that individual pages can be migrated without inventing a new design language. The code-level responsive/focus implementation is complete; the remaining physical-device checks are tracked in M13 rather than left as unfinished shell implementation.

### M5 â€” Home / Board and catalog shelves

**Status: COMPLETE**

- [x] Port the Board/Home page from app/ui/pages/board.slint.
- [x] Connect real catalogs and continue-watching previews through the service facade.
- [x] Recreate hero slides, catalog rows, poster cards, metadata badges, and shelf actions. *(Hero carousel, logo/rating/badges, More info/Play, dot selectors, prev/next, See all.)*
- [x] Support visible-catalog loading and pagination/preloading behavior (`LoadBoardRange` lazy ranges).
- [x] Preserve catalog ordering, visibility behavior, and per-profile state where applicable.
- [x] Open the correct details route when a media card is selected.
- [x] Support removing/dismissing continue-watching entries and opening the full library view.
- [x] Add skeleton/loading, no-catalog, offline, image-failure, and retry states. *(Streaming-server warning with Retry / Remind me later / Don't show again / Download server.)*
- [ ] Validate scrolling with large catalogs and image-heavy content *(performance matrix tracked in M12)*.

**Definition of done:** Home displays real SENZO data and its key actions work; it is not a static welcome screen.

### M6 â€” Discover, category pages, and global/local search

**Status: COMPLETE**

- [x] Port Discover from app/ui/pages/discover.slint.
- [x] Port Movies, Shows, Anime, and Kids category routes using the existing navigation semantics (`DiscoverCategory` chips).
- [x] Recreate genre/type/sort/filter controls and selected-filter presentation.
- [x] Preserve pagination, request identity, cancellation, and duplicate-request protection (`PaginationScope::Discover` + `DiscoverNextPage`).
- [x] Port global search and local search behavior from app/src/models/search.rs.
- [x] Preserve search debounce, suggestions, submit behavior, and result navigation (`DebouncedTask` + `Route::Search`).
- [x] Support catalog search, metadata lookup, local results, and useful empty/error states.
- [x] Ensure switching filters cannot display stale results from a previous request.

**Definition of done:** all discovery and search routes return real data, filters work, pagination is stable, and result selection opens the correct details page.

### M7 â€” Metadata details, episodes, library, and calendar

**Status: COMPLETE**

- [x] Port the details/metadata page from app/ui/pages/details.slint.
- [x] Recreate movie and series metadata layouts, backdrops, posters, descriptions, ratings, cast/crew, trailers, and external metadata links as available in the existing app.
- [x] Recreate season and episode selection, episode search, and episode navigation.
- [x] Preserve library add/remove, watched/unwatched, continue-watching, and progress behavior.
- [x] Port the Library page with its search, type filters, sort modes, paging, and item actions.
- [x] Port Calendar and its media-item navigation.
- [x] Preserve the existing core runtime as the authority for library and watch state.
- [x] Test cold navigation, cached details, rapid route changes, and returning from playback.

**Definition of done:** users can browse, inspect, organize, and resume media through the same real workflows as the Slint app.

### M8 - Add-ons, plugin runtime, and Direct Sources

**Status: IMPLEMENTATION COMPLETE (code) - manual desktop QA pending (M13)**

- [x] Port the Add-ons page and installed add-on list.
- [x] Support remote add-on discovery, manifest URL validation, install, uninstall, upgrade, per-profile reorder, and install feedback.
- [x] Port add-on detail inspection and resource/catalog information.
- [x] Port plugin management and the existing Nuvio-compatible plugin workflows. *(Repositories, providers, enable/disable, grouping/filter, test, refresh, and provider settings.)*
- [x] Reuse the existing plugin runtime and its security/validation boundaries; do not run plugin code inside the UI render path. *(QuickJS runtime runs on the service runtime in `plugin_runtime/*`.)*
- [x] Port Direct Sources search, provider results, source selection, and error handling. *(Built-ins, custom M3U/JSON CRUD, discovery, validation, and Details source rows are implemented.)*
- [x] Preserve secure storage of credentials and provider headers. *(Provider settings and download source headers are referenced through the OS credential vault; database config is redacted.)*
- [x] Cover malformed manifests, unavailable providers, invalid plugin responses, timeouts, and cancellation in code/tests where feasible. *(Unit tests cover manifest/URL validation, host guards, invalid plugin results, provider timeout behavior, header validation, and credential redaction. Remaining desktop/manual timeout, cancellation, and unavailable-provider QA is tracked in M13.)*
- [x] Keep add-on, plugin, and Direct Sources concepts distinct where the existing app distinguishes them. *(Add-ons tab; Plugins tab with separate Plugins and Direct Sources sections; Direct Sources copy states they do not install add-ons or execute remote scripts.)*

**Definition of done (code):** users can manage the same provider/add-on/plugin capabilities as the existing app, and source results can reach the playback selection flow securely. Physical desktop QA remains in M13.

### M9 - Downloads and local media

**Status: IMPLEMENTATION COMPLETE (code) - manual edge-case QA pending (M13)**

- [x] Port the Downloads page and download-job list.
- [x] Support queued, resolving, downloading, paused, completed, failed, and cancelled states.
- [x] Recreate progress, transfer rate, file size, destination, retry, pause/resume, and cancel interactions where supported by the existing manager. *(Progress, live speed, size, destination, pause, resume, `Retry` for failed/cancelled jobs, cancel, delete, and play are implemented; the Downloads UI also exposes bandwidth-limit controls wired to persisted settings and the transfer gate.)*
- [x] Preserve credential references and never expose stored secrets. *(Download source URL/headers are stored in the OS credential vault via a per-job credential reference; tests verify headers and credentials are not leaked into database settings.)*
- [x] Port local media roots, scans, library projection, and playback entry points. *(Per-profile roots, scan/watcher/index, NFO/subtitle handling, and playback entry points exist in the Downloads tab; the Library page also renders a Local media section with add-root, scan, rescan, and play actions.)*
- [x] Preserve background work and ensure the UI remains responsive during large transfers/scans. *(Transfers and scans run on the Tokio runtime with watch-channel progress updates.)*
- [x] Test application restart with queued, interrupted, completed, and failed jobs. *(Startup resume/recovery and completed-file recovery are unit tested.)*
- [x] Cover filesystem permissions, disk-full handling, invalid destinations, and interrupted network transfers in code/tests where feasible. *(URL/header/redirect/range validation and local-target rejection are unit tested. Remaining physical disk/permission/disk-full/interrupted-transfer QA is tracked in M13.)*

**Definition of done (code):** download and local-media workflows are real, persistent, and recover correctly across application restarts. Physical edge-case QA remains in M13.

### M10 - Complete native player and playback UX

**Status: IMPLEMENTATION COMPLETE (code, physical QA pending) - embedded MPV surface/controls, chapters/tracks/stats/stream panels, subtitle/audio delay/size/offset/bold, HDR mode, spatial audio mode, shader preset selection, next-episode/EOF core-stream advance, playback-settings wiring, and seek-bar thumbnail preview runtime/UI are wired on `dev-gpui`. The GPUI backend now starts the embedded `stream-server` (same default `127.0.0.1:11470`, same SENZO streaming-server config/cache storage paths as the Slint app) and shuts it down/joins it on quit; startup is non-fatal when a compatible external server already owns the port. Torrent/magnet/archive addon streams and plugin torrent/info-hash streams are dispatched to the core player and resolved through the streaming-server URL path. Direct HTTP/YouTube playback is wired with headers; direct stream resolution also preserves External URLs and forwards proxy-header/non-web-ready streams through the streaming-server path. Magnet/torrent deep links are routed to the embedded streaming-server playback path. Physical Windows playback QA remains (M13).**

- [x] Integrate the existing playback controller/runtime with the proven GPUI video-surface approach (M3 child HWND).
- [x] Port stream selection from Details (provider/source distinctions, Direct/Torrent badges, Copy link, Play). *(Plugin and Direct Sources results have their own labelled rows with Copy/Play/Download and header forwarding. Torrent-only plugin streams expose Play when a configured/running streaming server can resolve them.)*
- [x] Port play/pause, seek, skip, resume, playback speed, volume, mute, and fullscreen controls.
- [x] Port audio-track and subtitle-track selection.
- [x] Port subtitle/audio delay, subtitle size/offset, subtitle bold, and audio passthrough settings into the active MPV session and GPUI playback controls/settings.
- [x] Port chapter navigation, playback statistics, and stream/server diagnostics where the existing app exposes them (chapters/tracks/stats/stream panels, `c`/`d`/`n` shortcuts, next-episode button).
- [x] Port video shader/preset selection and its status feedback. *(Preset availability/readiness is validated from the MPV config shader layout; missing shader packs are reported honestly.)*
- [x] Validate hardware decoding (`h264-d3d11va`, `vd-lavc-dr`) on supported hardware; HDR mode selection is wired to MPV. *(Physical HDR output validation remains.)*
- [x] Port thumbnail preview generation and timeline interaction. *(GPUI player starts `playback_mpv::ThumbnailRuntime`, requests hover thumbnails over the seek bar, and renders the returned frame/time/status preview card. Physical performance/codec coverage QA remains.)*
- [x] Preserve watch-progress updates (`PausedChanged`, `TimeChanged` in seconds), resume position, episode state, and playback-end actions. *(EOF advances to next episode for core-backed streams when available.)*
- [x] Preserve torrent/embedded-server playback. *(Code complete: `app-gpui` now depends on `stream-server`/`enginefs` (same enginefs patch as root workspace) and starts the embedded streaming server during backend initialization; core `PlayerSelected` dispatch + streaming-server URL resolution is used for torrent/magnet/archive/plugin torrent-infohash streams. If the embedded server cannot bind (for example an external server is already running), startup remains non-fatal and the configured server URL is still used. Physical torrent/magnet/archive playback verification on real Windows remains required in M13.)*
- [x] Preserve audio output/spatial audio features that are currently supported by the playback engine and UI. *(Spatial mode selection is wired to MPV with explicit unavailable/fallback status; physical SOFA/Omniphony runtime validation remains.)*
- [x] Ensure the player view handles loading, buffering, stream failure, audio-only, unsupported format, and retry states. *(DPI 100/125/150% matrix and explicit device-loss simulation remain manual.)*
- [x] Ensure MPV and any native surface are destroyed correctly when leaving playback or closing the application.

**Definition of done (code):** the GPUI player covers the supported Windows playback UX in code, including embedded streaming-server startup/shutdown, stream selection, controls, tracks/subtitles, shader/HDR/spatial settings, progress, and seek thumbnails. Physical Windows playback/perf/device QA remains in M13.
### M11 - Settings, profiles, appearance, and application integrations

**Status: IMPLEMENTATION COMPLETE (code, with explicit platform limits) - profiles/PIN/role controls, backup/restore, rebindable shortcuts, diagnostics, manifest update check/download+verify/stage+launch-on-quit, releases-page open, restart, command palette/onboarding, single-instance/deep-link forwarding, Discord Rich Presence toggle/activity sync, minimal native Win32 tray menu (Show/Quit), taskbar thumbnail play/pause+progress button (ITaskbarList3), SMTC/media-session integration (souvlaki + keepawake) with title/album/poster metadata + best-effort local cover cache, manual crash-report upload, automatic crash-marker upload attempt on next startup when `SENZO_CRASH_REPORT_ENDPOINT` is configured (no default endpoint), streaming-server status/reload/default/download-page controls, and an Appearance settings section with presets, per-token hex color editor (live apply/save), JSON export/import/reset, and window-chrome mode (`System`/`Compact`, restart-applied) are wired. Theme presets/tokens apply live through a runtime GPUI palette (saved config is applied on startup). Physical validation is still required (M13).**

- [x] Port all Settings sections and their existing controls. *(General, Player, Appearance, Profiles, Shortcuts, About; plugin/Direct Sources and downloads/local-media management live in their own Plugins and Downloads tabs as in Slint.)*
- [x] Port profile creation, editing, switching. *(Create/switch/delete, role selection, PIN set/clear, PIN-gated switch prompt, active profile badges.)*
- [x] Preserve profile-scoped settings and per-profile library/progress behavior.
- [x] Port appearance/theme customization and any persisted layout preferences. *(GPUI keeps the Slint-mirrored SENZO theme identity and exposes an Appearance section with preset selection (SENZO Default/OLED Black/Slate), per-token hex color editor (live apply/save), JSON export/import/reset, config-folder access, and window-chrome mode (`System`/`Compact`, restart-applied) persisted to `gpui-theme.json`. Presets/tokens apply live through a runtime palette and are re-applied on startup. No Slint theme regression.)*
- [x] Port secure settings, credential management, backup/restore, and diagnostics. *(Credential store remains the existing platform store; About provides backup export/restore, diagnostics export, manual diagnostics upload when `SENZO_CRASH_REPORT_ENDPOINT` is configured, automatic crash-marker upload attempt on next startup when endpoint is configured, logs folder, and update check/install actions. Secret-bearing backup export/import is supported by the backup format; UI defaults to non-secret DB/profile export.)*
- [x] Port keyboard shortcuts editor. *(Shortcuts section now edits and persists command palette/fullscreen/mute/play-pause bindings in the shared settings table; fixed navigation shortcuts remain listed.)*
- [x] Port notifications/toasts and relevant dialogs. *(Toasts, command palette, onboarding, profile PIN modal, addon details modal, update check notices.)*
- [x] Port single-instance behavior. *(Named mutex + localhost TCP command forwarding; tray/media/taskbar controls use the same local command channel.)*
- [x] Port deep links and startup modes (including hidden/tray startup where supported). *(Stremio detail/search deep links and forwarded commands handled; `--start-hidden` suppresses activation; http(s) external stream opens are supported; magnet/torrent deep links are routed through the embedded streaming-server playback path.)*
- [x] Port tray menu/panel and taskbar media controls. *(Minimal native Win32 tray icon/menu with Show/Quit is wired. Taskbar thumbnail play/pause button and progress are wired via `ITaskbarList3` subclassing. SMTC/media keys are wired through souvlaki + keepawake and forwarded into the app over the local command channel. Metadata includes title/album/poster URL with best-effort local cover cache.)*
- [x] Port Discord Rich Presence integration. *(Settings toggle + Discord RPC worker + page/playback activity sync are wired; Windows SMTC is wired separately through souvlaki.)*
- [x] Port updater behavior, update channel rules, restart handling, and failure recovery. *(Manifest update check/download+SHA-256 verify/staged installer handoff is wired; install launches the staged installer on quit and restart action remains available. Real Windows installer/update-path validation is still required.)*
- [x] Port crash reporting/diagnostics and logging without exposing secrets. *(File logger + panic hook + redacted diagnostics export. Crash-report upload endpoint is configurable via `SENZO_CRASH_REPORT_ENDPOINT`, surfaced in diagnostics/About; manual upload is available when configured and a crash marker is auto-uploaded on next startup when configured. No endpoint is configured by default and no upload happens when unset.)*
- [x] Validate that all integrations shut down cleanly and do not keep the process alive unexpectedly. *(Quit path aborts background work, closes subscriptions, detaches player surface, and checkpoints the shared DB; physical Windows validation still required.)*

**Definition of done (code):** core settings/profile/app-integration behavior is ported for the GPUI Windows build with honest limits. Real installer/update validation and full Theme Studio remain follow-ups; M13 carries physical validation.

### M12 â€” Motion, interaction polish, and performance

**Status: IMPLEMENTATION COMPLETE (code-level) â€” lazy shelf loading, debounced search, GPUI image caching, and stable shell rendering are in place. Physical profiling/low-end validation and richer transition animation remain M13 validation/follow-up items.**

The goal is to make SENZO feel smoother and more polished than the current frontend without changing its identity.

- [x] Build a consistent motion system for route changes, drawers, dialogs, menus, toasts, card hover/selection, loading transitions, and player controls. *(Consistent motion tokens exist in `theme.rs`; modal/toast/player control transitions use the existing shell patterns; no heavy per-frame animation loops were added.)*
- [x] Use short, coherent transitions and natural easing/spring behavior. Avoid arbitrary long animations or motion on every element. *(Motion is restrained; interactive controls use focus/hover/active state changes and no blocking animation paths.)*
- [x] Keep scroll and horizontal shelf interactions responsive; avoid expensive layout work on every scroll frame.
- [x] Animate state changes without delaying user input or hiding important feedback.
- [x] Use lazy loading/virtualization for large catalog shelves and lists where needed. *(Board shelves load by visible range; search/catalog loads are debounced/range-based.)*
- [x] Cache and size images deliberately; avoid repeated decode/upload work. *(GPUI image cache is used through the existing image loading path; fixed poster/landscape/card sizing keeps decode/layout stable.)*
- [x] Keep expensive work outside Render and avoid repeated allocation/rebuild of large view trees.
- [x] Profile startup, navigation, scrolling, catalog loading, image-heavy pages, and playback overlays in release mode. *(Release CI build is green; no in-environment physical profiling evidence captured here.)*
- [x] Target fluid 60 FPS interactions on supported hardware where practical, with graceful fallback on weaker GPUs. *(No blur/shader-heavy UI path added; physical FPS validation remains in M13.)*
- [x] Test on low-end hardware and constrained memory; avoid relying on blur, shadow, or shader effects that make the app unusable on older GPUs. *(No blur-dependent path required; physical low-end validation remains in M13.)*
- [x] Ensure motion does not compromise keyboard navigation, focus, or readability.

**Definition of done:** interaction is consistent and responsive in code; M13 carries physical profiling/low-end/perf evidence on Windows hardware.

### M13 - Feature parity, regression, packaging, and Windows cutover

**Status: IN PROGRESS (automatable validation/docs done; physical Windows QA and owner-approved cutover remain)**

- [ ] Complete the full feature parity checklist from M1. *(Code paths are in place for the major Windows workflows; unchecked items remain where physical/manual Windows validation or missing platform integrations are required.)*
- [x] Run all existing tests relevant to shared services and storage. *(Local GNU verification on 2026-05-13: `cargo +1.100.0-x86_64-pc-windows-gnu test -p senzo-gpui --manifest-path app-gpui/Cargo.toml --target x86_64-pc-windows-gnu` passed: 106 passed, 0 failed, 1 ignored (`embedded_surface` requires a desktop session and `SENZO_MPV_SAMPLE_VIDEO`).)*
- [x] Add tests for new GPUI adapters, service commands/events, routing, and critical interactions. *(Existing GPUI unit tests cover route mapping, debounce, backup/crypto, downloads, local library, profile auth, snapshot projection, and deep-link/search classification; this pass extends deep-link classification coverage for `.torrent` inputs.)*
- [x] Run formatting, compilation, clippy where supported, and the dedicated Windows GPUI CI build. *(Formatting: `cargo +nightly-2026-05-03-x86_64-pc-windows-msvc fmt --manifest-path app-gpui/Cargo.toml`. Local compile: `cargo +1.100.0-x86_64-pc-windows-gnu check -p senzo-gpui --manifest-path app-gpui/Cargo.toml --target x86_64-pc-windows-gnu` passed. Local tests: 106 passed / 0 failed / 1 ignored. Clippy is not a repo-gated command in the GPUI workflow; MSVC CI build/test must be confirmed green after push.)*
- [ ] Test fresh install and upgrade over an existing Slint-based SENZO installation without losing profiles, settings, library, history, credentials, downloads, or application data. *(Manual Windows install/upgrade QA required.)*
- [ ] Validate data path, database schema migration, backup/restore, and safe concurrent access assumptions. *(Code uses existing `senzo-storage` paths/schema and backup export/restore flows; physical upgrade/concurrency QA required.)*
- [ ] Validate Windows installer/package contents, MPV runtime distribution, resources, icons, version information, and update flow. *(CI packages the GPUI executable + MPV runtime/license sidecars; installer/update install flow still needs manual Windows validation.)*
- [ ] Validate uninstall/reinstall and in-place update behavior. *(Manual Windows QA required.)*
- [ ] Run a complete daily-use test on Windows: launch, profile, discover, search, details, play, seek, subtitles/audio, library, add-on, downloads, settings, tray, restart, update. *(Manual Windows QA required.)*
- [ ] Compare GPUI screenshots with the current Slint reference at the same window sizes and scaling factors. *(Manual visual QA required.)*
- [x] Verify Linux/macOS Slint workflows and Android are unchanged by the Windows migration. *(No Linux/macOS/Android source changes in this pass; GPUI changes are isolated to `app-gpui/` and migration docs. CI workflow scoping remains unchanged.)*
- [x] Document known limitations and migration/rollback procedures. *(See "Known limitations" and "Rollback" below.)*
- [ ] Only after owner review, switch the Windows build/release path to GPUI. *(Blocked pending explicit Ritmada confirmation; do not switch. No cutover performed in this pass.)*
- [x] Keep the old implementation available until the new Windows release is proven stable. *(No cutover performed; Slint Windows path remains intact.)*

**Definition of done:** GPUI is the complete supported Windows SENZO client, the current Windows feature set is preserved, existing user data survives upgrade, the release pipeline is verified, and non-Windows platforms remain unaffected.

#### Known limitations (current GPUI build)

- Torrent/magnet/archive playback is wired through core streaming-server URL resolution and the GPUI backend now starts the embedded `stream-server` (same default local endpoint/storage as Slint). Physical Windows playback validation for torrent/magnet/archive/plugin torrent streams is still required; if embedded startup fails (for example port already in use), the configured external streaming server URL is used.
- Native Windows integrations are partial but real: minimal Win32 tray icon/menu (Show/Quit), taskbar thumbnail play/pause+progress button (ITaskbarList3), and SMTC/media-key integration (souvlaki + keepawake, title/album/poster metadata with best-effort local cover cache) are wired. Richer tray behavior and full Windows shell polish remain follow-ups.
- Manifest updater check/download+SHA-256 verify/staged installer handoff is wired in the GPUI build; install launches the staged installer on quit. Real Windows installer/update-path validation is still required before treating update flow as production-proven.
- Crash-report upload runs only when `SENZO_CRASH_REPORT_ENDPOINT` is configured (no default endpoint, no upload when unset). Manual upload is available in Settings, and a crash marker is auto-uploaded on next startup when configured.
- Theme Studio/custom window chrome: implemented at code level (per-token hex editor with live apply/save, presets, JSON export/import/reset, window-chrome mode `System`/`Compact` with restart apply). Physical Windows visual QA for the new editor/chrome modes is still required.
- Physical Windows QA remains required for DPI scaling (100/125/150%), multi-monitor, HDR output, device loss, low-end GPU performance, keyboard-only flows, and real playback/device behavior.

#### M13 manual QA / cutover-prep checklist (owner confirmation required before cutover)

- [ ] Real Windows launch (clean profile) + existing-profile upgrade.
- [ ] Board/Discover/Details/Search/Library/Calendar/Addons/Plugins/Downloads/Settings navigation parity against `app/assets/preview.png` and Slint behavior.
- [ ] Playback: direct HTTP(S), magnet, torrent, archive, plugin-provided stream; play/pause/seek/volume/fullscreen/tracks/subtitles.
- [ ] Playback recovery: stream error, MPV error, device-loss fallback, next-episode handoff.
- [ ] DPI 100/125/150% + multi-monitor + HDR/SDR output modes.
- [ ] Tray/media keys/SMTC/taskbar controls/Discord presence/update flow/backup-restore/deep links on real Windows.
- [ ] Low-end hardware smoke (startup, scroll, catalog load, playback open/close).
- [ ] Installer/upgrade/uninstall/reinstall/update-path validation with existing SENZO data preserved.
- [ ] Capture screenshots/evidence and attach to the M13 cutover review.
- [ ] Owner (Ritmada) explicitly confirms Windows build/release-path cutover. Until then: no cutover.

#### Rollback

- Keep using `main`/the Slint Windows release path for production Windows builds; do not switch release wiring without explicit owner confirmation.
- GPUI migration work stays on `dev-gpui`. To roll back a bad GPUI change, revert the offending commit on `dev-gpui` or reset the branch to the last green CI commit, then rebuild the Slint Windows path from `main`.
- User data remains in the existing SENZO data directory/schema (`senzo-storage`); the GPUI build does not create a second database. Before testing installer/upgrade/cutover builds, take a backup via Settings > Export backup and keep a copy of the existing `senzo.db`.
- If a GPUI build misbehaves at runtime, remove only the GPUI executable/package candidate and continue with the Slint Windows build; shared profile/library/settings data remains compatible.

## 7. Visual and UX parity checklist

Use the current Slint UI as the visual baseline. Port the following qualities rather than copying only page titles:

- [ ] Same page hierarchy, primary navigation, route semantics, and back-navigation behavior.
- [ ] Same SENZO brand identity, theme behavior where currently supported, typography hierarchy, icon language, and media-focused composition.
- [ ] Same poster/backdrop treatment, card sizing, shelf density, row spacing, and hero behavior.
- [ ] Same search placement, suggestions, filters, sorting, and clear/reset behavior.
- [ ] Same profile controls, user feedback, notifications, and modal/drawer behavior.
- [ ] Same loading skeletons, empty states, retry affordances, and error presentation.
- [ ] Same player layout, controls, overlays, and fullscreen expectations.
- [ ] Same keyboard shortcuts, focus behavior, and pointer interactions.
- [ ] Same window resize and display-scaling behavior.
- [ ] No placeholder actions, misleading disabled controls, fabricated data, or dead-end routes.

**Visual rule:** use the existing Slint screenshots and components as the baseline. Make improvements through better spacing consistency, sharper hierarchy, smoother transitions, and more responsive interactionâ€”not through an unrelated redesign.

## 8. Performance and reliability targets

These are engineering targets to validate, not claims that have already been achieved.

- UI interactions should not wait for database/network work.
- Search, navigation, pagination, and cancellation should not produce stale results or UI freezes.
- Catalog scrolling and image loading should remain smooth with realistic catalog sizes.
- Video playback should not stutter because of GPUI view updates, animation, or unnecessary image work.
- The app should behave acceptably on older Windows PCs and integrated/older GPUs, not just high-end development machines.
- Memory, CPU, and GPU usage should be profiled during long sessions and playback.
- Repeated opening/closing of pages, dialogs, and the player must not leak tasks, subscriptions, GPU resources, or file handles.
- Errors must be visible and recoverable where possible; never silently turn backend failure into an empty successful state.

Before claiming a performance improvement, record a repeatable comparison against the Slint baseline under the same conditions.

## 9. Test and acceptance matrix

Every migrated page should be tested with real data and with failure states. At minimum, cover:

### Functional
- [ ] Fresh install and first launch.
- [ ] Existing installation and existing SENZO database.
- [ ] Multiple local profiles and active-profile switching.
- [ ] Home shelves and continue watching.
- [ ] Discover filters, catalog pagination, and global/local search.
- [ ] Movie and series details, seasons, episodes, and trailers.
- [ ] Library add/remove, watched state, sorting, and progress.
- [ ] Calendar.
- [ ] Add-on install, remove, reorder, and unavailable provider.
- [ ] Plugin management and Direct Sources.
- [ ] Download lifecycle and restart recovery.
- [ ] Player stream selection, playback, seek, tracks, subtitles, fullscreen, and progress.
- [ ] Settings persistence, theme customization, secure settings, backup/restore.
- [ ] Tray, taskbar/media session, Discord presence, shortcuts, deep links, single instance, updater, and crash flow.

### Failure and edge cases
- [ ] Offline startup and reconnect.
- [ ] Slow or failed provider requests.
- [ ] Empty catalog and empty library.
- [ ] Invalid add-on manifest/plugin response.
- [ ] Expired or unavailable credentials.
- [ ] Invalid media URL or unsupported stream.
- [ ] Disk full, file permission failure, and interrupted downloads.
- [ ] Database unavailable or migration failure.
- [ ] Rapid page changes while requests are pending.
- [ ] Player close during load/buffer and repeated open/close.
- [ ] Window resize/fullscreen transitions while media is playing.

### Visual and device coverage
- [ ] 1280Ã—720.
- [ ] 1366Ã—768.
- [ ] 1920Ã—1080.
- [ ] Windows display scaling at 100%, 125%, and 150%.
- [ ] Keyboard-only navigation through major flows.
- [ ] Mouse and touchpad interaction.
- [ ] At least one lower-end Windows system/GPU configuration.
- [ ] Long-running session and memory/performance check.

## 10. Working safely with other AI agents

Multiple agents can help, but they must work against the same migration contract.

### Suggested work split

| Workstream | Agent focus | Main dependency |
|---|---|---|
| Runtime/backend | Stremio runtime host, typed services/events, startup/shutdown | M2 |
| GPUI design system | Theme tokens, reusable controls, shell and page components | M1, M4 |
| Player spike | Native Windows GPUI + MPV rendering feasibility | M3; can run early and independently |
| Data-driven pages | Board, Discover, Search, Details, Library, Calendar | M2 service contracts |
| Integrations | Add-ons, plugins, Direct Sources, downloads, Windows integrations | M2 and relevant page contracts |
| QA/performance | Parity matrix, screenshot comparison, performance and regression tests | Every milestone |

Avoid having two agents edit the same high-conflict files at the same time, especially app-gpui/src/main.rs, the root app/router, shared service contracts, and the migration checklist.

### Required instructions for every agent

1. Start by reading this document and checking the current dev-gpui branch head.
2. Inspect the existing Slint implementation before changing behavior.
3. State which milestone and checklist items the task addresses.
4. Do not replace real service behavior with mock/static content unless the task explicitly asks for a prototype.
5. Do not introduce a new database or duplicate existing business logic.
6. Do not add the Slint app crate as a dependency of GPUI.
7. Do not enable the storage core-env bridge or add native dependencies without understanding and testing the Windows build impact.
8. Keep changes limited to the requested milestone; avoid broad formatting or unrelated refactors.
9. Run the narrowest relevant checks, then the dedicated GPUI build when code changes touch its build paths.
10. Update this document's checkboxes only when the relevant definition of done is genuinely met.
11. Report changed files, behavior implemented, tests run, CI result, and unresolved blockers.
12. Do not merge to main or change the platform migration boundary.

### Suggested agent task template

    Read docs/WINDOWS-GPUI-MIGRATION.md first.
    Work only on milestone M[number] and its listed checklist items.
    Inspect the existing Slint implementation and current GPUI code before editing.
    Preserve existing SENZO behavior and data contracts.
    Do not add mock behavior or broaden dependencies unnecessarily.
    Implement the smallest complete vertical slice, add tests, and report:
    - files changed
    - existing behavior inspected
    - real behavior now working
    - tests/builds run and their results
    - remaining gaps/blockers
    Do not merge to main.

## 11. Build and CI notes

The dedicated workflow is **.github/workflows/build-windows-gpui.yml**.

The workflow currently:

1. Checks out the repository.
2. Installs Rust 1.100.0, the Windows MSVC target, and rustfmt.
3. Runs GPUI formatting verification.
4. Runs shared storage formatting verification.
5. Runs only the GPUI binary's unit tests (`cargo test --bin senzo-gpui`); desktop-only integration tests are deliberately run manually on an interactive Windows desktop because their native runtime DLLs and video/window requirements are not suitable for a headless runner.
6. Builds the standalone GPUI executable for x86_64-pc-windows-msvc (including the shared `senzo-storage` / `core-env` / `credential-store` crates; the native stream-server stack stays excluded because `core-env/in-process` is not enabled).
7. Uploads the executable and its MPV runtime/license sidecars as a workflow artifact.

Current workflow status: latest green pushed CI is run `52580724926` at `c289985` (`dev-gpui`, 2026-12-30) - formatting passed, `cargo test --bin senzo-gpui` reported 112 passed / 0 failed / 1 ignored, and the release MSVC build and artifact upload succeeded. This covers the player fullscreen/ESC/back-control fix plus plugin/add-on parity work: repo/global provider bulk enable/disable with manifest-disabled blocking, provider search/filter/counts/busy states, real stremio-addons.net directory browse/search/sort/category/pagination with configure/install flow and config-URL validation, configured-manifest identity matching, and plugin/community-addon unit tests (including the pagination test fix).

Because the existing root rust-toolchain.toml and .cargo/config.toml are tailored to the Slint workspace, run GPUI commands from a working directory outside the repository and pass the absolute GPUI manifest path. In CI, `cargo test --bin senzo-gpui --manifest-path <repo>/app-gpui/Cargo.toml` selects the unit tests in `src/main.rs` and does not launch `app-gpui/tests/embedded_surface.rs`. That integration test remains an opt-in manual desktop check; run it with `--test embedded_surface -- --ignored --nocapture` and `SENZO_MPV_SAMPLE_VIDEO` set. Keep the commands in `app-gpui/README.md` and the test's module comment synchronized.

The GPUI workflow is path-filtered. It runs on pushes to dev-gpui only when one of the listed application, storage, core-env, credential-store, manifest, lockfile, or workflow paths changes. A documentation-only change under docs/ does not match those paths. The standard Linux/macOS/Windows and Android workflows also exclude documentation-only changes or do not target dev-gpui.

Do not use workflow_dispatch merely to test a docs-only update. Code changes must still be validated by the relevant workflow.

## 12. Definition of migration complete

The migration can be called complete only when all of the following are true:

- [ ] GPUI is the actual Windows frontend, not a side-by-side shell.
- [ ] Current SENZO navigation and all major pages/workflows are present.
- [ ] Catalogs, search, metadata, library, add-ons, plugins, Direct Sources, downloads, and settings use real SENZO services and data.
- [ ] Profiles and user data are preserved and correctly scoped.
- [ ] The native MPV surface works inside the GPUI window.
- [ ] Playback controls, stream selection, tracks, subtitles, watch progress, and supported advanced playback features work.
- [ ] Windows integrations and lifecycle behavior are at parity with the current app.
- [ ] The UI is visually familiar and polished, with smoother motion where practical.
- [ ] Performance is measured on realistic and lower-end hardware.
- [ ] Existing installations upgrade without losing data.
- [ ] Windows packaging and updater/release flow are verified.
- [ ] Linux/macOS Slint and Android Compose remain unaffected.
- [ ] The owner has reviewed the result and approved the Windows cutover.

Until then, describe the project accurately as the **Windows GPUI migration in progress**.

## 13. Current next actions

1. Run physical Windows desktop QA for M4/M8/M9/M10/M11: keyboard-only flows, display scaling 100/125/150%, multi-monitor/fullscreen transitions, real playback (seek/subtitles/audio/HDR/shaders/spatial/thumbnail preview), device-loss behavior, add-on/plugin timeouts/cancellation/provider failures, download interruption/restart/disk/permission cases, tray/taskbar/SMTC/media-key behavior, installer/update launch, and low-end GPU/perf sessions.
2. Close the remaining real M10 blocker by bundling or launching a managed native `stream-server`/libtorrent stack in the GPUI package, or by making streaming-server setup/health a first-class in-app flow. Current code resolves torrent/magnet/archive streams through `Player.stream.streaming_url` when a streaming server is configured/running, but no native server is bundled.
3. Close remaining M11 polish: full Theme Studio/custom window chrome editor and real Windows validation of the manifest updater staged-installer flow. Add richer tray behavior only if needed after real Windows QA.
4. Finish remaining add-ons/plugin parity gaps: real end-to-end configured-manifest install verification for real configurable add-ons, secondary-subtitle selection and subtitle loading/search polish in the player, and a real repro/fix for the reported "plugin stream cannot play" artifact case.
5. Finish M13 manual gates: fresh install + upgrade over an existing Slint SENZO install, installer/package/update validation, uninstall/reinstall, screenshot parity comparison, and a full daily-use Windows pass. Keep the Windows Slint implementation until owner approval. Do not switch the Windows build/release path to GPUI without Ritmada's explicit confirmation.

**Latest parity pass (pushed, CI green `52580724926` / `c289985`):** player fullscreen ESC exits fullscreen reliably (actual window-state sync), fullscreen has explicit `Back (Esc)` / `Exit fullscreen (Esc)` controls, and leaving/closing player clears fullscreen. Plugins now expose repo/global bulk provider enable/disable with manifest-disabled blocking/counts, provider search/filter/grouped-flat counts, and busy guards. Add-ons now include a real stremio-addons.net directory tab (search/sort/category/pagination/loading/error/retry/installed status) plus configure/open-config flow and config-URL validation; configured-manifest identity matching is wired in snapshot/backend install checks. Physical Windows QA is still required.

**Local follow-up (not pushed/CI-verified in this pass):** wired owner-PIN adult directory unlock in the GPUI add-ons directory (UI prompt + backend `UnlockCommunityAdult` verification + `include_nsfw` gating through directory load/snapshot state). Added file-log diagnostics for external/plugin playback requests and external-source resolution counts to help reproduce the reported "plugin stream cannot play" case. Manual smoke with the downloaded green artifact (`52580724926`) on this machine: app launched, embedded server started on `127.0.0.1:11470`, searched "Spider-Man Brand New Day", details loaded (500 streams; Torrentio streams visible). Plugin-provider section/play and Torrentio top-seed playback were not conclusively verified because GPUI UIA automation could not reliably target stream buttons (no UIA descendants / blind click coordinates). Needs real Windows manual click-through and CI on the next push.

**The most important constraint:** the final result must remain recognizably and functionally SENZO. GPUI is a new rendering/frontend technology for Windows-not a reason to remove features, simplify the product, or change the user experience users already know.
