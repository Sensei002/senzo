use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use slint::{ComponentHandle, Weak};
use tokio::task::JoinHandle;
use url::Url;

use crate::{MainWindow, tray};

const REPOSITORY_OWNER: &str = "Sensei002";
const REPOSITORY_NAME: &str = "senzo";
// The public SourceForge Project Web manifest. GitHub Releases remains the
// official release platform, but routine desktop update checks use this mirror
// so they do not consume GitHub API rate limits.
const UPDATE_MANIFEST_URL: &str = "https://senzo.sourceforge.io/updates/latest.json";
const SOURCEFORGE_RELEASES_URL: &str = "https://sourceforge.net/projects/senzo/files/releases";
const UPDATE_MANIFEST_SCHEMA: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 2 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;
// Injected by build.rs from CI. A `development` build never checks the stable
// feed on its own, so a branch build is not nagged to replace itself; a person
// who presses Check Now and Install Update is asking for exactly that, and the
// install is allowed from either channel.
const UPDATE_CHANNEL: &str = env!("SENZO_UPDATE_CHANNEL");

fn is_stable_channel() -> bool {
    UPDATE_CHANNEL == "stable"
}

fn channel_version() -> String {
    if is_stable_channel() {
        env!("CARGO_PKG_VERSION").to_owned()
    } else {
        format!("{}-dev", env!("CARGO_PKG_VERSION"))
    }
}

#[derive(Debug, Clone, Deserialize)]
struct ManifestAsset {
    kind: String,
    filename: String,
    url: String,
    sha256: String,
    size: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct UpdateManifest {
    schema: u32,
    version: String,
    channel: String,
    tag: String,
    release_url: String,
    #[serde(default)]
    release_notes: String,
    assets: BTreeMap<String, ManifestAsset>,
}

#[derive(Clone)]
struct AvailableUpdate {
    version: String,
    release_url: String,
    release_notes: String,
    can_install: bool,
    download_size: Option<u64>,
    asset: Option<ManifestAsset>,
}

#[derive(Clone, Copy)]
enum CheckKind {
    Automatic,
    Manual,
}

#[derive(Clone, Copy)]
#[repr(i32)]
enum SettingsUpdateState {
    Current,
    Checking,
    Available,
    UpToDate,
    Failed,
}

#[derive(Clone, Copy)]
#[repr(i32)]
enum SettingsUpdateAction {
    CheckNow,
    Checking,
    ViewUpdate,
    CheckAgain,
}

#[derive(Clone, Copy)]
#[repr(i32)]
enum DialogStatus {
    None,
    Downloading,
    OpenReleaseFailed,
    InstallFailed,
}

struct Updater {
    available: RwLock<Option<AvailableUpdate>>,
    busy: Arc<AtomicBool>,
    installer_request: InstallerRequest,
}

struct BusyGuard(Arc<AtomicBool>);

pub(crate) struct InstallerRequest(mpsc::SyncSender<PathBuf>);

pub(crate) struct InstallerLauncher(mpsc::Receiver<PathBuf>);

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub struct UpdaterHandle {
    scheduled_check: JoinHandle<()>,
}

#[derive(Clone)]
struct UpdateViews {
    ui: Weak<MainWindow>,
    tray: Option<tray::TrayView>,
}

impl InstallerRequest {
    fn queue(&self, installer: PathBuf) -> Result<()> {
        self.0
            .try_send(installer)
            .context("failed to queue the staged installer for shutdown")
    }
}

impl InstallerLauncher {
    fn take_pending(self) -> Option<PathBuf> {
        self.0.try_recv().ok()
    }

