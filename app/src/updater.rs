use std::{
    path::PathBuf,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use anyhow::{Context, Result, bail};
#[cfg(target_os = "windows")]
use self_update::backends::github::Update;
use self_update::{backends::github::ReleaseList, update::Release};
use slint::{ComponentHandle, Weak};
use tokio::task::JoinHandle;

use crate::{MainWindow, tray};

const REPOSITORY_OWNER: &str = "Sensei002";
const REPOSITORY_NAME: &str = "senzo";
// Injected by build.rs from CI. `development` builds are intentionally kept
// away from the stable GitHub release feed: a branch build must never replace
// itself with the last published `main` release.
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
#[cfg(target_os = "windows")]
const WINDOWS_ASSET_IDENTIFIER: &str = "senzo";
#[cfg(target_os = "windows")]
const WINDOWS_INSTALLER_NAME: &str = "senzo-installer";

#[derive(Clone)]
struct AvailableUpdate {
    release: Release,
    can_install: bool,
    download_size: Option<u64>,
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
                    version = %update.release.version,
                    can_install = update.can_install,
                    "GitHub application update is available"
                );
                self.set_available(Some(update.clone()));
                project_settings(
                    views.clone(),
                    SettingsUpdateState::Available,
                    display_version(&update.release.version),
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
                tracing::warn!(%error, "GitHub application update check failed");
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
            let version = update.release.version.clone();
            let result = tokio::task::spawn_blocking(move || {
                open::that(release_page_url(&version))
                    .context("failed to open the GitHub release page")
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

        project_installing(views.clone(), &update.release.version);
        let version = update.release.version.clone();
        let result = tokio::task::spawn_blocking(move || stage_installer(&version))
            .await
            .context("updater task failed")
            .and_then(|result| result)
            .and_then(|installer| self.installer_request.queue(installer));

        match result {
            Ok(()) => {
                tracing::info!(
                    version = %update.release.version,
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
    let releases = ReleaseList::configure()
        .repo_owner(REPOSITORY_OWNER)
        .repo_name(REPOSITORY_NAME)
        .build()
        .context("invalid GitHub release configuration")?
        .fetch()
        .context("failed to fetch GitHub releases")?;

    let release = latest_stable_release(releases, env!("CARGO_PKG_VERSION"));

    Ok(release.map(|release| AvailableUpdate {
        // A development build may inspect the stable feed, but it must not
        // replace itself with an older published release. Only a stable build
        // can hand off to the downloaded installer.
        can_install: is_stable_channel() && has_native_installer(&release),
        download_size: release_asset_size(&release),
        release,
    }))
}

fn latest_stable_release(
    releases: impl IntoIterator<Item = Release>,
    current_version: &str,
) -> Option<Release> {
    releases
        .into_iter()
        .filter(|release| {
            is_stable(&release.version)
                && self_update::version::bump_is_greater(current_version, &release.version)
                    .unwrap_or(false)
        })
        .reduce(|latest, candidate| {
            if self_update::version::bump_is_greater(&latest.version, &candidate.version)
                .unwrap_or(false)
            {
                candidate
            } else {
                latest
            }
        })
}

fn is_stable(version: &str) -> bool {
    !version.trim().trim_start_matches(['v', 'V']).contains('-')
}

#[cfg(target_os = "windows")]
fn has_native_installer(release: &Release) -> bool {
    release
        .asset_for(self_update::get_target(), Some(WINDOWS_ASSET_IDENTIFIER))
        .is_some()
}

#[cfg(not(target_os = "windows"))]
fn has_native_installer(_release: &Release) -> bool {
    false
}

fn release_asset_size(release: &Release) -> Option<u64> {
    let identifier: Option<&str> = {
        #[cfg(target_os = "windows")]
        {
            Some(WINDOWS_ASSET_IDENTIFIER)
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    };
    let asset = release.asset_for(self_update::get_target(), identifier)?;
    let client = reqwest::blocking::Client::builder()
        .user_agent("senzo")
        .timeout(Duration::from_secs(8))
        .build()
        .ok()?;
    let response = client.head(&asset.download_url).send().ok()?;
    if response.status().is_success() {
        response.content_length()
    } else {
        None
    }
}

fn format_download_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    }
}

#[cfg(target_os = "windows")]
fn stage_installer(version: &str) -> Result<PathBuf> {
    let update_dir = crate::paths::get().updates().join(display_version(version));
    std::fs::create_dir_all(&update_dir)
        .with_context(|| format!("failed to create {}", update_dir.display()))?;
    let installer = update_dir.join("senzo-installer.exe");
    if installer.exists() {
        std::fs::remove_file(&installer)
            .with_context(|| format!("failed to remove stale {}", installer.display()))?;
    }
    let release_tag = canonical_release_tag(version);

    let status = Update::configure()
        .repo_owner(REPOSITORY_OWNER)
        .repo_name(REPOSITORY_NAME)
        .target(self_update::get_target())
        .identifier(WINDOWS_ASSET_IDENTIFIER)
        .target_version_tag(&release_tag)
        .current_version(env!("CARGO_PKG_VERSION"))
        .bin_name(WINDOWS_INSTALLER_NAME)
        .bin_path_in_archive("senzo-installer.exe")
        .bin_install_path(&installer)
        .show_download_progress(false)
        .show_output(false)
        .no_confirm(true)
        .build()
        .context("invalid GitHub updater configuration")?
        .update()
        .context("self_update failed to stage the installer")?;

    if !status.updated() && !installer.is_file() {
        bail!("self_update did not stage the installer");
    }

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
fn stage_installer(_version: &str) -> Result<PathBuf> {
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

fn release_page_url(version: &str) -> String {
    let tag = canonical_release_tag(version);
    format!(
        "https://github.com/{REPOSITORY_OWNER}/{REPOSITORY_NAME}/releases/tag/{}",
        percent_encoding::utf8_percent_encode(&tag, percent_encoding::NON_ALPHANUMERIC)
    )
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
fn release_notes_text(release: &Release) -> String {
    let body = release
        .body
        .as_deref()
        .map(str::trim)
        .filter(|body| !body.is_empty())
        .unwrap_or_default();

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
        .replace("`", "")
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

fn release_notes(release: &Release) -> slint::StyledText {
    let notes = release_notes_text(release);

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
    let version = display_version(&update.release.version).to_owned();
    let notes = release_notes(&update.release);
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

    #[test]
    fn stable_release_filter_rejects_prereleases() {
        assert!(is_stable("v1.2.3"));
        assert!(!is_stable("v1.2.3-beta.1"));
    }

    #[test]
    fn latest_stable_release_is_selected_independently_of_api_order() {
        let releases = ["1.1.0", "1.3.0-beta.1", "1.2.0"]
            .into_iter()
            .map(|version| Release {
                version: version.to_owned(),
                ..Release::default()
            });

        let release = latest_stable_release(releases, "1.0.0").expect("new release");
        assert_eq!(release.version, "1.2.0");
    }

    #[test]
    fn release_urls_and_api_lookups_use_the_versioned_tag() {
        assert_eq!(canonical_release_tag("1.2.3"), "v1.2.3");
        assert_eq!(canonical_release_tag("v1.2.3"), "v1.2.3");
        assert!(release_page_url("1.2.3").ends_with("/v1%2E2%2E3"));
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

    fn release_with_body(body: &str) -> Release {
        Release {
            body: Some(body.to_owned()),
            ..Release::default()
        }
    }

    #[test]
    fn release_notes_are_bounded() {
        let release = Release {
            body: Some("x".repeat(7_000)),
            ..Release::default()
        };
        assert!(release_notes_text(&release).chars().count() < 6_010);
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
        let notes = release_notes_text(&release_with_body(body));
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
            release_notes_text(&release_with_body("")),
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
