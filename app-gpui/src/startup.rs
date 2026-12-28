use std::path::PathBuf;

use anyhow::Context as _;
use senzo_storage::paths::AppPaths;

use crate::{
    logging,
    platform::win32::{self, SingleInstanceAcquire, SingleInstanceGuard},
    single_instance::{self, AppCommand, PrimaryInstance},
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
    pub initial_command: Option<AppCommand>,
    pub forwarded_commands: Option<std::sync::mpsc::Receiver<AppCommand>>,
    pub start_hidden: bool,
    _single_instance: SingleInstanceGuard,
}

pub enum StartupOutcome {
    Primary(StartupContext),
    AlreadyRunning,
}

/// Runs the pre-runtime startup stages once for this process.
pub fn initialize() -> anyhow::Result<StartupOutcome> {
    let single_instance =
        match win32::acquire_single_instance(SINGLE_INSTANCE_MUTEX).map_err(|message| {
            anyhow::anyhow!("could not acquire the single-instance lock: {message}")
        })? {
            SingleInstanceAcquire::Primary(guard) => guard,
            SingleInstanceAcquire::AlreadyRunning => {
                // Another instance owns the mutex. Forward the startup command
                // over TCP so deep links / activate reach the primary.
                let _ = single_instance::acquire(std::env::args_os());
                return Ok(StartupOutcome::AlreadyRunning);
            }
        };

    let primary = match single_instance::acquire(std::env::args_os()) {
        Ok(single_instance::InstanceStartup::Primary(primary)) => primary,
        Ok(single_instance::InstanceStartup::Forwarded) => {
            return Ok(StartupOutcome::AlreadyRunning);
        }
        Err(error) => {
            tracing::warn!(%error, "single-instance TCP command channel unavailable; continuing without forwarded command support");
            let (_tx, rx) = std::sync::mpsc::channel();
            PrimaryInstance {
                initial_command: None,
                commands: rx,
                start_hidden: false,
            }
        }
    };

    finish_primary_startup(single_instance, primary)
}

/// Same as [`initialize`] with an explicit mutex name so tests can exercise
/// duplicate-instance detection without colliding with a running SENZO.
/// This path does not bind the TCP forwarding port.
pub fn initialize_named(instance_name: &str) -> anyhow::Result<StartupOutcome> {
    let single_instance =
        match win32::acquire_single_instance(instance_name).map_err(|message| {
            anyhow::anyhow!("could not acquire the single-instance lock: {message}")
        })? {
            SingleInstanceAcquire::Primary(guard) => guard,
            SingleInstanceAcquire::AlreadyRunning => return Ok(StartupOutcome::AlreadyRunning),
        };

    let (_tx, rx) = std::sync::mpsc::channel();
    let primary = PrimaryInstance {
        initial_command: None,
        commands: rx,
        start_hidden: false,
    };
    finish_primary_startup(single_instance, primary)
}

fn finish_primary_startup(
    single_instance: SingleInstanceGuard,
    primary: PrimaryInstance,
) -> anyhow::Result<StartupOutcome> {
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
        initial_command: primary.initial_command,
        forwarded_commands: Some(primary.commands),
        start_hidden: primary.start_hidden,
        _single_instance: single_instance,
    }))
}

/// Logs a user-facing notice without requiring the logger to be initialized.
pub fn note_deep_link_rejected(link: &str) {
    logging::warn(&format!(
        "rejected magnet/stremio deep link in GPUI search: {link}; the Slint deep-link handler is not ported yet"
    ));
}