    pub(crate) fn launch_pending(self) -> Result<()> {
        let Some(installer) = self.take_pending() else {
            return Ok(());
        };

        tracing::info!(
            path = %installer.display(),
            "launching staged application installer after shutdown"
        );
        launch_installer(&installer)
    }
}

impl UpdaterHandle {
    pub fn shutdown(&self) {
        self.scheduled_check.abort();
    }
}

impl Drop for UpdaterHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(crate) fn installer_handoff() -> (InstallerRequest, InstallerLauncher) {
    let (sender, receiver) = mpsc::sync_channel(1);
    (InstallerRequest(sender), InstallerLauncher(receiver))
}

pub(crate) fn setup(
    ui: &MainWindow,
    tray: Option<&tray::Tray>,
    installer_request: InstallerRequest,
) -> UpdaterHandle {
    let version = channel_version();
    ui.set_settings_update_state(SettingsUpdateState::Current as i32);
    ui.set_settings_update_version(version.as_str().into());
    ui.set_settings_update_action_kind(SettingsUpdateAction::CheckNow as i32);
    ui.set_settings_update_action_enabled(true);
    let tray_view = tray.map(tray::Tray::view);
    if let Some(tray) = tray_view.as_ref() {
        tray.set_update_state(SettingsUpdateState::Current as i32);
        tray.set_update_version(version.as_str().into());
        tray.set_update_can_install(false);
        tray.set_update_installing(false);
    }

    let updater = Arc::new(Updater {
        available: RwLock::new(None),
        busy: Arc::new(AtomicBool::new(false)),
        installer_request,
    });
    let views = UpdateViews {
        ui: ui.as_weak(),
        tray: tray_view,
    };

    let action_updater = updater.clone();
    let action_views = views.clone();
    ui.on_settings_update_action(move || {
        let updater = action_updater.clone();
        let views = action_views.clone();
        tokio::spawn(async move {
            if let Some(update) = updater.available_update() {
                project_available_update(views, update, true);
            } else {
                updater.check(views, CheckKind::Manual).await;
            }
        });
    });

    let install_updater = updater.clone();
    let install_views = views.clone();
    ui.on_update_install(move || {
        let updater = install_updater.clone();
        let views = install_views.clone();
        tokio::spawn(async move {
            updater.install(views).await;
        });
    });

    let details_ui = ui.as_weak();
    ui.on_update_show_details(move || {
        if let Some(ui) = details_ui.upgrade() {
            ui.set_update_dialog_open(true);
        }
    });

    let dismiss_ui = ui.as_weak();
    ui.on_update_dismiss(move || {
        if let Some(ui) = dismiss_ui.upgrade() {
            ui.set_update_dialog_open(false);
        }
    });

    let scheduled_updater = updater;
    let scheduled_views = views;
    let scheduled_check = tokio::spawn(async move {
        if !is_stable_channel() {
            tracing::info!(
                channel = UPDATE_CHANNEL,
                version = %channel_version(),
                "development build: stable update feed is disabled"
            );
            return;
        }
        // Avoid adding network work to first paint and stream-server startup.
        tokio::time::sleep(Duration::from_secs(20)).await;
        scheduled_updater
            .check(scheduled_views, CheckKind::Automatic)
            .await;
    });

    UpdaterHandle { scheduled_check }
}

impl Updater {
    fn try_begin(&self) -> Option<BusyGuard> {
        self.busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| BusyGuard(self.busy.clone()))
    }

