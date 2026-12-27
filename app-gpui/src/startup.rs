//! Pre-runtime startup stages for the GPUI client.
//!
//! Order matters and is kept explicit here:
//! 1. single-instance lock (so a second process never touches storage),
//! 2. shared SENZO data paths ([`senzo_storage::paths`]),
//! 3. database-backed file logging + panic capture,
//! 4. stream-server stage description (not bundled in this build yet).
//!
//! The database, credential store, Stremio core runtime and GPUI window are
//! started after this function succeeds (see `backend::start` and `main`).
#![allow(dead_code)]

use std::path::PathBuf;

use anyhow::Context as _;
use senzo_storage::paths::AppPaths;

use crate::{
    logging,
    platform::win32::{self, SingleInstanceAcquire, SingleInstanceGuard},
};

/// Named mutex held for the lifetime of the primary GPUI process.
pub const SINGLE_INSTANCE_MUTEX: &str = "Local\\SENZO-GPUI-Desktop";

/// Whether the bundled streaming server is available in this build. The GPUI
/// crate deliberately does not link `stream-server` (it pulls the root
/// workspace dependency graph), so the stage is reported honestly instead of
/// being silently skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamServerStage {
    NotBundled,
}

impl StreamServerStage {
    pub const CURRENT: Self = Self::NotBundled;

    pub const fn is_available(self) -> bool {
        match self {
            Self::NotBundled => false,
        }
    }

    pub const fn status_message(self) -> &'static str {
        match self {
            Self::NotBundled => {
                "streaming server is not bundled in this GPUI build; torrent and local-server playback stay unavailable until the M10 playback milestone"
            }
        }
    }
}

pub struct StartupContext {
    pub paths: &'static AppPaths,
    pub log_path: PathBuf,
    pub stream_server: StreamServerStage,
    _single_instance: SingleInstanceGuard,
}

pub enum StartupOutcome {
    Primary(StartupContext),
    AlreadyRunning,
}

/// Runs the pre-runtime startup stages once for this process.
pub fn initialize() -> anyhow::Result<StartupOutcome> {
    initialize_named(SINGLE_INSTANCE_MUTEX)
}

/// Same as [`initialize`] with an explicit mutex name so tests can exercise
/// duplicate-instance detection without colliding with a running SENZO.
pub fn initialize_named(instance_name: &str) -> anyhow::Result<StartupOutcome> {
    let single_instance =
        match win32::acquire_single_instance(instance_name).map_err(|message| {
            anyhow::anyhow!("could not acquire the single-instance lock: {message}")
        })? {
            SingleInstanceAcquire::Primary(guard) => guard,
            SingleInstanceAcquire::AlreadyRunning => return Ok(StartupOutcome::AlreadyRunning),
        };
    let paths = senzo_storage::paths::initialize()
        .context("could not initialize the SENZO application data directory")?;
    let log_path = logging::initialize(paths.logs()).with_context(|| {
        format!(
            "could not initialize GPUI logging in {}",
            paths.logs().display()
        )
    })?;
    let stream_server = StreamServerStage::CURRENT;
    logging::info(&format!(
        "startup: paths root={} database={} logs={}",
        paths.root().display(),
        paths.database().display(),
        paths.logs().display()
    ));
    logging::info(&format!("startup: {}", stream_server.status_message()));
    Ok(StartupOutcome::Primary(StartupContext {
        paths,
        log_path,
        stream_server,
        _single_instance: single_instance,
    }))
}

/// Logs a user-facing notice without requiring the logger to be initialized.
pub fn note_deep_link_rejected(link: &str) {
    logging::warn(&format!(
        "rejected magnet/stremio deep link in GPUI search: {link}; the Slint deep-link handler is not ported yet"
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("senzo-gpui-startup-{label}-{}", std::process::id()))
    }

    #[test]
    fn stream_server_stage_is_honestly_reported_as_not_bundled() {
        let stage = StreamServerStage::CURRENT;
        assert!(!stage.is_available());
        assert!(stage.status_message().contains("not bundled"));
    }

    #[test]
    fn logging_failure_is_reported_when_log_directory_is_a_file() {
        let file = temp_path("logs-file");
        let _ = std::fs::remove_dir_all(&file);
        let _ = std::fs::remove_file(&file);
        std::fs::write(&file, b"not a directory").expect("temp file");
        let result = logging::initialize(&file);
        assert!(result.is_err(), "a file cannot host the SENZO log file");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn logging_initialization_creates_appendable_log_file() {
        let directory = temp_path("logs-dir");
        let _ = std::fs::remove_dir_all(&directory);
        let path = logging::initialize(&directory).expect("log file");
        assert_eq!(path, directory.join("senzo.log"));
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[cfg(windows)]
    #[test]
    fn duplicate_instance_is_reported_before_any_storage_work() {
        let name = format!("Local\\SENZO-GPUI-Startup-Test-{}", std::process::id());
        let first = initialize_named(&name).expect("first instance");
        assert!(matches!(first, StartupOutcome::Primary(_)));
        let second = initialize_named(&name).expect("second instance");
        assert!(matches!(second, StartupOutcome::AlreadyRunning));
        drop(first);
        drop(second);
        let third = initialize_named(&name).expect("third instance");
        assert!(matches!(third, StartupOutcome::Primary(_)));
        drop(third);
    }
}
