# SENZO Windows GPUI frontend

This directory is the dedicated Windows desktop UI migration track.

## Scope

- Target: Windows x64 only.
- UI framework: GPUI from Zed Industries.
- Language: Rust.
- Existing Linux and macOS desktop clients remain on their current Slint implementation.
- Android remains Kotlin with Jetpack Compose.
- The existing Slint application and its backend have not been removed or rewritten by this package.

## Current milestone

The GPUI frontend hosts the real SENZO Stremio core runtime through the shared `core-env` / `senzo-storage` stack: it opens the existing local database, hydrates the active profile's core buckets, constructs the same `AppModel` as the Slint app, and streams immutable snapshots into the GPUI entity through a typed `ServiceCommand` / `EventHub` facade.

Implemented screens and workflows:

- **Shell & navigation:** Slint-style header (centered search, profile menu, fullscreen), horizontal tab rail, page header with route history Back/Forward, toasts, modals, and keyboard shortcuts.
- **Board / Home:** streaming-server warning, hero carousel with auto-rotation and hover pause, Continue Watching with remove actions, lazy-loaded catalog shelves, and refresh/error states.
- **Discover & category filters:** type/catalog/genre/extra filters, poster grid, pagination, metadata preview panel, and add-on install prompt.
- **Search:** debounced local suggestions, global search input, per-catalog result shelves, and per-catalog pagination.
- **Details:** backdrop/poster/logo, genres/cast/directors, spoiler control, Library and watched actions, seasons/episode search, stream filter, Copy link, and Play.
- **Library & Calendar:** type/sort filters, watched/remove actions, load more, month navigation, and detail navigation.
- **Add-ons:** installed list, remote catalog, install-by-URL, uninstall, details modal, and protected-add-on badges.
- **Settings:** General, Player, Profiles, Shortcuts, About; persists core settings and profile switching/creation/deletion through the shared database.
- **Player:** native child-HWND embedded MPV (`vo=gpu` + `wid`) docked above a GPUI controls strip with play/pause, seek, skip, speed, mute, volume, audio/subtitle tracks, fullscreen, keyboard shortcuts, and watch-progress sync.

Still honest placeholders / not yet ported: Plugins runtime and Direct Sources (M8), Downloads manager and local media library (M9), advanced playback features such as video shaders, thumbnail previews, statistics, spatial audio UI and torrent/streaming-server playback (M10), and Windows integrations such as tray, taskbar/SMTC media controls, Discord Rich Presence, updater, crash reporting, deep links, custom window style, PIN-protected profiles, Theme Studio and shortcut editor (M11). See `docs/WINDOWS-GPUI-MIGRATION.md`, `docs/WINDOWS-GPUI-AUDIT.md`, and `docs/MPV-GPUI-SPIKE.md` for the live roadmap and technical findings.

## GPUI pin

The app pins the standalone upstream zed-industries/gpui repository at commit 66c3bc717f3930b216031296cecaadd5b5f78767. Keep gpui and gpui_platform on the same revision. GPUI is pre-1.0, so upgrades should be deliberate and validated by the Windows workflow.

## Build on Windows

Install Rust 1.100.0 with the MSVC target and rustfmt, plus the Visual Studio C++ Build Tools. The repository root pins an older nightly for the existing desktop workspace, and its `.cargo/config.toml` contains nightly-only profile rustflags. Cargo loads configuration from the working directory upward, so run the explicit `+1.100.0` commands from a directory outside this repository and pass an absolute `--manifest-path`:

    cargo +1.100.0 run --release --manifest-path <repo>\app-gpui\Cargo.toml

To build the Windows executable:

    cargo +1.100.0 build --release --manifest-path <repo>\app-gpui\Cargo.toml --target x86_64-pc-windows-msvc

Replace `<repo>` with the checkout path. This ensures the GPUI package uses the upstream-compatible standard library without inheriting the root workspace's nightly-only Cargo configuration.

The executable is named senzo-gpui.exe.

## Next migration milestones

1. **Shared storage + real core runtime (complete):** both desktop frontends use the same SENZO database, application-data paths, `DesktopEnv`, and Stremio core model.
2. **Typed service facade + M4–M7 + M3 embedded playback (implemented):** shell/theme parity, Board, Discover, Search, Details, Library, Calendar, Add-ons, Settings, profiles, and native child-HWND MPV playback verified on a Windows desktop session.
3. Port M8 Plugins runtime and Direct Sources, and M9 Downloads manager and local media library.
4. Complete M10 advanced playback features (shaders, thumbnails, diagnostics, spatial audio UI, torrent/server playback) and M11 Windows integrations (tray, media controls, updater, deep links, appearance studio).
5. Finish M12 motion/performance polish and M13 parity review and Windows packaging cutover after owner approval.

## Verification

- Binary unit tests: 39 passing (`cargo +1.100.0 test --bin senzo-gpui --manifest-path <repo>\app-gpui\Cargo.toml`). Select the binary target explicitly so headless CI does not launch the desktop-only integration-test harness.
- Manual embedded MPV surface test: from a working directory outside the repository root, set `SENZO_MPV_SAMPLE_VIDEO` to a local MP4 path and run `cargo +1.100.0 test --manifest-path <repo>\app-gpui\Cargo.toml --test embedded_surface -- --ignored --nocapture` (requires an interactive Windows desktop session; exercises 3 create/play/pause/seek/stop cycles).
- End-to-end desktop check: Details → Play on a direct HTTP MP4 stream renders inside the GPUI window, advances the seek bar, plays audio, enters/exits fullscreen, and destroys both child HWNDs on close.
