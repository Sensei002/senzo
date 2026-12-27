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

The GPUI frontend now hosts the real SENZO Stremio core runtime through the shared `core-env` / `senzo-storage` stack: it opens the existing local database, hydrates the active profile's core buckets, constructs the same `AppModel` as the Slint app, dispatches initial catalog/library/add-on loads, and streams immutable snapshots into the GPUI entity.

Home renders real Board catalogs and Continue Watching from that runtime, with a details preview using real metadata, loading skeletons, per-catalog error states, and a working **Refresh catalogs** action. Poster artwork is loaded through a rustls-backed GPUI `HttpClient`.

The remaining sidebar sections are still honest migration placeholders. Discover, Search, Library, Calendar, Add-ons, Plugins, Direct Sources, Downloads, Settings, profiles, and native libmpv playback inside a GPUI window are not ported yet. See `docs/WINDOWS-GPUI-MIGRATION.md`, `docs/WINDOWS-GPUI-AUDIT.md`, and `docs/MPV-GPUI-SPIKE.md` for the live roadmap and technical findings.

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

1. **Shared storage + real core runtime (complete for the Home vertical slice):** both desktop frontends use the same SENZO database, application-data paths, `DesktopEnv`, and Stremio core model.
2. Extend the service facade with typed commands and port Discover, Search, and full Details/Library flows onto real data.
3. Port settings, profiles, plugins, Direct Sources, and downloads onto the shared service layer.
4. Prove a native Windows libmpv rendering surface, including resize, fullscreen, subtitles, audio tracks, hardware decoding, and HDR.
5. Replace the temporary GPUI shell screens with the complete SENZO Windows experience, then switch Windows packaging after feature and playback checks pass.
