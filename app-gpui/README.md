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

The first milestone establishes a standalone native GPUI window, a dark SENZO shell, and working section navigation. The GPUI executable now opens SENZO's existing local database through a shared `senzo-storage` crate. The existing Slint app re-exports that same crate, so both desktop frontends use one database implementation and one application-data path. The GPUI shell reads and displays the active local profile.

Catalog, search, metadata, add-on, library, download, and playback screens are still migration placeholders; they do not display fabricated data. The Stremio core runtime has not yet been attached to GPUI, and native libmpv rendering inside a GPUI Windows window remains unvalidated.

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

1. **Shared storage foundation (complete):** both desktop frontends use the same SENZO database and application-data path implementation.
2. Initialize the Stremio core runtime in GPUI and connect real catalogs, search, metadata, add-ons, library, and local profile actions.
3. Port settings, plugins, and downloads onto the shared service layer.
4. Prove a native Windows libmpv rendering surface, including resize, fullscreen, subtitles, audio tracks, hardware decoding, and HDR.
5. Replace the temporary GPUI shell screens with the complete SENZO Windows experience, then switch Windows packaging after feature and playback checks pass.
