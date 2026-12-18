use discord_rich_presence::{DiscordIpc, DiscordIpcClient, activity};
use std::{
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

/// Discord application used for Rich Presence.
///
/// This must be a SENZO-owned application from the Discord Developer Portal.
/// The build sets `SENZO_DISCORD_APP_ID`; an unset value disables presence
/// instead of borrowing another application's identity.
const DISCORD_APP_ID: Option<&str> = option_env!("SENZO_DISCORD_APP_ID");

/// Uploaded Rich Presence asset key, or an external HTTPS image. The
/// fallback is intentionally SENZO-branded; the legacy logo asset was removed.
const SENZO_FALLBACK_IMAGE: &str = match option_env!("SENZO_DISCORD_FALLBACK_IMAGE") {
    Some(image) => image,
    None => DEFAULT_SENZO_FALLBACK_IMAGE,
};
const DEFAULT_SENZO_FALLBACK_IMAGE: &str = "https://raw.githubusercontent.com/Sensei002/senzo/development/app/ui/assets/images/senzo-logo.png";

fn fallback_image() -> &'static str {
    let configured = SENZO_FALLBACK_IMAGE.trim();
    if configured.is_empty() {
        DEFAULT_SENZO_FALLBACK_IMAGE
    } else {
        configured
    }
}

/// Discord's Rich Presence image proxy only renders external artwork whose URL
/// looks like an image file. Poster CDNs such as metahub serve the same image
/// from an extension-less path (`/poster/small/<id>/img`), which Discord drops
/// and then shows the application icon in place of the poster. Appending the
/// extension makes the URL resolve, and metahub answers with a JPEG instead of
/// the WebP variant it negotiates for the bare path.
fn discord_image_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Ok(mut url) = url::Url::parse(trimmed) else {
        return trimmed.to_owned();
    };
    if url.scheme() != "https" {
        return trimmed.to_owned();
    }
    let path = url.path().to_ascii_lowercase();
    const IMAGE_EXTENSIONS: [&str; 5] = [".png", ".jpg", ".jpeg", ".gif", ".webp"];
    if IMAGE_EXTENSIONS
        .iter()
        .any(|extension| path.ends_with(extension))
    {
        return url.to_string();
    }
    if url
        .host_str()
        .is_some_and(|host| host.eq_ignore_ascii_case("images.metahub.space"))
    {
        url.set_path(&format!("{}.jpg", url.path()));
        return url.to_string();
    }
    url.to_string()
}

const INITIAL_RETRY_DELAY: Duration = Duration::from_secs(2);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);