    fn available_update(&self) -> Option<AvailableUpdate> {
        self.available
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set_available(&self, update: Option<AvailableUpdate>) {
        *self
            .available
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = update;
    }

    async fn check(&self, views: UpdateViews, kind: CheckKind) {
        if !is_stable_channel() && matches!(kind, CheckKind::Automatic) {
            tracing::info!(
                channel = UPDATE_CHANNEL,
                "development build: skipping the automatic stable update check"
            );
            return;
        }

        let Some(_busy) = self.try_begin() else {
            return;
        };

        project_settings(
            views.clone(),
            SettingsUpdateState::Checking,
            "",
            SettingsUpdateAction::Checking,
            false,
        );

        let result = tokio::task::spawn_blocking(fetch_latest_stable)
            .await
            .context("update-check task failed")
            .and_then(|result| result);

        match result {
            Ok(Some(update)) => {
                tracing::info!(
                    version = %update.version,
                    can_install = update.can_install,
                    "SourceForge application update is available"
                );
                self.set_available(Some(update.clone()));
                project_settings(
                    views.clone(),
                    SettingsUpdateState::Available,
                    display_version(&update.version),
                    SettingsUpdateAction::ViewUpdate,
                    true,
                );
                project_available_update(views, update, false);
            }
            Ok(None) => {
                self.set_available(None);
                project_settings(
                    views,
                    SettingsUpdateState::UpToDate,
                    env!("CARGO_PKG_VERSION"),
                    SettingsUpdateAction::CheckAgain,
                    true,
                );
            }
            Err(error) => {
                tracing::warn!(%error, "SourceForge application update check failed");
                let state = match kind {
                    CheckKind::Automatic => SettingsUpdateState::Current,
                    CheckKind::Manual => SettingsUpdateState::Failed,
                };
                project_settings(
                    views,
                    state,
                    env!("CARGO_PKG_VERSION"),
                    SettingsUpdateAction::CheckAgain,
                    true,
                );
            }
        }
    }

    async fn install(&self, views: UpdateViews) {
        let Some(_busy) = self.try_begin() else {
            return;
        };
        let Some(update) = self.available_update() else {
            return;
        };

        if !update.can_install {
            let release_url = update.release_url.clone();
            let result = tokio::task::spawn_blocking(move || {
                open::that(&release_url).context("failed to open the GitHub release page")
            })
            .await
            .context("release-page task failed")
            .and_then(|result| result);
            if let Err(error) = result {
                tracing::warn!(%error, "failed to open GitHub release page");
                project_install_error(views, DialogStatus::OpenReleaseFailed);
            } else {
                close_update_dialog(views);
            }
            return;
        }

        let Some(asset) = update.asset.clone() else {
            tracing::error!("SourceForge update has no installer for this platform");
            project_install_error(views, DialogStatus::InstallFailed);
            return;
        };

        project_installing(views.clone(), &update.version);
        let version = update.version.clone();
        let result = tokio::task::spawn_blocking(move || stage_installer(&version, &asset))
            .await
            .context("updater task failed")
            .and_then(|result| result)
            .and_then(|installer| self.installer_request.queue(installer));

        match result {
            Ok(()) => {
                tracing::info!(
                    version = %update.version,
                    "application installer staged; shutting down before launch"
                );
                let _ = slint::invoke_from_event_loop(|| {
                    let _ = slint::quit_event_loop();
                });
            }
            Err(error) => {
                tracing::error!(%error, "application update failed");
                project_install_error(views, DialogStatus::InstallFailed);
            }
        }
    }
}

fn fetch_latest_stable() -> Result<Option<AvailableUpdate>> {
    let manifest = fetch_manifest()?;
    validate_manifest(&manifest)?;

    let is_newer =
        self_update::version::bump_is_greater(env!("CARGO_PKG_VERSION"), &manifest.version)
            .unwrap_or(false);
    if !is_newer {
        return Ok(None);
    }

    let asset = selected_manifest_asset(&manifest).cloned();
    // A development build used to refuse the in-app install and send the user
    // to the release page instead, which reads as "the desktop app cannot
    // update itself". Somebody who pressed a button called Install Update has
    // already asked to replace this build, and the manifest only ever names a
    // stable release, so the running channel decides nothing here: the installer
    // for this platform decides it.
    let can_install = cfg!(target_os = "windows")
        && asset
            .as_ref()
            .is_some_and(|asset| asset.kind == "installer");
    let download_size = asset.as_ref().map(|asset| asset.size);

    Ok(Some(AvailableUpdate {
        version: manifest.version,
        release_url: manifest.release_url,
        release_notes: manifest.release_notes,
        can_install,
        download_size,
        asset,
    }))
}

fn fetch_manifest() -> Result<UpdateManifest> {
    let client = blocking_client(Duration::from_secs(20))?;
    let response = get_https(&client, UPDATE_MANIFEST_URL)
        .context("failed to fetch the SourceForge update manifest")?;

    if let Some(length) = response.content_length()
        && length > MAX_MANIFEST_BYTES
    {
        bail!("SourceForge update manifest is larger than {MAX_MANIFEST_BYTES} bytes");
    }

    let mut body = String::new();
    response
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_string(&mut body)
        .context("failed to read the SourceForge update manifest")?;
    if body.len() as u64 > MAX_MANIFEST_BYTES {
        bail!("SourceForge update manifest is larger than {MAX_MANIFEST_BYTES} bytes");
    }

    serde_json::from_str(&body).context("SourceForge update manifest is not valid JSON")
}

fn validate_manifest(manifest: &UpdateManifest) -> Result<()> {
    if manifest.schema != UPDATE_MANIFEST_SCHEMA {
        bail!(
            "unsupported SourceForge manifest schema {}",
            manifest.schema
        );
    }
    if manifest.channel != "stable" {
        bail!("SourceForge manifest is not on the stable channel");
    }
    if !is_stable(&manifest.version) {
        bail!("SourceForge manifest has an invalid stable version");
    }
    if manifest.tag != canonical_release_tag(&manifest.version) {
        bail!("SourceForge manifest tag does not match its version");
    }
    let expected_release_url = format!(
        "https://github.com/{REPOSITORY_OWNER}/{REPOSITORY_NAME}/releases/tag/{}",
        manifest.tag
    );
    if manifest.release_url != expected_release_url {
        bail!("SourceForge manifest has an invalid GitHub release URL");
    }
    if manifest.assets.is_empty() {
        bail!("SourceForge manifest has no release assets");
    }

    let expected_prefix = format!("{SOURCEFORGE_RELEASES_URL}/{}/", manifest.version);
    for (key, asset) in &manifest.assets {
        if key.is_empty()
            || !key
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '-')
        {
            bail!("SourceForge manifest has an invalid asset key");
        }
        if asset.kind.trim().is_empty() {
            bail!("SourceForge manifest asset {key} has no kind");
        }
        if asset.filename.is_empty()
            || asset.filename.contains('/')
            || asset.filename.contains('\\')
            || asset.filename == "."
            || asset.filename == ".."
        {
            bail!("SourceForge manifest asset {key} has an invalid filename");
        }
        if asset.sha256.len() != 64
            || !asset
                .sha256
                .chars()
                .all(|character| character.is_ascii_hexdigit())
        {
            bail!("SourceForge manifest asset {key} has an invalid SHA-256 value");
        }
        if asset.size == 0 {
            bail!("SourceForge manifest asset {key} has an invalid size");
        }
        let expected_url = format!("{expected_prefix}{}/download", asset.filename);
        if asset.url != expected_url {
            bail!("SourceForge manifest asset {key} has an invalid download URL");
        }
    }

