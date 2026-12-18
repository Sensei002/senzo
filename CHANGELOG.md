# Changelog

This file records notable changes to SENZO relative to the initial source snapshot.

## 0.2.3 - 2026-12-18

### Interface

- Theme Studio now fills the window: the workspace, every tab's scroll view and the live canvas stretch to the full page, and the Motion Lab overlays the page instead of consuming its height. Reset Default and the SENZO Cyan preset restore the official brand palette.
- Board catalogue shelves show up to four poster rows instead of a single horizontal strip, with enough catalogue cards projected to fill them. Continue Watching stays a single row.
- Navigation gained labelled auto-collapsing rail behaviour, accent focus rings, keyboard shortcut guidance and the Ctrl+K command palette. Route changes use a directional transition with an outgoing-page host.
- Cards, shelves, skeletons and the hero now share a restrained motion language, with a live Motion Tuning Lab. The player has ambient backlighting and an independent up-next countdown with a progress rail.
- In-app toasts, undo actions, actionable empty states and copy-link confirmations replace silent state changes. Details open with a continuous poster-to-backdrop morph and a cinematic backdrop.
- A release-build timer no longer leaves Board shelves invisible while still clickable, and the remaining Clippy warnings are resolved.

### Plugins

- Refresh and Test buttons now show a rotating spinner and explicit Refreshing… / Testing… state until the work finishes, then return to their normal enabled labels.
- Plugin state is projected on the UI thread while network work stays on background workers, so per-repository and per-provider progress updates reach the interface reliably instead of only changing the top-level Working state.

### Discord Rich Presence

- The currently playing movie or series poster is now shown in Discord instead of the SENZO application icon. Extensionless metahub artwork URLs are normalised so Discord's image proxy can fetch them, with unit tests covering the rewrite.

### Documentation

- README now includes a Support SENZO donation section.

## 0.2.2 - 2026-12-03

### Plugins

