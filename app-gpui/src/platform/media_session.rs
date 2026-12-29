//! OS-level playback presence: system media controls (SMTC on Windows, MPRIS on
//! Linux, MediaRemote on macOS via `souvlaki`) plus a sleep inhibitor
//! (`keepawake`) that holds the machine and display awake while a video plays.
//!
//! Adapted for the GPUI build: control events are forwarded to the running
//! SENZO instance over the local single-instance command channel.

use std::{
    io::Read as _,
    path::PathBuf,
    sync::mpsc::{self, Sender},
    time::Duration,
};

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};

const DISPLAY_NAME: &str = "SENZO";
const DBUS_NAME: &str = "senzo";
const WAKE_REVERSE_DOMAIN: &str = "com.stremio.native";

enum Command {
    Attach {
        hwnd: Option<usize>,
    },
    Metadata {
        title: String,
        album: Option<String>,
        cover_url: Option<String>,
        duration: Duration,
    },
    Playback {
        playing: bool,
        position: Duration,
    },
    Clear,
}

#[derive(Clone)]
pub struct MediaSession {
    commands: Sender<Command>,
}

impl MediaSession {
    pub fn new() -> Self {
        let (commands, receiver) = mpsc::channel::<Command>();

        std::thread::Builder::new()
            .name("senzo-gpui-media-session".to_owned())
            .spawn(move || {
                let mut worker = Worker::new();
                while let Ok(command) = receiver.recv() {
                    worker.handle(command);
                }
            })
            .expect("spawn media-session thread");

        Self { commands }
    }

    pub fn attach(&self, hwnd: Option<usize>) {
        let _ = self.commands.send(Command::Attach { hwnd });
    }

    pub fn set_metadata(
        &self,
        title: &str,
        album: Option<&str>,
        cover_url: Option<&str>,
        duration_secs: i64,
    ) {
        let _ = self.commands.send(Command::Metadata {
            title: title.to_owned(),
            album: album
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            cover_url: cover_url
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            duration: secs_to_duration(duration_secs),
        });
    }

    pub fn set_playback(&self, playing: bool, position_secs: i64) {
        let _ = self.commands.send(Command::Playback {
            playing,
            position: secs_to_duration(position_secs),
        });
    }

    pub fn clear(&self) {
        let _ = self.commands.send(Command::Clear);
    }
}

impl Default for MediaSession {
    fn default() -> Self {
        Self::new()
    }
}

struct Worker {
    controls: Option<MediaControls>,
    attached: bool,
    wake: Option<keepawake::KeepAwake>,
    last_metadata: Option<(String, Option<String>, Option<String>, Duration)>,
    last_playback: Option<(bool, Duration)>,
}

impl Worker {
    fn new() -> Self {
        Self {
            controls: None,
            attached: false,
            wake: None,
            last_metadata: None,
            last_playback: None,
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Attach { hwnd } => self.attach(hwnd),
            Command::Metadata {
                title,
                album,
                cover_url,
                duration,
            } => self.set_metadata(title, album, cover_url, duration),
            Command::Playback { playing, position } => self.set_playback(playing, position),
            Command::Clear => self.clear(),
        }
    }

    fn attach(&mut self, hwnd: Option<usize>) {
        if self.attached {
            return;
        }
        if cfg!(target_os = "windows") && hwnd.is_none() {
            return;
        }

        let config = PlatformConfig {
            dbus_name: DBUS_NAME,
            display_name: DISPLAY_NAME,
            hwnd: hwnd.map(|hwnd| hwnd as *mut std::ffi::c_void),
        };

        match MediaControls::new(config) {
            Ok(mut controls) => {
                if let Err(error) = controls.attach(|event| {
                    dispatch_media_event(event);
                }) {
                    tracing::warn!(%error, "OS media controls could not attach an event handler");
                }
                self.controls = Some(controls);
                self.attached = true;
                tracing::info!("OS media controls attached");
            }
            Err(error) => {
                tracing::warn!(%error, "OS media controls are unavailable");
            }
        }
    }

    fn set_metadata(
        &mut self,
        title: String,
        album: Option<String>,
        cover_url: Option<String>,
        duration: Duration,
    ) {
        let key = (title.clone(), album.clone(), cover_url.clone(), duration);
        if self.last_metadata.as_ref() == Some(&key) {
            return;
        }
        self.apply_metadata(&title, album.as_deref(), cover_url.as_deref(), duration);
        self.last_metadata = Some(key);
    }

    fn apply_metadata(
        &mut self,
        title: &str,
        album: Option<&str>,
        cover_url: Option<&str>,
        duration: Duration,
    ) {
        let resolved_cover = cover_url.and_then(resolve_cover_url);
        if let Some(controls) = self.controls.as_mut() {
            let duration_opt = if duration.is_zero() {
                None
            } else {
                Some(duration)
            };
            let result = controls.set_metadata(MediaMetadata {
                title: Some(title),
                artist: Some("SENZO"),
                album,
                cover_url: resolved_cover.as_deref().or(cover_url),
                duration: duration_opt,
            });
            if let Err(error) = result {
                tracing::warn!(%error, "OS media metadata update failed");
            }
        }
    }

