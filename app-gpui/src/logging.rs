//! Small self-contained file logger for the GPUI client.
//!
//! `app-gpui` intentionally does not pull the Slint app's `tracing` stack:
//! startup logging, panic capture and playback diagnostics only need an
//! append-only `senzo.log` under the shared SENZO data directory so the GPUI
//! build keeps the same log location as the existing Slint client.
#![allow(dead_code)]

use std::{
    fs::{File, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

const MAX_MESSAGE_CHARS: usize = 8_192;

pub struct FileLogger {
    path: PathBuf,
    file: Mutex<File>,
}

static LOGGER: OnceLock<FileLogger> = OnceLock::new();
static PANIC_HOOK: OnceLock<()> = OnceLock::new();

impl FileLogger {
    fn write_line(&self, line: &str) {
        let mut file = self
            .file
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = writeln!(file, "{line}");
        let _ = file.flush();
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Formats one log line in the same `YYYY-MM-DDTHH:MM:SS.mmmZ LEVEL message`
/// shape used by SENZO's diagnostics. Kept public for unit testing.
pub fn format_line(timestamp_ms: Option<u128>, level: &str, message: &str) -> String {
    let timestamp = timestamp_ms
        .map(format_utc_millis)
        .unwrap_or_else(|| "----------T--:--:--.---Z".to_owned());
    let sanitized = message.replace('\r', " ").replace('\n', " ");
    let length = sanitized.chars().count();
    let bounded = if length > MAX_MESSAGE_CHARS {
        let truncated: String = sanitized.chars().take(MAX_MESSAGE_CHARS).collect();
        format!(
            "{truncated}… ({} chars truncated)",
            length - MAX_MESSAGE_CHARS
        )
    } else {
        sanitized
    };
    format!("{timestamp} {level:<5} {bounded}")
}

fn format_utc_millis(timestamp_ms: u128) -> String {
    let seconds = (timestamp_ms / 1000) as i64;
    let millis = (timestamp_ms % 1000) as u32;
    let Some(utc) = chrono::DateTime::from_timestamp(seconds, millis * 1_000_000) else {
        return "----------T--:--:--.---Z".to_owned();
    };
    utc.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn now_millis() -> Option<u128> {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis())
}

/// Initializes the process-wide logger in `log_dir/senzo.log` and installs a
/// panic hook that records panics before delegating to the previous hook.
pub fn initialize(log_dir: &Path) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(log_dir)?;
    let path = log_dir.join("senzo.log");
    let file = OpenOptions::new().create(true).append(true).open(&path)?;
    let logger = FileLogger {
        path: path.clone(),
        file: Mutex::new(file),
    };
    if LOGGER.set(logger).is_err() {
        return Ok(path);
    }
    install_panic_hook();
    info(&format!("GPUI logger initialized at {}", path.display()));
    Ok(path)
}

fn install_panic_hook() {
    if PANIC_HOOK.set(()).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            })
            .unwrap_or_else(|| "unknown location".to_owned());
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|value| (*value).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".to_owned());
        let line = format!("panic at {location}: {payload}");
        error(&line);
        write_crash_marker(&line);
        previous(info);
    }));
}

fn crash_marker_path() -> Option<PathBuf> {
    LOGGER
        .get()
        .map(|logger| logger.path().with_file_name("crash-report.pending.txt"))
}

fn write_crash_marker(message: &str) {
    let Some(path) = crash_marker_path() else {
        return;
    };
    let body = format!(
        "SENZO GPUI crash marker\nversion: {}\nos: {}\narch: {}\ntime_utc: {}\nmessage: {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        chrono::Utc::now().to_rfc3339(),
        message
    );
    let _ = std::fs::write(path, body);
}

pub fn take_pending_crash_marker() -> Option<String> {
    let path = crash_marker_path()?;
    let content = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    Some(content)
}

pub fn has_pending_crash_marker() -> bool {
    crash_marker_path().is_some_and(|path| path.is_file())
}

pub fn log(level: &str, message: &str) {
    let line = format_line(now_millis(), level, message);
    if let Some(logger) = LOGGER.get() {
        logger.write_line(&line);
    } else {
        eprintln!("{line}");
    }
}

pub fn info(message: &str) {
    log("INFO", message);
}

pub fn warn(message: &str) {
    log("WARN", message);
}

pub fn error(message: &str) {
    log("ERROR", message);
}

pub fn debug(message: &str) {
    log("DEBUG", message);
}

#[cfg(test)]
pub fn log_path() -> Option<&'static Path> {
    LOGGER.get().map(FileLogger::path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_line_format_is_single_line_with_bounded_message() {
        let line = format_line(Some(0), "INFO", "hello\nworld");
        assert_eq!(line, "1970-01-01T00:00:00.000Z INFO  hello world");

        let long = "x".repeat(MAX_MESSAGE_CHARS + 25);
        let line = format_line(Some(1_000), "ERROR", &long);
        assert!(line.contains("ERROR"));
        assert!(line.contains("25 chars truncated"));
        assert!(!line.contains('\n'));
    }

    #[test]
    fn log_line_tolerates_invalid_timestamps() {
        assert!(format_line(None, "WARN", "offline").starts_with("----------T--:--:--.---Z WARN"));
    }

    #[test]
    fn file_logger_appends_for_shared_data_directory() {
        let directory =
            std::env::temp_dir().join(format!("senzo-gpui-logging-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("temp dir");
        let log_path = directory.join("senzo.log");
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .expect("log file");
        let logger = FileLogger {
            path: log_path.clone(),
            file: Mutex::new(file),
        };
        logger.write_line(&format_line(Some(0), "INFO", "first"));
        logger.write_line(&format_line(Some(1_000), "WARN", "second"));
        let content = std::fs::read_to_string(&log_path).expect("read log");
        assert!(content.contains("INFO  first"));
        assert!(content.contains("WARN  second"));
        assert_eq!(logger.path(), log_path.as_path());
        let _ = std::fs::remove_dir_all(&directory);
    }
}