- SENZO now ships with its own provider repository, [senzo-plugin](https://github.com/Sensei002/senzo-plugin). It is installed on first launch, arrives with its providers ready, is refreshed with everything else, and is marked **Built in** on desktop and Android, so it cannot be removed by accident and never has to be added again.
- The All-in-One Nuvio repository that used to be installed by default is removed, together with the providers it left behind; the plugin itself is gone, not hidden. Repositories added by URL are untouched and stay removable.
- Removing a repository that is built in is refused with a message that points at the per-provider switches instead of dropping the sources.

### Sources

- Provider scripts are fetched in the background when the Plugins tab opens and after a refresh, so the first search no longer pays for the download.
- Android no longer waits for the whole repository: each provider's sources are shown the moment they arrive, in completion order, and one failing provider cannot hold up or cancel the others.
- Android starts playback after a shorter cushion of buffered media. The threshold is a duration, so a 4K HEVC source used to download several times the data of an H.264 one before the first frame; high-bitrate sources now open noticeably sooner while the after-rebuffer threshold still protects playback.
- The player logs the codec, decoder and time from load to first frame, so a slow start can be traced to the source or the decoder instead of guessed at.

### Documentation

- README and docs/PLUGINS.md document the built-in SENZO repository, what it contains, and how extra repositories work alongside it.

## 0.2.1 - 2026-12-02

### Updates

- Desktop builds now install updates in the app instead of opening the GitHub release page. A development build was refused the in-app install, so pressing **Install Update** handed the download to the browser and the app stayed on its old version. The button now downloads, verifies and runs the installer from whichever build you are running.
- Automatic update checks stay off for development builds, so a branch build is still never nagged to replace itself; pressing **Check Now** and **Install Update** is treated as an explicit request.

### Release

- The SourceForge mirror no longer fails when its RSS index lags a fresh upload or when a release directory already exists, which is what left 0.2.0 published but invisible to the updater.

## 0.2.0 - 2026-12-02

### Playback

- Torrent streams now join the swarm the way every mainstream client does: DHT, PEX and LSD are on by default, so peers arrive in seconds instead of waiting on a single tracker announce. Turning them off in Settings still sticks; the new defaults are applied once.
- A start with no peers now asks the DHT as well as the trackers for peers, instead of waiting for the next periodic announce.

### Interface

- One **Interface motion** switch now stills every animation in the app, from the shell and cards to the player deck and the boot mark.
- Hover, press, enter, exit and chrome timings are shared tokens measured in milliseconds, and every control answers a press with the same 90 ms squeeze.
- The browse page, the hero and the player deck each have one restrained entrance, and no entrance can leave a control invisible: entrances only move or scale.
- The hero artwork drifts with the scroll and cross-fades on rotation. The console ambience behind it now fades to nothing on every side instead of drawing its own edges.

### Release

- Every release is built by one **SENZO Builds** pipeline: Windows, Linux, macOS, Arch, Fedora and Android, then the tagged release, then the SourceForge mirror.

## 0.1.9 - 2026-12-02

### Updates

- Desktop stable builds now check the SourceForge-hosted update manifest, so routine update checks no longer depend on the GitHub API rate limit. GitHub Releases remains the official release page and keeps the full release notes.
- Every mirrored release asset is uploaded only after its GitHub SHA-256 matches `SHA256SUMS.txt`, then checked against its SourceForge size and MD5 before the public manifest is published. The updater verifies the published SHA-256 again before staging an installer.
- The SourceForge mirror keeps only the newest stable release and removes the previous one only after the replacement has been verified.
- Android stable builds now read the same SourceForge manifest as desktop. The manifest carries the arm64 and armeabi-v7a APKs, and the phone verifies the APK size and SHA-256 before opening the system installer.
- Tagged releases build and publish the Android APKs before the SourceForge manifest is written, so a release cannot advertise a phone update that was not uploaded.

## 0.1.8 - 2026-12-01

### Add-ons

- A fresh install now opens with the official All-in-One Nuvio source enabled and its providers ready, so there is no setup step before the first stream.
- The Add-ons page is now a simple readiness screen: it shows how many providers are active, keeps the technical repository list behind **Manage repositories**, and offers a single **Turn on all** action when every provider is off.
- Adding a repository enables its new providers by default when the manifest allows it, and newly fetched providers keep any previous on/off choice.

### Player

- Desktop: the bottom controls are now the floating **SENZO Command Deck** with a gradient-lit panel, large time pills, a slim timeline, a centre play orb and a dock of compact tools.
- Every existing control is still available in the deck: cast, stats, speed, subtitles, audio, upscaler, scale, episodes, more, fullscreen, seek, volume, mute, play/pause and next episode.
- The deck compacts itself on narrower windows and reflows its menus above the panel.

## 0.1.7 - 2026-11-30

### Local-first

- Removed SENZO sign-in, sign-up, account screens, password reset and cloud sync from desktop and Android. Every install now opens as a local profile with no account prompt.
- First launch goes from the welcome screen straight to **Board** with the official add-ons already installed.
- Removed the account card and website links from Settings. Local profiles, PIN protection, themes, library, watch progress and add-ons stay on the device.
- Android now keeps installed add-ons in one local list, so an add-on you remove is not restored from a cached account set on the next launch.

### Updates

- Desktop: a new update now appears as a Nuvio-style bar at the bottom of the Board, with the version and download size, release-notes button, **Update** pill and a close button. It works in normal and living-room mode and leaves the top SENZO chrome untouched.
- The automatic update check no longer opens the release-notes dialog over the board; **Update** installs immediately or **i** opens the details.

## 0.1.6 - 2026-11-30

### Fixes

- Desktop: the Continue Watching remove button now receives the click instead of the poster, so the title is removed without opening its details. The shared Slint card fixes Windows, macOS and Linux together.
- Desktop: the Discord Rich Presence toggle is no longer squeezed out of its onboarding card. Long descriptions wrap, the toggle keeps its width, and the integration cards have a consistent height.
- Desktop and Android: a new signed-in account now starts with the same official add-ons as Guest mode (Cinemeta, WatchHub and Public Domain Movies) instead of an empty board. Switching accounts and empty cloud snapshots restore that official set too.
- Desktop: fixed the remaining async task compile errors that blocked the Windows, Linux and macOS 0.1.6 builds after the profile-switch fix.

## 0.1.5 - 2026-11-28

### Playback

- Desktop: opening a `.torrent` file now plays its largest video directly, including when SENZO is already running. Windows installs and Linux desktops register the file type.
- Desktop: torrent playback waits for one verified opening piece instead of a partial download, so it starts at the beginning and connects sooner.

### Motion and feedback

- Desktop: hover borders clear as soon as the pointer leaves, the old page fades out before the new route appears, and button surfaces share one eased motion curve.
- Desktop: plugin install, refresh and provider tests show progress immediately; the details loading spinner is centred.

### Appearance

- Desktop: OLED Pitch Black is the default again, with untouched Graphite profiles migrated automatically.
- Android: the launch window and sign-in backdrop match the OLED theme.
- Boot: the startup mark and spinner are centred.

### Reliability

- Desktop: fixed `.torrent` parsing and Slint weak-handle compile errors.

## 0.1.4 - 2026-11-27

### Settings

- Desktop: the living-room console settings page now uses the empty right-hand space for quick living-room, gamepad and fullscreen controls plus app, build and shell versions and the project credit.
- Desktop: the Discord setting explains that page presence is shared as well as playback details.

### Discord Rich Presence

- Desktop: presence now connects when the app is idle, shows the current SENZO page, switches to the playing title with an elapsed/remaining time bar, reports paused playback, and falls back to the current page when playback stops.
- Desktop: playback and page updates have separate priorities so a page refresh can never replace the movie being watched.

### Player

- Android: removed the duplicate buffering spinner from the player controls; the centred loading circle is now the only one shown while a source connects and the video starts.

### Sources

- Desktop: the source page is now a compact, phone-style list: one small header, provider and ranking filters, seeder health, the suspicious-source toggle, manual reload and Play best. Rows are flat, full width and evenly aligned instead of the ragged centred cards.
- Desktop: Play always opens that dedicated page. The old inline source drawer is gone, and for a series Play picks the episode you are looking at before asking for sources.
- Desktop: plugin sources appear as each provider answers instead of waiting for the slowest one. The previous URL probe pass no longer delays the first results, sixteen providers load at once, and each provider plus the shared metadata lookup has a hard timeout so one dead host cannot stall the page.
- Desktop: the source loading state now covers the whole provider round-trip, so a cold title shows Loading sources… instead of 0 FILES while plugins are still working. Reload starts a fresh provider search rather than reusing the previous answer.
- Desktop: the source loading ring is larger, rotates from the renderer clock, and stays smooth because the new rows render far less per item.
- Desktop: every source row has its own Download action, and the header actions and ranking score now sit flush right instead of bunching up after the title.
- Android: torrent playback starts from the opening pieces instead of waiting for a partial download. Piece waits include the file offset for multi-file torrents, and the tail of the file is prioritised so MP4 indexes load immediately.

### Library

- Desktop: the login wall is gone. Guest profiles use the local library with the same filters, sorting, progress and context menus as a signed-in account.

### Addons and plugins

- Desktop: every plugin repository now has Enable all and Disable all, with live enabled counts, so an All-in-One repository can be switched in one click.

### Downloads

- Desktop: Delete on a cancelled, failed or completed download now removes the queue entry, its saved credential and its partial or finished file. It used to call Cancel, which did nothing once the job had stopped.

### Updates

- Desktop: an update release is shown as a non-dismissible strip above the shell with release notes and Install now; the notes dialog reports download and install state.
- Android: Settings has Check for updates. It reads the repository releases, matches the phone ABI, downloads the APK and hands it to the system installer, including the unknown-sources permission flow.
- Android releases: the workflow attaches the arm64 and arm32 APKs to the published GitHub release, which is the feed the in-app check reads.

## 0.1.3 - 2026-11-25

### Fixes and reliability

- Fixed routed pages becoming invisible after switching tabs by removing the fragile timer-driven fade from the page host.
- Resolved the 14 strict Clippy diagnostics without adding lint suppressions.

### App presentation

- Added a second application screenshot to the project preview section.

## 0.1.2 - 2026-11-24

### Sources

- Fixed the plugin loading ring so it rotates continuously from the renderer clock instead of a short UI timer.
- Replaced the cramped provider chip strip with a compact, scrollable source selector when more than five providers are installed.
- Widened the ranking selector so labels such as "Seeders" are no longer truncated.

## 0.1.1 - 2026-11-24

### UI and shortcuts

- Fixed the Skip Recap button so its chevron and label share the same optical centre line.
- Moved the fullscreen shortcut from F to F11, with automatic migration for existing hotkey configurations, so typing "f" in search or other text fields no longer toggles fullscreen.
- Added an animated "Plugins are loading" indicator beside the SENZO Sources heading while provider plugins are still resolving.

## 0.1.0 - 2026-11-24

### First release

- First public SENZO release, based on the Desktop Releases #114 baseline.
- OLED Pitch Black is now the default theme, including the native Windows title bar and window frame.
- Windows installer and portable archive, Linux binary and DEB package, Arch package, and Fedora RPM.
- Stremio-compatible add-ons, Nuvio-compatible provider plugins, local library scanning, and native MPV playback.
- Credit to the Stremio and Nuvio teams for their inspiration.

## 1.0.6 - 2026-08-14

### Browsing, discovery, and metadata

- Added a hover trailer popup to Board, Discover, Library, and Search cards. After a configurable delay (1.2 seconds by default), it shows a muted live trailer, title metadata, genres, rating, poster, mute control, full-play action, and library toggle; a persistent bounded MPV worker stops and generation-cancels stale previews when the pointer leaves.
- Added cached Rotten Tomatoes, Metacritic, Letterboxd, AniList, and Kitsu rating badges to movie, series, and anime details, with stale-result rejection when navigation changes while requests are in flight.
- Added optional MDBList metadata enrichment with vault-backed API-key configuration, provider attribution, and score normalization across MDBList's aggregate and per-source rating formats.
- Improved media branding and playback context by refreshing cached logos on Details, Discover, and Player surfaces, preferring canonical library or metadata titles, and including episode names plus season/episode numbers in series player titles.
- Improved stream ranking and presentation by extracting missing seeder counts and file sizes from addon names and descriptions, using them for Smart, Smallest, and Seeders ordering, and displaying a consistent two-line stream summary.

### Addons and integrations

- Added a separate Stremio Addons directory tab using the public `api/v0` list and rising endpoints, with search, media-type, category, NSFW, and sort filters, deterministic pagination, trusted configuration links, and visible provider attribution.
- Added explicit Webhook endpoint, Telegram chat ID and bot-token fields, reveal/hide controls for secrets, and MDBList to the native integrations manager while keeping credentials in the operating-system vault.
- Added three automatic retries for transient addon catalog failures, covering transport errors and HTTP 408, 429, and 5xx responses with 250 ms, 500 ms, and 1 second backoff; catalog rows remain loading and show the existing error only after all four total attempts fail.

### Playback and audio

- Added Disabled, Omniphony 3D, Binaural HRTF, and 7.1 Virtual Surround audio modes with automatic capability checks, fallback reporting, persistent settings, and audio-track reselection after live mode changes.
- Added the full Omniphony spatial-audio control surface for speaker or headphone output, measured, synthetic, parametric, PRTF, and SOFA HRTFs, listener geometry, air absorption, early reflections, room dimensions, late reverb, OSC head tracking, live parameter updates, and recentering.
- Added runtime-selectable libmpv loading through `STREMIO_MPV_RUNTIME` or an adjacent Omniphony bundle, with API/symbol validation, liborender ABI probing, build identification, and safe fallback to the pinned linked runtime.
- Routed YouTube streams back through their watch URLs and configured MPV's `ytdl_hook` with the bundled `yt-dlp`, allowing adaptive video and audio renditions instead of the streaming server's low-resolution progressive redirect.
- Fixed passive seekbar hover so timeline previews load while moving the pointer without clicking or dragging.
- Improved timeline previews during heavy playback with hardware copy-back decoding when enabled, automatic software fallback, and one revision-cancellable retry for transient source, seek, or screenshot failures.
- Improved remappable player shortcuts with physical-key release tracking, repeat-while-held behavior for seeking, volume, subtitle, and speed adjustments, Space-key normalization, and tap-versus-hold temporary double-speed playback.

### Customization and desktop interface

- Added a live Theme Studio with searchable semantic color tokens, 14 presets, typography and layout controls, and previews for featured media, streams, player controls, library cards, form controls, and addons; color and preset changes are persisted and can be reset safely.
- Rebuilt the color editor with solid, linear-gradient, and radial-gradient modes, up to five editable stops, angle and reversal controls, alpha plus Hex/RGB/HSL entry, a Windows screen eyedropper, and persistent saved colors and gradients.
- Replaced the stock Windows tray menu with a themed, DPI-aware Slint popup that exposes window, Settings, logs, update, install, and quit actions, dismisses like a native menu, survives Explorer restarts, and remains backed by the standard native tray on other platforms.
- Refined onboarding, authentication, settings, profiles, integrations, and Downloads to use the expanded semantic theme and native form controls; profile creation now presents name, role, and optional PIN fields explicitly, while download actions reflect cancellable, resumable, and terminal states.

### Performance, reliability, and diagnostics

- Serialized application access to the shared Turso connection across complete queries, cursors, and transactions, eliminating `concurrent use forbidden` races across downloads, profiles, integrations, local-library, configuration, secure-settings, backup, and logging work.
- Added bounded database-lock recovery: Stremio identifies confirmed lock owners with Windows Restart Manager or `lsof`, prompts before terminating them, rechecks ownership before acting, and retries initialization without blocking async worker threads.
- Corrected shutdown WAL checkpoint handling by consuming the status row returned by `PRAGMA wal_checkpoint(TRUNCATE)` and reporting completed, busy, failed, or timed-out outcomes without racing active database work.
- Changed bundled stream-server playback to return `200 OK` or `206 Partial Content` without startup byte pre-reads or piece-readiness `503 Service Unavailable` responses; the response body now waits asynchronously for torrent pieces, while genuine reader-open failures return `500 Internal Server Error`.
- Optimized libtorrent 2.1.1 playback with one-shot sparse piece-priority updates, batched piece-presence snapshots, cached disk-read verification, cheaper status polling, deeper high-bandwidth request queues, an immediate peer-connection boost, and a larger disk write pipeline.
- Replaced unbounded debrid and metadata response maps with process-wide bounded Moka caches, shared provider HTTP clients, single-flight fetching, global request limits, response-size caps, credential-aware keys, and explicit invalidation after credential changes.
- Bounded the community-addon response to 4 MiB, its decoded page cache to 8 MiB, and the visible decoded-image working set to 64 MiB while preserving shared image buffers.
- Moved backup archive parsing, decompression, integrity hashing, and secret cryptography off async workers; reduced restore peak allocations with streaming verification and row ownership transfer, and required restore confirmation to match the previewed archive checksum.
- Replaced the unbounded sequential Core channel with a lossless 64-item FIFO on a dedicated small-stack worker, explicit producer backpressure, and direct-runtime fallback if the worker is unavailable.
- Recovered poisoned production details-view mutexes while retaining documented test and Core-runtime invariants.
- Corrected self-update repository and release-tag resolution, selected the newest stable release independently of API ordering, and removed stale staged installers before retrying a download.
- Added a Windows native exception handler that records the exception code, fault address, module, module offset, thread, and timestamp in `crash.log`, and retained Info-level release diagnostics for post-crash investigation.
- Enabled the in-process stream server and connector in the default application feature set, removing the separate server-process hop from standard builds while retaining the explicit feature boundary.

### Build and developer tooling

- Pinned the embedded stream-server dependency to the tested and pushed `f585ab6` revision in the canonical organization repository, replacing the temporary sibling checkout used for Windows integration testing.
- Upgraded the embedded server to libtorrent 2.1.1 and its ABI 100 APIs, including current torrent loading, file layout, peer endpoint, resume-data, magnet, disk-status, and disk-buffer ownership interfaces; Linux CI now builds the checksum-verified static release with matching header-only Boost.Asio configuration, and Windows uses the matching vcpkg overlay.
- Corrected Arch and Fedora runtime dependency names and made both package jobs install and validate their generated runtime dependency lists before producing artifacts.
- Added manual Windows and Linux libmpv runtime workflows that apply the Omniphony decoder/overlay patch and the AVX stack-alignment workaround, audit generated binaries for unsafe aligned vector spills, publish checksums, and upload runtime artifacts plus build logs.
- Switched Windows linking to `rust-lld` with the required static-ICU duplicate-symbol compatibility flags, and moved release builds from serial fat LTO to parallel ThinLTO with optimized build scripts for substantially shorter link and code-generation times.
- Added opt-in Hotpath profiling for application entry points, database and navigation operations, image/thumbnail work, channels, allocations, Tokio, and Reqwest while retaining Chrome traces in profiling builds.
- Updated the workspace dependency set, including Turso 0.7.2, Moka 0.12.16, async-trait 0.1.92, base64 0.23.1, Blake3 1.8.6, futures 0.3.34, HTTP 1.5.0, thiserror 2.0.20, `open` 5.4.1, and pkg-config 0.3.34.
- Integrated the pending dependency updates for rand 0.10.2, ChaCha20Poly1305 0.11.0, and windows-rs 0.62.2, including the rand 0.10 RNG-trait migration, and pinned the cargo-deb installer action to 2.85.4.
- Added the top-level GPL-3.0-only license and standardized author, maintainer, diagnostics, release-package, and Flatpak metadata on the current project identity and contact address.
- Refreshed the README with CI and release badges, v1.0.5 downloads, modern CPU/GPU requirements, the rewrite feedback notice, and an expanded current-feature overview; repository, issue, workflow, and package links now target the `stremio-native/stremio-native` organization repository.

## 1.0.5 - 2026-07-31

### Native player tools and recovery

- Added picture-in-picture using the existing Slint/Winit window, including compact always-on-top presentation, player controls, close interception, and restoration of the previous window state.
- Added A/B repeat markers and validation, episode-aware sleep timers, subtitle-inclusive PNG frame capture with reveal-in-folder support, and Auto, Passthrough, Tone Map, and Disabled HDR modes.
- Added independent primary and secondary subtitle selection with conflict prevention and secondary position/scale controls.
- Added embedded chapter projection and deterministic merging with TheIntroDB intro, recap, credits, and outro segments.
- Added generation-guarded playback recovery that retries the same failed source once, resumes VOD near the last stable position, returns live streams to the live edge, and never selects another stream automatically.
- Added an in-player stream picker that preserves the current media context, playback position, pause state, and subtitle preferences when changing source.
- Replaced fixed player-key dispatch with typed, remappable Winit hotkeys supporting modifiers, hold/release actions, reserved-combination checks, conflict feedback, and input-focus suppression.

### Profiles, credentials, and localization

- Added transactional schema migrations for local profiles, profile-scoped settings and Core storage, integrations, downloads, and local-media indexes, with a timestamped database backup before the first migration and legacy tables retained for rollback.
- Added Owner, Standard, and Kids profiles, Argon2id PIN hashing, failed-attempt throttling, parental decisions, startup profile selection, profile management, and live profile switching without restarting the process.
- Added a platform credential-store abstraction backed by Windows Credential Manager and Linux Secret Service, with no plaintext SQLite fallback.
- Moved Stremio authentication keys behind a vault sentinel during Core storage reads and writes, and added vault-backed storage for integration secrets and signed download sources.
- Added Fluent-based native localization resources for English, Portuguese, and Arabic, including English fallback, locale-aware formatting helpers, pluralization, and RTL layout signaling.

### Streams, debrid, and metadata

- Added deterministic offline stream parsing and Smart, Quality, Smallest, Seeders, and Original ranking modes with positive/negative score explanations and recoverable filtering for suspicious or fake results.
- Added typed Real-Debrid, AllDebrid, Premiumize, Debrid-Link, and TorBox integrations with vault-only credentials, connection/account checks, bounded availability requests, timeouts, and short-lived caching.
- Added incremental metadata-provider interfaces for TMDB, OMDb, Fanart.tv, RPDB, Kitsu, AniZip, and Trakt, with provider attribution and region-aware watch-provider enrichment that cannot block canonical Stremio metadata.
- Added a compatible community-addon adapter with trending/rating ordering, language and type filters, pagination, manifest URL validation, caching, and Owner-PIN gating for adult addons.
- Added Movies, Shows, Anime, and Kids navigation entries as native discovery views while retaining Stremio metadata as the canonical source.

### Downloads and local media

- Replaced browser-only download actions with a native, profile-scoped manager supporting queued, resolving, downloading, paused, completed, failed, and cancelled jobs.
- Added HTTP Range resume, `.part` recovery, atomic completion, two-job concurrency, bandwidth limits, vault-backed source data, restart recovery, collision-safe filenames, and subtitle sidecars.
- Added a Downloads room with pause, resume, retry, cancel, play, refresh, and reveal actions; completed media is never deleted implicitly.
- Added device-global local-library roots with recursive scanning and filesystem watching, filename/NFO movie and episode parsing, lightweight fingerprints, move/duplicate detection, external subtitle discovery, repair tools, and direct libmpv playback.

### Customization, backup, and operations

- Added versioned native theme and player-layout manifests with Side Rail, Top Bar, Minimal, and Classic presets, validated fonts/images, managed profile assets, mandatory player controls, safe import/export, and reset paths.
- Added logical backup and restore with manifest validation, restore preview, a safety backup before apply, default secret exclusion, and optional Argon2id/XChaCha20-Poly1305 encrypted secret export.
- Added vault-backed webhook and Telegram notification settings, regional and bandwidth controls, an opt-in connection speed test, and a redacted local diagnostic ZIP with a prefilled issue link.
- Added native profile, integrations, operations, hotkey-editor, Downloads, and local-library Slint surfaces while preserving the existing Stremio visual system.



## 1.0.4 - 2026-07-25

### Downloads
- **Windows**: [Installer](https://github.com/perpetus/stremio-native/releases/download/v1.0.4/StremioSetup-v1.0.4-x64.exe) | [Updater package](https://github.com/perpetus/stremio-native/releases/download/v1.0.4/stremio-native-v1.0.4-x86_64-pc-windows-msvc.zip)
- **Linux**: [Binary](https://github.com/perpetus/stremio-native/releases/download/v1.0.4/stremio-native-v1.0.4-x86_64-unknown-linux-gnu)
- **Debian / Ubuntu**: [DEB Package](https://github.com/perpetus/stremio-native/releases/download/v1.0.4/stremio-native_1.0.4-1_amd64.deb)
- **Arch Linux**: [Package](https://github.com/perpetus/stremio-native/releases/download/v1.0.4/stremio-native-1.0.4-1-x86_64.pkg.tar.zst)
- **Fedora**: [RPM Package](https://github.com/perpetus/stremio-native/releases/download/v1.0.4/stremio-native-1.0.4-1.fc44.x86_64.rpm)

### Reliable Windows self-updates
- Stages the downloaded installer first, hands it to the outer application lifecycle, and launches it only after the UI, playback engine, tray, and stream server have shut down.
- Enables Inno Setup logging and a force-close fallback for older clients that launch Setup before their shutdown completes.
- Moves fresh native installations to `%LOCALAPPDATA%\Programs\stremio-native`, avoiding collisions with the official Stremio installation while preserving the registered directory for upgrades.

### Native operating-system media controls
- Adds SMTC on Windows, MPRIS on Linux, and MediaRemote integration on macOS for metadata, playback status, play/pause, seeking, stop, and next-episode commands.
- Adds a Windows taskbar thumbnail play/pause control and taskbar playback progress, with a stable AppUserModelID for correct application naming and icon resolution.
- Holds an operating-system sleep inhibitor only while video is playing and releases it on pause, stop, player close, or process shutdown.

## 1.0.3 - 2026-07-24

### Browser-style smooth scrolling
- Retuned Slint's scroll physics to browser values across every scroll surface: a 100px wheel notch (was 60px), a 250ms cubic ease-out per notch (was a 180ms quadratic step), and a 1200px/s² fling deceleration (was 2000px/s²).
- Added a cubic ease-out simulation matching the Chromium impulse response, integrated incrementally so it composes with `ListView`'s mid-animation viewport corrections instead of fighting them.
- Kept touchpad gestures tracking the fingers 1:1 by applying the notch scale only to phaseless wheel steps.
- These live in `vendor/i-slint-core`; see `vendor/i-slint-core/PATCHES.md`.

### Runtime performance and responsiveness
- Reused Turso connections and in-process Axum routers, applied connection PRAGMAs once, and moved log retention work off the write path.
- Removed the fixed 4ms state-projection delay, reused Slint stream models, and reduced image decode allocations and disk-cache syscalls.
- Shared MPV track state across high-frequency updates, parsed track metadata in one pass, rendered video before Slint composition, and moved shader filesystem preparation off the UI thread.
- Shortened the stream-row highlight transition and stopped the player buffering timer when playback is idle.

### Maintenance and playback polish
- Updated the Rust dependency set, including Turso, Tokio, mlua, zip, and arboard.
- Restored player shortcut focus after automatic file transitions and improved native pointer visibility recovery.

## 1.0.2 - 2026-07-22

### Downloads
- **Windows**: [Installer](https://github.com/perpetus/stremio-native/releases/download/v1.0.2/StremioSetup-v1.0.2-x64.exe) | [Portable](https://github.com/perpetus/stremio-native/releases/download/v1.0.2/stremio-native-v1.0.2-x86_64-pc-windows-msvc.zip)
- **Linux**: [Binary](https://github.com/perpetus/stremio-native/releases/download/v1.0.2/stremio-native-v1.0.2-x86_64-unknown-linux-gnu)
- **Debian / Ubuntu**: [DEB Package](https://github.com/perpetus/stremio-native/releases/download/v1.0.2/stremio-native_1.0.2_amd64.deb)
- **Arch Linux**: [Package](https://github.com/perpetus/stremio-native/releases/download/v1.0.2/stremio-native-1.0.2-1-x86_64.pkg.tar.zst)
- **Fedora**: [RPM Package](https://github.com/perpetus/stremio-native/releases/download/v1.0.2/stremio-native-1.0.2-1.x86_64.rpm)

### Skia rendering and video upscalers
- Replaced the forced FemtoVG/GLES path with Slint's Skia OpenGL renderer and explicit native OpenGL context selection.
- Added typed OpenGL diagnostics and capability gating so Anime4K and FSR are enabled only on desktop OpenGL 3.3 or newer while ordinary playback remains available on older or embedded contexts.
- Made MPV shader configuration atomic, preserved Skia's OpenGL state across MPV callbacks, and exposed acknowledged shader availability and status throughout the player and onboarding UI.
- Added all six Anime4K modes plus AMD FSR with persistent preferences, download/readiness coordination, rejection handling, and safe context recreation.

### Native timeline thumbnail previews
- Replaced the process-per-hover thumbnail draft with a persistent secondary libmpv worker that requires no standalone `mpv.exe`, IPC socket, temporary image, or PNG decoder.
- Added prewarming, coalesced keyframe seeks, delayed exact refinement, stale-request protection, rotation handling, tightly packed RGBA readback, and a bounded 16 MiB exact-frame cache.
- Added aspect-preserving seekbar presentation, loading and timestamp states, immediate settings control, legacy preference migration, and graceful fallback for live, non-seekable, and audio-only sources.
- Added ThumbFast attribution and the referenced MPL 2.0 source notice.

### Onboarding and interface fixes
- Added the native onboarding flow and playback setup page, including upscaler capability status, hardware acceleration, seek duration, subtitle preferences, release highlights, and onboarding audio.
- Corrected renderer-dependent layout and hit testing across onboarding, media carousels, overlays, sliders, board cards, player controls, and settings.
- Reduced redundant image projections and strengthened stale UI update rejection during asynchronous navigation and playback changes.

### Windows build and packaging
- Kept release binaries at the x86-64-v3 baseline while linking native vcpkg libraries statically against the dynamic MSVC CRT expected by rust-skia.
- Added app-local VC143 runtime staging, dependency verification with `dumpbin`, and a SHA-256 runtime manifest so installer users do not need a separate redistributable installation.
- Increased MSVC PDB page size for the large stream-server debug DLL, preventing nondeterministic `LNK1318: LIMIT (12)` failures without discarding debug symbols.
- Updated GitHub Actions triplets, caches, artifact staging, and installer inputs for the static-library/dynamic-CRT configuration.

## 1.0.1 - 2026-07-19

### Downloads
- **Windows**: [Installer](https://github.com/perpetus/stremio-native/releases/download/v1.0.1/StremioSetup-v1.0.1-x64.exe) | [Portable](https://github.com/perpetus/stremio-native/releases/download/v1.0.1/stremio-native-v1.0.1-x86_64-pc-windows-msvc.zip)
- **Linux**: [Binary](https://github.com/perpetus/stremio-native/releases/download/v1.0.1/stremio-native-v1.0.1-x86_64-unknown-linux-gnu)
- **Debian / Ubuntu**: [DEB Package](https://github.com/perpetus/stremio-native/releases/download/v1.0.1/stremio-native_1.0.1_amd64.deb)
- **Arch Linux**: [Package](https://github.com/perpetus/stremio-native/releases/download/v1.0.1/stremio-native-1.0.1-1-x86_64.pkg.tar.zst)
- **Fedora**: [RPM Package](https://github.com/perpetus/stremio-native/releases/download/v1.0.1/stremio-native-1.0.1-1.x86_64.rpm)

### Packaging and Distribution
- Added **Flatpak** infrastructure including desktop entry, appstream metainfo, and a sandboxed Boost compilation module.
- Added **Debian (`.deb`)** package generation.
- Added **Arch Linux (`.pkg.tar.zst`)** package generation using `makepkg` (optimized to reuse the precompiled Linux binary).
- Added **Fedora (`.rpm`)** package generation using `rpmbuild`.

### Lazy Loading and UI Polish
- Integrated a lazy-loaded plugin system.
- Optimized catalog updates in `board.rs` and `search.rs` to use in-place updates, preventing scroll-snapping in ListView during lazy loading.
- Bumped application version to `1.0.1`.

## 1.0.0 - 2026-07-18

### Desktop lifecycle and startup

- Projects the persisted model for the active tab synchronously before starting network loads and performs tab-entry projection on Slint's UI thread, preventing an older queued snapshot from replacing newer Continue Watching, Calendar, Library, Discover, Addons, or Settings state.
- Runs Core sequential effects through a single FIFO executor instead of spawning them concurrently, so an older library/profile storage snapshot cannot commit after a newer snapshot and reappear after restart.
- Reloads only the bounded initial Board/Search catalog range when first-login profile hydration introduces addon catalogs that Core intentionally leaves unloaded, removing the former full-restart requirement.
- Invalidates Calendar's cached metadata requests only when its relevant library items or addon catalogs change; unchanged revisits reuse the ready schedule without a network reload.
- Uses Core's canonical storage-key constants at startup, retains a legacy `server_urls` read fallback, and maps the legacy JSON filename to the canonical `streaming_server_urls` database key.
- Shows the Slint client and starts its event loop before icon lookup, tray/update setup, database initialization, stream-server startup, storage hydration, Core construction, or MPV initialization; the responsive loading UI is now the first startup milestone and reports `shell_ready_ms` for cold-start profiling.
- Runs stream-server startup and all independent Core storage reads concurrently after configuration is available.
- Configures Turso WAL through its row-returning query path, batches the remaining pragmas and schema work, migrates legacy storage in one transaction, and defers log/image-table maintenance beyond the first-frame window.
- Initializes libmpv's shared OpenGL context from the first available render callback after deferred engine startup and requests that callback explicitly, fixing audio-only playback when Slint's one-time graphics-setup event occurred before MPV was ready.
- Queues network-backed external subtitles through libmpv's asynchronous command API and cancels outstanding subtitle requests before Stop, keeping the MPV actor free to process Player Back immediately while preserving ordered `loadfile`/`stop` semantics.
- Reprojects a matching ready Core details model immediately on every details entry path, preventing repeat visits to cached titles from waiting forever for a state event Core correctly omits.
- Keeps details-page Back navigation available during genuine metadata loading so a failed or slow request cannot trap the client on its skeleton state.
- Removes the tray component by ownership during post-event-loop shutdown instead of changing its finalized visibility property, preventing Slint's `Constant property being changed` panic on quit.
- Adds a native system tray with GUI-relevant actions for opening Stremio, Settings, logs, update checks, installation, and quit; closing the window now respects the quit-on-close setting and otherwise hides to the tray.
- Queues tray-driven show/navigation operations onto Slint's event loop to avoid re-entrant Winit window borrows.
- Adds single-instance activation plus official `stremio:` and `magnet:` deep-link forwarding, with commands queued until Core and playback are ready.
- Keeps the latest Discord activity pending while IPC is unavailable, retries connection with a bounded 2-to-30-second backoff, and treats media/pause/resume activity changes as reconnect opportunities without blocking the UI.

### Native shell and UI polish

- Uses the official desktop card interaction split: one Discover click selects and loads the metadata preview, a double-click opens full details, and Library retains its one-click details route through the same shared card primitive.
- Uses the stream-server's exact `icon_48.png` and `app.ico` assets for the tray, Slint window, taskbar, executable resources, and Windows installer.
- Applies the official shell's `#15122b` Windows caption color with white caption text while keeping the operating system's native title-bar controls.
- Centers the Stremio navigation mark against the same fixed rail and header tokens used by the sidebar icons at every responsive UI scale.
- Vertically centers the details stream-row play button in a full-height action slot, including rows whose descriptions wrap.
- Adds localized tray/update strings, a web-style language selector, application/build/shell versions in their official Settings positions, and shell version `1.0.0`.
- Adds an official-style update notification and installer flow backed by GitHub releases through `self_update`.

### Playback dependency and release system

- Replaces the tracked static MPV SDK with the pinned optimized x86-64-v3 `libmpv-2.dll` and COFF import library from the trusted shinchiro GitHub release.
- Compiles Windows and Linux x64 Rust release code for the reproducible `x86-64-v3` CPU baseline, while the local Windows vcpkg graph uses a distinct `x64-windows-v4-static-release` triplet with `/arch:AVX512`. The separation prevents v3/v4 cache reuse and avoids runner-specific `target-cpu=native` output.
- Downloads, extracts, SHA-256 verifies, caches, links, and deploys the DLL and pinned licenses directly from the Rust build script; Cargo builds no longer require PowerShell, 7-Zip, or repository-stored media binaries.
- Resolves dynamic libmpv through `pkg-config` on Linux, with `STREMIO_MPV_DIR` retained as an explicit local SDK override.
- Pins the current Core head plus its `flate2` compatibility correction from `perpetus/stremio-core`, and pins the lifecycle-fixed stream-server revision through remote Git dependencies, so clean CI checkouts do not rely on sibling repositories.
- Disables stream-server's standalone Windows EXE resource table only when it is embedded, preventing duplicate `VERSIONINFO`/icon resources while preserving the GUI executable's own `1.0.0` metadata.
- Preserves only OpenGL state supported by the active context and uses an ES2-compatible RGBA render target, preventing ES3-only libmpv sharing operations from leaking `GL_INVALID_ENUM` into Slint/FemtoVG on Windows.
- Adds clean Windows and Linux release jobs. The Windows job also produces the Inno Setup installer and GitHub updater archive.
- Provisions the optimized static libtorrent 2.0.13 dependency on clean Windows runners through stream-server's pinned vcpkg baseline, overlay, triplet, and GitHub Actions cache.
- Publishes tagged `v*` builds automatically after both platforms pass, with updater-compatible assets, the Linux binary, SHA-256 checksums, direct download links, the matching detailed changelog section, categorized commit links, and a full comparison link.

### Resource baseline

- The settled `1.0.0` process measured 358.6 MB private working set and 0.19% five-second CPU, 455.8 MB (56.0%) below the retained 814.4 MB official Stremio WebView2 baseline.

## Earlier implementation baseline - 2026-07-16

### Highlights

- Reworked the desktop shell and all primary pages around a reusable Slint component system aligned with the official Stremio interaction model.
- Restored end-to-end libmpv playback with direct OpenGL texture composition, full player controls, deterministic first-frame handling, and event coalescing.
- Added typed navigation, global search, Discord Rich Presence, TheIntroDB skip segments, centralized Turso storage, and Windows media-key handling.
- Reduced retained image memory and redundant model/UI work; the latest settled native build measured 406.7 MB in Task Manager versus the retained 814.4 MB official Stremio baseline.

### Application shell and navigation

- Added a typed `NavigationController` with explicit routes for tabs, search, metadata details, addon details, and the player.
- Added back and forward history, route revisions, discover-preview selection, and stale-request rejection so late asynchronous responses cannot overwrite newer navigation.
- Centralized projection of active tab, details, addon dialog, and player visibility into `MainWindow`.
- Reworked the sidebar and top navigation with official Stremio assets, expandable labels, search, profile controls, and window actions.
- Added global keyboard shortcuts plus Windows media-key handling for play, pause, and next episode.
- Added pause-on-occlusion behavior when the corresponding player preference is enabled.

### Slint UI and design system

- Expanded the theme from a small palette into semantic tokens for backgrounds, modal and drawer surfaces, controls, overlays, dividers, scrims, status colors, focus, title bar, muted text, and skeleton states.
- Added reusable action groups, buttons, checkboxes, radio buttons, number and color inputs, text/search inputs, selects, sliders, overlays, horizontal navigation and scrolling, shortcuts, transitions, fallbacks, feedback states, loading placeholders, media carousels, metadata rows, metadata previews, and share prompts.
- Rebuilt Board, Discover, Library, Calendar, Addons, Details, Search, Auth, Settings, and Player pages to use the shared component system.
- Added loading, empty, error, placeholder, context-menu, modal, bottom-sheet, and drawer states across the main routes.
- Added Continue Watching projection alongside board catalogs without hiding it during catalog refreshes.
- Added Discover split-preview navigation, metadata actions, genre/catalog filters, and grid presentation.
- Added global search suggestions and a dedicated results route.
- Added addon source/type filters, installed/community grouping, add-addon flow, details, configuration state, and install/uninstall actions.
- Added calendar item projection and isolated calendar navigation into metadata details.

### Playback and libmpv

- Reconnected Stremio Core stream selection to the statically linked libmpv runtime and Slint's shared OpenGL render path.
- Passes resume position directly through MPV's per-file `start=` option, removing the delayed second exact seek after `file-loaded`.
- Distinguishes render-context initialization from a real decoded frame and reveals video only after the first actual MPV render update.
- Keeps cache buffering separate from initial loading so decoded video is not covered by artwork during later buffering.
- Corrected Windows borrowed-texture orientation with `MPV_RENDER_PARAM_FLIP_Y = 0` and retained aspect-preserving presentation.
- Added a coalescing playback-event inbox that replaces adjacent high-frequency state snapshots without reordering control events.
- Added a UI projection cache and scheduler so only changed playback properties are sent to Slint and at most one state update is queued at a time.
- Added playback, pause, seek, short-seek, volume, mute, fullscreen, speed, audio-track, subtitle-track, subtitle-language, episode, scale, and stream callbacks.
- Added buffered progress, playback statistics, track metadata, stream metadata, player error state, episode drawer, and auto-hiding controls.
- Added first-frame and load timing diagnostics for future playback profiling.
- Added tests for playback event coalescing and orderly inbox shutdown.

### Discord and skip segments

- Added an isolated Discord Rich Presence worker with connect, disconnect, set activity, clear activity, artwork, and playback timestamp support.
- Added configurable Discord activity projection from the current media and playback state.
- Added TheIntroDB v3 segment retrieval for intros, recaps, credits, and previews, with request timeouts and optional bearer authentication.
- Added configurable segment types and context-sensitive skip buttons in the player.
- Added boundary tests for active skip-segment selection.

### Storage and configuration

- Centralized application and Stremio Core storage on a shared Turso database installed through `core-env`.
- Added WAL, normal synchronous mode, memory temp storage, and a bounded SQLite page cache for the local database.
- Added `core_storage`, settings, and logs schemas plus batch setting reads/writes and log pruning.
- Added migration of legacy JSON storage buckets into Turso and migration of `config.json` into the database with a `.bak` handoff.
- Removed the obsolete database-backed image BLOB cache in favor of the bounded memory/filesystem image pipeline.
- Added versioned application configuration and migration of the generated legacy palette while preserving user-customized themes.
- Added configuration for TheIntroDB credentials and per-segment visibility.
- Merges both `library_recent` and `library` storage buckets during startup to preserve recent and long-term library state.

### Performance and resource use

- Registered MiMalloc as the global allocator.
- Reduced the base decoded-image cache from 256 MiB to 32 MiB and added a separate required-image working set with a 60-second idle expiry.
- Added bounded image-fetch workers with independent network, disk-read, and decode concurrency limits.
- Batches image refreshes onto the Slint event loop and safely rearms refresh delivery when new URLs arrive during a pending update.
- Added stable fingerprints for catalogs, profiles, details, calendar, search, addons, and stream lists to skip unchanged model projections.
- Patches cached images into existing Slint models rather than rebuilding entire page models for every image completion.
- Coalesces high-frequency MPV state and redraw work before it reaches the UI thread.
- Avoids rewriting generated icon fonts and Slint font imports when their contents have not changed.
- Loads independent storage buckets concurrently and keeps blocking stream-server startup off the asynchronous executor.
- Added scoped profiling modes for UI, I/O, playback, and full traces in debug builds.
- Compiles tracing out of release builds to minimize production profiling overhead.

### Reliability and diagnostics

- Added a synchronous panic-log fallback with captured backtraces for failures that occur before the non-blocking logger drains.
- Handles poisoned synchronization primitives through explicit recovery instead of panicking in the UI and playback bridges.
- Added navigation tests for invalid tabs, player/details back behavior, rapid metadata navigation, search history, forward history, and addon-route scoping.
- Added configuration migration tests and image-cache budget tests.
- Preserves the Windows GUI subsystem in release builds so launching the application does not open a console window.

### Dependencies and build

- Added `discord-rich-presence`, MiMalloc, and the Slint Winit 0.30 integration required for native media-key events.
- Uses the workspace Turso dependency with default features disabled, reducing the dependency graph and avoiding unwanted default integrations.
- Updated `Cargo.lock` to the dependency closure used by the current successful release build.
- Release build command: `cargo build --release --package stremio-native`.

### Known limitations

- The bundled static libmpv SDK and `playback-mpv/build.rs` currently support only `x86_64-pc-windows-msvc`.
- UI parity work still benefits from manual visual validation at multiple window sizes and DPI scales.
- Playback, subtitle/audio menu behavior, and real streaming should be smoke-tested with live media after each renderer or player change.
- The player buffering pulse timer is not yet gated by player-page visibility; the measured minimized CPU use is low, but a dedicated redraw trace is still recommended.
- Standalone Slint preview files, runtime preview JSON, and captured QA screenshots are development artifacts and are intentionally not part of the release-build commit.