    fn set_playback(&mut self, playing: bool, position: Duration) {
        self.set_wake(playing);

        if self.last_playback == Some((playing, position)) {
            return;
        }
        if let Some(controls) = self.controls.as_mut() {
            let progress = Some(MediaPosition(position));
            let playback = if playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            };
            if let Err(error) = controls.set_playback(playback) {
                tracing::warn!(%error, "OS media playback update failed");
            }
        }
        self.last_playback = Some((playing, position));
    }

    fn clear(&mut self) {
        self.set_wake(false);
        self.last_metadata = None;
        self.last_playback = None;
        if let Some(controls) = self.controls.as_mut()
            && let Err(error) = controls.set_playback(MediaPlayback::Stopped)
        {
            tracing::warn!(%error, "OS media playback stop failed");
        }
    }

    fn set_wake(&mut self, awake: bool) {
        if awake == self.wake.is_some() {
            return;
        }
        if awake {
            match keepawake::Builder::default()
                .display(true)
                .idle(true)
                .reason("Playing video")
                .app_name(DISPLAY_NAME)
                .app_reverse_domain(WAKE_REVERSE_DOMAIN)
                .create()
            {
                Ok(handle) => self.wake = Some(handle),
                Err(error) => tracing::warn!(%error, "could not inhibit system sleep"),
            }
        } else {
            self.wake = None;
        }
    }
}

fn dispatch_media_event(event: MediaControlEvent) {
    match event {
        MediaControlEvent::Play => send_local_command("PLAYER_PLAY"),
        MediaControlEvent::Pause => send_local_command("PLAYER_PAUSE"),
        MediaControlEvent::Toggle => send_local_command("PLAYER_TOGGLE"),
        MediaControlEvent::Stop | MediaControlEvent::Quit => send_local_command("PLAYER_STOP"),
        MediaControlEvent::Next => send_local_command("PLAYER_NEXT"),
        MediaControlEvent::Previous => {}
        MediaControlEvent::Seek(direction) => {
            let delta = match direction {
                SeekDirection::Forward => 10,
                SeekDirection::Backward => -10,
            };
            send_local_command(&format!("PLAYER_SEEK_REL\t{delta}"));
        }
        MediaControlEvent::SeekBy(direction, amount) => {
            let delta = amount.as_secs() as i64;
            let delta = match direction {
                SeekDirection::Forward => delta,
                SeekDirection::Backward => -delta,
            };
            send_local_command(&format!("PLAYER_SEEK_REL\t{delta}"));
        }
        MediaControlEvent::SetPosition(MediaPosition(position)) => {
            // We don't know duration here; send absolute seconds as fraction request is
            // not possible. Use a relative strategy by seeking to absolute ms through
            // a dedicated command is not wired. Best-effort: ignore.
            let _ = position;
        }
        MediaControlEvent::SetVolume(_)
        | MediaControlEvent::OpenUri(_)
        | MediaControlEvent::Raise => {}
    }
}

fn secs_to_duration(secs: i64) -> Duration {
    Duration::from_secs(secs.max(0) as u64)
}

fn send_local_command(command: &str) {
    let command = command.to_owned();
    std::thread::spawn(move || {
        use std::io::Write;
        let Ok(mut stream) = std::net::TcpStream::connect("127.0.0.1:35985") else {
            return;
        };
        let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(500)));
        let payload = format!("SENZO-GPUI/1\n{command}\n");
        let _ = stream.write_all(payload.as_bytes());
        let _ = stream.flush();
    });
}

fn resolve_cover_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("file://") {
        return Some(trimmed.to_owned());
    }
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return None;
    }

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    use std::hash::{Hash, Hasher};
    trimmed.hash(&mut hasher);
    let hash = hasher.finish();

    let ext = cover_extension_from_url(trimmed);
    let cache_dir = std::env::temp_dir().join("senzo-gpui-media-covers");
    let _ = std::fs::create_dir_all(&cache_dir);
    let path: PathBuf = cache_dir.join(format!("{hash:016x}.{ext}"));
    if path.is_file() {
        return Some(path.to_string_lossy().into_owned());
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .user_agent("senzo-gpui/media-session")
        .build()
        .ok()?;
    let mut response = client.get(trimmed).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let ext = if content_type.contains("png") {
        "png"
    } else if content_type.contains("webp") {
        "webp"
    } else if content_type.contains("jpeg") || content_type.contains("jpg") {
        "jpg"
    } else {
        ext
    };
    let path: PathBuf = cache_dir.join(format!("{hash:016x}.{ext}"));
    if path.is_file() {
        return Some(path.to_string_lossy().into_owned());
    }

    let mut bytes = Vec::new();
    let mut buf = [0u8; 8192];
    let mut total = 0usize;
    const MAX_COVER_BYTES: usize = 2 * 1024 * 1024;
    loop {
        let n = response.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        total += n;
        if total > MAX_COVER_BYTES {
            return None;
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    if bytes.is_empty() {
        return None;
    }
    std::fs::write(&path, bytes).ok()?;
    Some(path.to_string_lossy().into_owned())
}

fn cover_extension_from_url(url: &str) -> &'static str {
    let lower = url.to_ascii_lowercase();
    if lower.contains(".png") {
        "png"
    } else if lower.contains(".webp") {
        "webp"
    } else {
        "jpg"
    }
}