fn configured_app_id() -> Option<&'static str> {
    const FORBIDDEN_LEGACY_APP_ID: &str = "1452620752263319665";
    let app_id = DISCORD_APP_ID?.trim();
    if app_id.is_empty() || app_id == FORBIDDEN_LEGACY_APP_ID {
        None
    } else {
        Some(app_id)
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ActivityState {
    state: String,
    details: String,
    large_image: Option<String>,
    start_timestamp: Option<i64>,
    end_timestamp: Option<i64>,
}

enum DiscordCommand {
    Connect,
    Disconnect,
    SetPlaybackActivity(ActivityState),
    SetPageActivity(ActivityState),
    ClearPlaybackActivity,
    ClearPageActivity,
}

struct DiscordWorker {
    client: Option<DiscordIpcClient>,
    enabled: bool,
    playback_activity: Option<ActivityState>,
    page_activity: Option<ActivityState>,
    last_published: Option<ActivityState>,
    next_retry_at: Instant,
    retry_delay: Duration,
    failure_logged: bool,
    configuration_logged: bool,
}

impl DiscordWorker {
    fn new() -> Self {
        Self {
            client: None,
            enabled: false,
            playback_activity: None,
            page_activity: None,
            last_published: None,
            next_retry_at: Instant::now(),
            retry_delay: INITIAL_RETRY_DELAY,
            failure_logged: false,
            configuration_logged: false,
        }
    }

    fn handle(&mut self, command: DiscordCommand) {
        match command {
            DiscordCommand::Connect => {
                let was_enabled = self.enabled;
                self.enabled = true;
                self.failure_logged = false;
                if !was_enabled {
                    self.next_retry_at = Instant::now();
                }
                self.connect_if_due(!was_enabled);
            }
            DiscordCommand::Disconnect => self.disconnect(),
            DiscordCommand::SetPlaybackActivity(activity) => {
                self.playback_activity = Some(activity);
                self.publish_desired_activity();
            }
            DiscordCommand::SetPageActivity(activity) => {
                self.page_activity = Some(activity);
                self.publish_desired_activity();
            }
            DiscordCommand::ClearPlaybackActivity => {
                self.playback_activity = None;
                self.publish_desired_activity();
            }
            DiscordCommand::ClearPageActivity => {
                self.page_activity = None;
                self.publish_desired_activity();
            }
        }
    }

    fn desired_activity(&self) -> Option<ActivityState> {
        // Playback always wins over the page the user happens to be on. When
        // playback stops, the worker falls back to the last page activity
        // instead of leaving a stale movie on the profile.
        self.playback_activity
            .clone()
            .or_else(|| self.page_activity.clone())
    }

    fn publish_desired_activity(&mut self) {
        let Some(activity) = self.desired_activity() else {
            self.clear_published_activity();
            return;
        };
        if self.client.is_none() {
            // Page and playback changes are both reconnect opportunities. The
            // retry deadline prevents state bursts from hammering Discord IPC.
            self.connect_if_due(false);
            return;
        }
        if self.last_published.as_ref() == Some(&activity) {
            return;
        }
        self.publish_activity(&activity);
    }

    fn clear_published_activity(&mut self) {
        let Some(current_client) = self.client.as_mut() else {
            self.last_published = None;
            return;
        };
        if self.last_published.take().is_none() {
            return;
        }
        if let Err(error) = current_client.clear_activity() {
            tracing::error!(%error, "Discord RPC clear activity failed");
            self.last_published = None;
            self.mark_connection_lost();
        }
    }

    fn retry_wait(&self) -> Option<Duration> {
        (self.enabled && self.client.is_none())
            .then(|| self.next_retry_at.saturating_duration_since(Instant::now()))
    }

    fn connect_if_due(&mut self, force: bool) {
        if !self.enabled || self.client.is_some() {
            return;
        }
        if !force && Instant::now() < self.next_retry_at {
            return;
        }

        let Some(app_id) = configured_app_id() else {
            if !self.configuration_logged {
                self.configuration_logged = true;
                tracing::warn!(
                    "Discord Rich Presence is disabled: set SENZO_DISCORD_APP_ID to a SENZO-owned Discord application ID"
                );
            }
            self.enabled = false;
            return;
        };

        let mut next_client = DiscordIpcClient::new(app_id);
        match next_client.connect() {
            Ok(()) => {
                tracing::info!("Discord RPC connected successfully");
                self.client = Some(next_client);
                self.retry_delay = INITIAL_RETRY_DELAY;
                self.next_retry_at = Instant::now();
                self.failure_logged = false;
                self.last_published = None;
                self.publish_desired_activity();
            }
            Err(error) => {
                let retry_delay = self.schedule_retry();
                if !self.failure_logged {
                    self.failure_logged = true;
                    tracing::warn!(
                        %error,
                        retry_in_seconds = retry_delay.as_secs(),
                        "Discord RPC connection unavailable; retry scheduled"
                    );
                } else {
                    tracing::debug!(
                        %error,
                        retry_in_seconds = retry_delay.as_secs(),
                        "Discord RPC connection still unavailable"
                    );
                }
            }
        }
    }

    fn publish_activity(&mut self, activity_state: &ActivityState) {
        let Some(current_client) = self.client.as_mut() else {
            return;
        };

        let mut payload = activity::Activity::new()
            .activity_type(activity::ActivityType::Watching)
            .name("SENZO");
        if !activity_state.state.is_empty() {
            payload = payload.state(&activity_state.state);
        }
        if !activity_state.details.is_empty() {
            payload = payload.details(&activity_state.details);
        }
        let artwork = activity_state
            .large_image
            .as_deref()
            .map(discord_image_url)
            .filter(|image| !image.is_empty())
            .unwrap_or_else(|| fallback_image().to_owned());
        payload = payload.assets(
            activity::Assets::new()
                .large_image(artwork)
                .large_text("SENZO"),
        );

        let timestamps = match (activity_state.start_timestamp, activity_state.end_timestamp) {
            (Some(start), Some(end)) => Some(activity::Timestamps::new().start(start).end(end)),
            (Some(start), None) => Some(activity::Timestamps::new().start(start)),
            (None, Some(end)) => Some(activity::Timestamps::new().end(end)),
            (None, None) => None,
        };
        if let Some(timestamps) = timestamps {
            payload = payload.timestamps(timestamps);
        }

        match current_client.set_activity(payload) {
            Ok(()) => self.last_published = Some(activity_state.clone()),
            Err(error) => {
                tracing::error!(%error, "Discord RPC set activity failed");
                self.mark_connection_lost();
            }
        }
    }

    fn mark_connection_lost(&mut self) {
        self.client = None;
        self.last_published = None;
        self.schedule_retry();
    }

    fn schedule_retry(&mut self) -> Duration {
        let delay = self.retry_delay;
        self.next_retry_at = Instant::now() + delay;
        self.retry_delay = self.retry_delay.saturating_mul(2).min(MAX_RETRY_DELAY);
        delay
    }

    fn disconnect(&mut self) {
        self.enabled = false;
        self.playback_activity = None;
        self.last_published = None;
        self.retry_delay = INITIAL_RETRY_DELAY;
        self.next_retry_at = Instant::now();
        if let Some(mut current_client) = self.client.take() {
            tracing::info!("Discord RPC disconnecting");
            let _ = current_client.clear_activity();
            if let Err(error) = current_client.close() {
                tracing::error!(%error, "Discord RPC disconnect failed");
            }
        }
    }
}

pub struct DiscordRpc {
    commands: Sender<DiscordCommand>,
}

impl Default for DiscordRpc {
    fn default() -> Self {
        Self::new()
    }
}

impl DiscordRpc {
    pub fn new() -> Self {
        let (commands, receiver) = mpsc::channel();

        std::thread::spawn(move || {
            let mut worker = DiscordWorker::new();
            loop {
                let command = match worker.retry_wait() {
                    Some(wait) => match receiver.recv_timeout(wait) {
                        Ok(command) => Some(command),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => break,
                    },
                    None => match receiver.recv() {
                        Ok(command) => Some(command),
                        Err(_) => break,
                    },
                };
                if let Some(command) = command {
                    worker.handle(command);
                }
                worker.connect_if_due(false);
            }
            worker.disconnect();
        });

        Self { commands }
    }

    pub fn connect(&self) -> Result<(), String> {
        self.send(DiscordCommand::Connect)
    }

    pub fn disconnect(&self) -> Result<(), String> {
        self.send(DiscordCommand::Disconnect)
    }

    pub fn set_playback_activity(
        &self,
        state: &str,
        details: &str,
        large_image: Option<&str>,
        start_timestamp: Option<i64>,
        end_timestamp: Option<i64>,
    ) -> Result<(), String> {
        self.send(DiscordCommand::SetPlaybackActivity(ActivityState {
            state: state.to_string(),
            details: details.to_string(),
            large_image: large_image.map(ToString::to_string),
            start_timestamp,
            end_timestamp,
        }))
    }

    pub fn set_page_activity(
        &self,
        state: &str,
        details: &str,
        large_image: Option<&str>,
    ) -> Result<(), String> {
        self.send(DiscordCommand::SetPageActivity(ActivityState {
            state: state.to_string(),
            details: details.to_string(),
            large_image: large_image.map(ToString::to_string),
            start_timestamp: None,
            end_timestamp: None,
        }))
    }

    pub fn clear_playback_activity(&self) -> Result<(), String> {
        self.send(DiscordCommand::ClearPlaybackActivity)
    }

    pub fn clear_page_activity(&self) -> Result<(), String> {
        self.send(DiscordCommand::ClearPageActivity)
    }

    fn send(&self, command: DiscordCommand) -> Result<(), String> {
        self.commands
            .send(command)
            .map_err(|e| format!("Failed to send Discord command: {e}"))
    }
}

impl Drop for DiscordRpc {
    fn drop(&mut self) {
        let _ = self.commands.send(DiscordCommand::Disconnect);
    }
}

#[cfg(test)]
mod tests {
    use super::discord_image_url;

    #[test]
    fn metahub_posters_get_an_image_extension_for_discord() {
        assert_eq!(
            discord_image_url("https://images.metahub.space/poster/small/tt2056785/img"),
            "https://images.metahub.space/poster/small/tt2056785/img.jpg"
        );
        assert_eq!(
            discord_image_url("https://images.metahub.space/poster/medium/tt2056785/img"),
            "https://images.metahub.space/poster/medium/tt2056785/img.jpg"
        );
    }

    #[test]
    fn artwork_urls_that_already_look_like_images_are_kept() {
        let amazon = "https://m.media-amazon.com/images/M/abc@._V1_SX300.jpg";
        assert_eq!(discord_image_url(amazon), amazon);
        let png = "https://example.com/poster.png?size=large";
        assert_eq!(discord_image_url(png), png);
        let webp = "https://cdn.example.com/art.webp";
        assert_eq!(discord_image_url(webp), webp);
    }

    #[test]
    fn empty_and_non_https_artwork_is_not_rewritten() {
        assert_eq!(discord_image_url(""), "");
        assert_eq!(discord_image_url("   "), "");
        let http = "http://images.metahub.space/poster/small/tt2056785/img";
        assert_eq!(discord_image_url(http), http);
    }
}