    Ok(())
}

fn selected_manifest_asset(manifest: &UpdateManifest) -> Option<&ManifestAsset> {
    let key = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("linux", "x86_64") => "linux-x64",
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x64",
        _ => return None,
    };
    manifest.assets.get(key)
}

fn blocking_client(timeout: Duration) -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("senzo/", env!("CARGO_PKG_VERSION")))
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("failed to build the update HTTP client")
}

/// Follow redirects manually so every hop, including SourceForge mirrors, must
/// stay on HTTPS. Returns only successful (2xx) responses.
fn get_https(
    client: &reqwest::blocking::Client,
    raw_url: &str,
) -> Result<reqwest::blocking::Response> {
    let mut url = Url::parse(raw_url).context("invalid update URL")?;
    for _ in 0..=MAX_REDIRECTS {
        if url.scheme() != "https" {
            bail!("update URL must use HTTPS");
        }

        let response = client
            .get(url.clone())
            .send()
            .with_context(|| format!("failed to request {url}"))?;
        let status = response.status();
        if status.is_redirection() {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .context("update redirect has no Location header")?
                .to_str()
                .context("update redirect has an invalid Location header")?;
            url = url
                .join(location)
                .context("update redirect has an invalid URL")?;
            continue;
        }
        if !status.is_success() {
            bail!("update request failed with HTTP {status}");
        }
        if response.url().scheme() != "https" {
            bail!("update response did not stay on HTTPS");
        }
        return Ok(response);
    }
    bail!("update request exceeded the redirect limit");
}

// Only the Windows installer staging path calls this today. Keep the portable
// download helper available for other platforms without a dead-code warning
// on non-Windows CI runners.
#[allow(dead_code)]
fn download_asset(asset: &ManifestAsset, destination: &Path) -> Result<()> {
    let parent = destination
        .parent()
        .context("update destination has no parent directory")?;
    std::fs::create_dir_all(parent)
        .with_context(|| format!("failed to create {}", parent.display()))?;

    let part = destination.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let client = blocking_client(Duration::from_secs(900))?;
    let mut response = get_https(&client, &asset.url)?;
    if let Some(length) = response.content_length()
        && length != asset.size
    {
        bail!("downloaded update has an unexpected Content-Length");
    }

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .with_context(|| format!("failed to create {}", part.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut written = 0u64;

    let result = (|| -> Result<()> {
        loop {
            let read = response
                .read(&mut buffer)
                .context("failed to read the update download")?;
            if read == 0 {
                break;
            }
            written = written
                .checked_add(read as u64)
                .context("update download size overflow")?;
            if written > asset.size {
                bail!("downloaded update is larger than the manifest declares");
            }
            file.write_all(&buffer[..read])
                .context("failed to write the update download")?;
            hasher.update(&buffer[..read]);
        }
        file.flush()
            .context("failed to flush the update download")?;
        file.sync_all()
            .context("failed to sync the update download")?;

        if written != asset.size {
            bail!("downloaded update size does not match the manifest");
        }
        let digest = hex::encode(hasher.finalize());
        if !digest.eq_ignore_ascii_case(&asset.sha256) {
            bail!("downloaded update SHA-256 does not match the manifest");
        }
        Ok(())
    })();

    if let Err(error) = result {
        drop(file);
        let _ = std::fs::remove_file(&part);
        return Err(error);
    }
    drop(file);

    if destination.exists() {
        std::fs::remove_file(destination)
            .with_context(|| format!("failed to replace {}", destination.display()))?;
    }
    std::fs::rename(&part, destination)
        .with_context(|| format!("failed to finalize {}", destination.display()))?;
    Ok(())
}

fn format_download_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    }
}

#[cfg(target_os = "windows")]
fn stage_installer(version: &str, asset: &ManifestAsset) -> Result<PathBuf> {
    let update_dir = crate::paths::get().updates().join(display_version(version));
    std::fs::create_dir_all(&update_dir)
        .with_context(|| format!("failed to create {}", update_dir.display()))?;
    let installer = update_dir.join("senzo-installer.exe");
    if installer.exists() {
        std::fs::remove_file(&installer)
            .with_context(|| format!("failed to remove stale {}", installer.display()))?;
    }
    download_asset(asset, &installer)?;
    Ok(installer)
}

#[cfg(target_os = "windows")]
fn launch_installer(installer: &std::path::Path) -> Result<()> {
    std::process::Command::new(installer)
        .args([
            "/SP-",
            "/SILENT",
            "/SUPPRESSMSGBOXES",
            "/CLOSEAPPLICATIONS",
            "/RESTARTAPPLICATIONS",
            "/LOG",
        ])
        .spawn()
        .with_context(|| format!("failed to launch {}", installer.display()))?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn stage_installer(_version: &str, _asset: &ManifestAsset) -> Result<PathBuf> {
    bail!("automatic installation is not available on this platform")
}

#[cfg(not(target_os = "windows"))]
fn launch_installer(_installer: &std::path::Path) -> Result<()> {
    bail!("automatic installation is not available on this platform")
}

fn display_version(version: &str) -> &str {
    version.trim().trim_start_matches(['v', 'V'])
}

fn canonical_release_tag(version: &str) -> String {
    format!("v{}", display_version(version))
}

fn is_stable(version: &str) -> bool {
    let version = display_version(version);
    let mut parts = version.split('.');
    let (Some(major), Some(minor), Some(patch), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    [major, minor, patch]
        .iter()
        .all(|part| !part.is_empty() && part.chars().all(|character| character.is_ascii_digit()))
}

/// Characters of release notes the dialog shows before it is cut off.
const RELEASE_NOTES_LIMIT: usize = 4_000;

/// The changelog shown when an update is available.
///
/// The published release body is a full GitHub page: download tables, badges,
/// separator rules, commit links and section headers. The update dialog is a
/// small panel and the text renderer has no table support, so the raw body used
/// to arrive as a wall of pipes and links. Only the release-notes section is
/// kept, flattened to bold headings and plain bullets.
fn release_notes_text(body: &str) -> String {
    let body = body.trim();
    let mut notes = clean_release_notes(body);
    if notes.trim().is_empty() {
        return "This update includes fixes and improvements.".to_owned();
    }

    if notes.chars().count() > RELEASE_NOTES_LIMIT {
        notes = truncate_release_notes(&notes, RELEASE_NOTES_LIMIT);
    }
    notes
}

fn truncate_release_notes(notes: &str, limit: usize) -> String {
    let shortened = notes.chars().take(limit).collect::<String>();
    let cut = shortened.rfind('\n').map_or(shortened.len(), |index| index);
    let kept = shortened.get(..cut).unwrap_or(&shortened).trim_end();
    format!("{kept}\n\n…")
}

/// Keep only the human-written part of a release body.
fn clean_release_notes(body: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut in_notes = false;
    let mut seen_notes_heading = false;
    for raw in body.lines() {
        let line = raw.trim();
        let heading = line.trim_start_matches('#').trim();
        let level = line
            .chars()
            .take_while(|character| *character == '#')
            .count();

        // A release body documents its downloads before the changelog. Start
        // at the notes heading so the dialog never renders that table.
        if !seen_notes_heading && level > 0 && heading.eq_ignore_ascii_case("release notes") {
            seen_notes_heading = true;
            in_notes = true;
            continue;
        }
        if seen_notes_heading && in_notes && level > 0 && level < 4 {
            break;
        }
        if !seen_notes_heading && level > 0 && heading.eq_ignore_ascii_case("source") {
            break;
        }

        if line.is_empty() {
            if lines.last().is_some_and(|last| !last.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        if line.starts_with('|')
            || line.starts_with('<')
            || line.starts_with("![")
            || line.starts_with("***")
            || line.starts_with("___")
            || line
                .chars()
                .all(|character| matches!(character, '-' | '*' | '_' | ' '))
            || line.to_ascii_lowercase().starts_with("**full changelog**")
            || line.to_ascii_lowercase().starts_with("full changelog")
            || line.to_ascii_lowercase().starts_with("**full comparison**")
        {
            continue;
        }

        let text = clean_markdown_line(line);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        if level >= 4 {
            lines.push(format!("**{text}**"));
        } else {
            lines.push(text.to_owned());
        }
    }

    let mut cleaned = lines.join("\n");
    while cleaned.contains("\n\n\n") {
        cleaned = cleaned.replace("\n\n\n", "\n\n");
    }
    cleaned.trim().to_owned()
}

/// Reduce one line of markdown to the text a small dialog can show.
fn clean_markdown_line(line: &str) -> String {
    let mut text = line.to_owned();
    // [label](url) -> label
    while let Some(start) = text.find('[') {
        let Some(label_end) = text[start..].find(']').map(|index| start + index) else {
            break;
        };
        let after = &text[label_end + 1..];
        let Some(close) = after.strip_prefix('(').and_then(|rest| rest.find(')')) else {
            break;
        };
        let link_end = label_end + 1 + close + 1;
        let label = text[start + 1..label_end].to_owned();
        text = format!("{}{}{}", &text[..start], label, &text[link_end..]);
    }
    let mut text = text
        .replace("**", "")
        .replace('`', "")
        .replace("<br>", " ")
        .trim()
        .to_owned();

    // Drop the trailing commit reference the notes generator appends.
    if let Some(open) = text.rfind(" (")
        && text.ends_with(')')
    {
        let reference = &text[open + 2..text.len() - 1];
        if !reference.is_empty()
            && reference
                .chars()
                .all(|character| character.is_ascii_hexdigit())
        {
            text.truncate(open);
        }
    }

    let bullet = text.starts_with("- ") || text.starts_with("* ") || text.starts_with("+ ");
    let mut text = if bullet {
        format!("- {}", text[2..].trim())
    } else {
        text
    };
    while text.contains("  ") {
        text = text.replace("  ", " ");
    }
    text
}

fn release_notes(notes: &str) -> slint::StyledText {
    let notes = release_notes_text(notes);

    slint::StyledText::from_markdown(&notes)
        .unwrap_or_else(|_| slint::StyledText::from_plain_text(&notes))
}

fn project_settings(
    views: UpdateViews,
    state: SettingsUpdateState,
    version: &str,
    action: SettingsUpdateAction,
    enabled: bool,
) {
    let version = version.to_owned();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = views.ui.upgrade() {
            ui.set_settings_update_state(state as i32);
            ui.set_settings_update_version(version.as_str().into());
            ui.set_settings_update_action_kind(action as i32);
            ui.set_settings_update_action_enabled(enabled);
        }
        if let Some(tray) = views.tray.as_ref() {
            tray.set_update_state(state as i32);
            tray.set_update_version(version.as_str().into());
            if !matches!(state, SettingsUpdateState::Available) {
                tray.set_update_can_install(false);
            }
        }
    });
}

fn project_available_update(views: UpdateViews, update: AvailableUpdate, open_dialog: bool) {
    let version = display_version(&update.version).to_owned();
    let notes = release_notes(&update.release_notes);
    let can_install = update.can_install;
    let download_size = update
        .download_size
        .map(format_download_size)
        .unwrap_or_default();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = views.ui.upgrade() {
            ui.set_update_banner_size(download_size.into());
            ui.set_update_dialog_version(version.into());
            ui.set_update_dialog_notes(notes);
            ui.set_update_dialog_can_install(can_install);
            ui.set_update_dialog_status_state(DialogStatus::None as i32);
            ui.set_update_installing(false);
            if open_dialog {
                ui.set_update_dialog_open(true);
            }
        }
        if let Some(tray) = views.tray.as_ref() {
            tray.set_update_can_install(can_install);
            tray.set_update_installing(false);
        }
    });
}

fn project_installing(views: UpdateViews, version: &str) {
    let version = display_version(version).to_owned();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = views.ui.upgrade() {
            ui.set_update_dialog_version(version.into());
            ui.set_update_installing(true);
            ui.set_update_dialog_status_state(DialogStatus::Downloading as i32);
        }
        if let Some(tray) = views.tray.as_ref() {
            tray.set_update_installing(true);
        }
    });
}

fn project_install_error(views: UpdateViews, status: DialogStatus) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = views.ui.upgrade() {
            ui.set_update_installing(false);
            ui.set_update_dialog_status_state(status as i32);
            // The banner starts an install without opening the dialog, so a
            // failure must reveal it or the user would get no feedback.
            ui.set_update_dialog_open(true);
        }
        if let Some(tray) = views.tray.as_ref() {
            tray.set_update_installing(false);
        }
    });
}

fn close_update_dialog(views: UpdateViews) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = views.ui.upgrade() {
            ui.set_update_dialog_open(false);
        }
        if let Some(tray) = views.tray.as_ref() {
            tray.set_update_installing(false);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_with_asset() -> UpdateManifest {
        let mut assets = BTreeMap::new();
        assets.insert(
            "windows-x64".to_owned(),
            ManifestAsset {
                kind: "installer".to_owned(),
                filename: "SENZO-Setup-v1.2.3-x64.exe".to_owned(),
                url: "https://sourceforge.net/projects/senzo/files/releases/1.2.3/SENZO-Setup-v1.2.3-x64.exe/download".to_owned(),
                sha256: "a".repeat(64),
                size: 123,
            },
        );
        UpdateManifest {
            schema: UPDATE_MANIFEST_SCHEMA,
            version: "1.2.3".to_owned(),
            channel: "stable".to_owned(),
            tag: "v1.2.3".to_owned(),
            release_url: "https://github.com/Sensei002/senzo/releases/tag/v1.2.3".to_owned(),
            release_notes: String::new(),
            assets,
        }
    }

    #[test]
    fn stable_release_filter_rejects_prereleases() {
        assert!(is_stable("v1.2.3"));
        assert!(!is_stable("v1.2.3-beta.1"));
        assert!(!is_stable("v1.2"));
        assert!(!is_stable("v1.2.3.4"));
    }

    #[test]
    fn v018_updater_can_bootstrap_from_the_v019_asset_names() {
        // The v0.1.8 updater used self_update with identifier "senzo" and the
        // Windows target. Keep this test so a future asset rename cannot break
        // the one-way migration to the SourceForge-based updater.
        let release = self_update::update::Release {
            name: "v0.1.9".to_owned(),
            version: "0.1.9".to_owned(),
            assets: [
                "senzo-v0.1.9-r68-arm64-v8a.apk",
                "senzo-v0.1.9-r68-armeabi-v7a.apk",
                "senzo-v0.1.9-x86_64-pc-windows-msvc.zip",
                "SENZO-Setup-v0.1.9-x64.exe",
            ]
            .into_iter()
            .map(|name| self_update::update::ReleaseAsset {
                name: name.to_owned(),
                download_url: String::new(),
            })
            .collect(),
            ..Default::default()
        };

        let asset = release
            .asset_for("x86_64-pc-windows-msvc", Some("senzo"))
            .expect("v0.1.8 updater must find the Windows updater archive");
        assert_eq!(asset.name, "senzo-v0.1.9-x86_64-pc-windows-msvc.zip");
    }

    #[test]
    fn manifest_validation_accepts_a_stable_sourceforge_release() {
        validate_manifest(&manifest_with_asset()).expect("valid manifest");
    }

    #[test]
    fn manifest_validation_rejects_non_https_asset_urls() {
        let mut manifest = manifest_with_asset();
        manifest.assets.get_mut("windows-x64").unwrap().url =
            "http://sourceforge.net/projects/senzo/files/releases/1.2.3/a.exe/download".to_owned();
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn manifest_validation_rejects_asset_paths_outside_the_version() {
        let mut manifest = manifest_with_asset();
        manifest.assets.get_mut("windows-x64").unwrap().url =
            "https://sourceforge.net/projects/senzo/files/releases/9.9.9/a.exe/download".to_owned();
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn manifest_validation_rejects_asset_urls_with_extra_path_segments() {
        let mut manifest = manifest_with_asset();
        manifest.assets.get_mut("windows-x64").unwrap().url =
            "https://sourceforge.net/projects/senzo/files/releases/1.2.3/extra/a.exe/download"
                .to_owned();
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn manifest_validation_rejects_bad_checksums() {
        let mut manifest = manifest_with_asset();
        manifest.assets.get_mut("windows-x64").unwrap().sha256 = "xyz".to_owned();
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn release_urls_use_the_versioned_tag() {
        assert_eq!(canonical_release_tag("1.2.3"), "v1.2.3");
        assert_eq!(canonical_release_tag("v1.2.3"), "v1.2.3");
    }

    #[test]
    fn updater_targets_the_published_repository() {
        assert_eq!(REPOSITORY_OWNER, "Sensei002");
        assert_eq!(REPOSITORY_NAME, "senzo");
    }

    #[test]
    fn update_channel_is_an_explicit_build_setting() {
        assert!(matches!(UPDATE_CHANNEL, "stable" | "development"));
    }

    #[test]
    fn release_notes_are_bounded() {
        assert!(release_notes_text(&"x".repeat(7_000)).chars().count() < 6_010);
    }

    #[test]
    fn update_dialog_shows_only_the_release_notes() {
        let body = concat!(
            "## SENZO v0.1.3\n\n",
            "A high-performance media center.\n\n",
            "### Downloads\n\n",
            "| Platform | Download |\n| --- | --- |\n",
            "| Windows | [Download](https://example.com/setup.exe) |\n\n",
            "---\n\n",
            "### Release notes\n\n",
            "#### Fixes and reliability\n\n",
            "- Fixed search stalling ([a1b2c3d](https://example.com/commit/a1b2c3d))\n",
            "- Removed fragile \u{0060}timer\u{0060} fades\n\n",
            "---\n\n",
            "### Source\n\n",
            "[Browse the source](https://example.com/tree/v0.1.3)\n",
        );
        let notes = release_notes_text(body);
        assert_eq!(
            notes,
            "**Fixes and reliability**\n\n- Fixed search stalling\n- Removed fragile timer fades"
        );
        assert!(!notes.contains('|'), "tables must not reach the dialog");
        assert!(
            !notes.contains("https://"),
            "links must not reach the dialog"
        );
    }

    #[test]
    fn update_dialog_has_a_fallback_without_release_notes() {
        assert_eq!(
            release_notes_text(""),
            "This update includes fixes and improvements."
        );
    }

    #[test]
    fn installer_handoff_preserves_the_staged_path() {
        let (request, launcher) = installer_handoff();
        request.queue(PathBuf::from("senzo-installer.exe")).unwrap();

        assert_eq!(
            launcher.take_pending(),
            Some(PathBuf::from("senzo-installer.exe"))
        );
    }
}
