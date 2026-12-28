use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use credential_store::{CredentialError, CredentialRef, CredentialStore, SecretKind, SecretValue};
use futures::StreamExt;
use reqwest::{
    Client, Response, StatusCode,
    header::{CONTENT_RANGE, LOCATION, RANGE},
    redirect::Policy,
};
use serde::{Deserialize, Serialize};
use tokio::{
    io::AsyncWriteExt,
    sync::{Mutex, Semaphore, watch},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

use crate::direct_sources::net::{is_blocked_host, is_blocked_ip};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DownloadState {
    Queued,
    Resolving,
    Downloading,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadState {
    fn as_db(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Resolving => "resolving",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DownloadSourceKind {
    DirectHttp,
    EmbeddedServer,
}

impl DownloadSourceKind {
    fn as_db(self) -> &'static str {
        match self {
            Self::DirectHttp => "direct-http",
            Self::EmbeddedServer => "embedded-server",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DownloadSource {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub kind: DownloadSourceKind,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DownloadJob {
    pub id: String,
    pub profile_id: String,
    pub title: String,
    pub filename: String,
    pub destination: PathBuf,
    pub state: DownloadState,
    pub source_kind: DownloadSourceKind,
    pub credential_ref: CredentialRef,
    pub bytes_downloaded: u64,
    pub bytes_total: Option<u64>,
    pub error_code: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug)]
pub struct DownloadProgress {
    pub job_id: String,
    pub state: DownloadState,
    pub bytes_downloaded: u64,
    pub bytes_total: Option<u64>,
    pub bytes_per_second: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum DownloadError {
    #[error("download source is invalid")]
    InvalidSource,
    #[error("download destination is invalid")]
    InvalidDestination,
    #[error("credential vault operation failed: {0}")]
    Credential(#[from] CredentialError),
    #[error("download database operation failed")]
    Database,
    #[error("download network operation failed")]
    Network,
    #[error("server does not support safe download resumption")]
    RangeUnsupported,
    #[error("download filesystem operation failed")]
    Filesystem,
    #[error("download job does not exist")]
    Missing,
}

struct ActiveDownload {
    cancellation: CancellationToken,
    task: JoinHandle<()>,
}

#[derive(Clone)]
pub struct DownloadManager {
    credentials: Arc<dyn CredentialStore>,
    client: Client,
    permits: Arc<Semaphore>,
    active: Arc<Mutex<HashMap<String, ActiveDownload>>>,
    progress: watch::Sender<Option<DownloadProgress>>,
    bandwidth_limit: Arc<AtomicU64>,
    bandwidth_gate: Arc<Mutex<std::time::Instant>>,
}

pub async fn list_jobs(profile_id: &str) -> Result<Vec<DownloadJob>, DownloadError> {
    let conn = senzo_storage::db::get_conn()
        .await
        .map_err(|_| DownloadError::Database)?;
    let mut rows = conn
        .query(
            "SELECT id, profile_id, title, filename, destination, state, source_kind,
                    credential_ref, bytes_downloaded, bytes_total, error_code, created_at, updated_at
             FROM download_jobs WHERE profile_id = ? ORDER BY created_at DESC",
            [profile_id],
        )
        .await
        .map_err(|_| DownloadError::Database)?;
    let mut jobs = Vec::new();
    while let Some(row) = rows.next().await.map_err(|_| DownloadError::Database)? {
        jobs.push(job_from_row(&row)?);
    }
    Ok(jobs)
}

pub async fn job(job_id: &str) -> Result<DownloadJob, DownloadError> {
    load_job(job_id).await
}

impl DownloadManager {
    pub fn new(credentials: Arc<dyn CredentialStore>, concurrency: usize) -> Self {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .no_proxy()
            .redirect(Policy::none())
            .user_agent("SENZO/1")
            .build()
            .unwrap_or_default();
        let (progress, _) = watch::channel(None);
        Self {
            credentials,
            client,
            permits: Arc::new(Semaphore::new(concurrency.max(1))),
            active: Arc::new(Mutex::new(HashMap::new())),
            progress,
            bandwidth_limit: Arc::new(AtomicU64::new(0)),
            bandwidth_gate: Arc::new(Mutex::new(std::time::Instant::now())),
        }
    }

    pub fn set_bandwidth_limit(&self, bytes_per_second: Option<u64>) {
        self.bandwidth_limit
            .store(bytes_per_second.unwrap_or_default(), Ordering::Release);
    }

    pub fn subscribe(&self) -> watch::Receiver<Option<DownloadProgress>> {
        self.progress.subscribe()
    }

    pub async fn resume_profile(&self, profile_id: &str) -> Result<(), DownloadError> {
        for mut job in list_jobs(profile_id).await? {
            if should_resume_on_startup(job.state) {
                job.state = DownloadState::Queued;
                update_state(&job.id, DownloadState::Queued, None).await?;
                self.start(job).await;
            }
        }
        Ok(())
    }

    pub async fn pause_profile(&self, profile_id: &str) -> Result<(), DownloadError> {
        for job in list_jobs(profile_id).await? {
            if matches!(
                job.state,
                DownloadState::Queued | DownloadState::Resolving | DownloadState::Downloading
            ) {
                self.pause(&job.id).await?;
            }
        }
        Ok(())
    }

    pub async fn enqueue(
        &self,
        profile_id: &str,
        title: &str,
        suggested_filename: &str,
        destination_dir: &Path,
        source: DownloadSource,
    ) -> Result<DownloadJob, DownloadError> {
        validate_download_url(&source.url).await?;
        if source.headers.len() > 24
            || source
                .headers
                .iter()
                .any(|(name, value)| !valid_download_header(name, value))
        {
            return Err(DownloadError::InvalidSource);
        }
        if !destination_dir.is_absolute() {
            return Err(DownloadError::InvalidDestination);
        }
        tokio::fs::create_dir_all(destination_dir)
            .await
            .map_err(|_| DownloadError::Filesystem)?;
        let filename = sanitize_filename(suggested_filename);
        let destination = collision_safe_path(destination_dir, &filename).await;
        let id = uuid::Uuid::new_v4().to_string();
        let credential_ref = CredentialRef::new(format!("download-source/{id}"))?;
        let source_json = serde_json::to_vec(&source).map_err(|_| DownloadError::InvalidSource)?;
        self.credentials
            .put(
                &credential_ref,
                SecretKind::DownloadSource,
                SecretValue::new(source_json),
            )
            .await?;
        let now = chrono::Utc::now().timestamp();
        let job = DownloadJob {
            id,
            profile_id: profile_id.to_owned(),
            title: title.trim().chars().take(240).collect(),
            filename,
            destination,
            state: DownloadState::Queued,
            source_kind: source.kind,
            credential_ref,
            bytes_downloaded: 0,
            bytes_total: None,
            error_code: None,
            created_at: now,
            updated_at: now,
        };
        if let Err(error) = persist_new_job(&job).await {
            let _ = self.credentials.delete(&job.credential_ref).await;
            return Err(error);
        }
        self.start(job.clone()).await;
        Ok(job)
    }

    pub async fn pause(&self, job_id: &str) -> Result<(), DownloadError> {
        if let Some(active) = self.active.lock().await.remove(job_id) {
            active.cancellation.cancel();
            let _ = active.task.await;
        }
        update_state(job_id, DownloadState::Paused, None).await
    }

    pub async fn resume(&self, job_id: &str) -> Result<(), DownloadError> {
        let mut job = load_job(job_id).await?;
        if job.state == DownloadState::Completed {
            return Ok(());
        }
        job.state = DownloadState::Queued;
        update_state(job_id, DownloadState::Queued, None).await?;
        self.start(job).await;
        Ok(())
    }

    pub async fn cancel(&self, job_id: &str) -> Result<(), DownloadError> {
        if let Some(active) = self.active.lock().await.remove(job_id) {
            active.cancellation.cancel();
            let _ = active.task.await;
        }
        update_state(job_id, DownloadState::Cancelled, None).await
    }

    /// Remove a finished, failed or cancelled job completely: the queue entry,
    /// its stored source credential and any partial or complete payload on
    /// disk. Cancelling only flipped the state, so the Delete button used to
    /// leave a cancelled card (and its file) behind forever. The row goes first
    /// so a file that cannot be unlinked never leaves a ghost entry in the UI.
    pub async fn delete(&self, job_id: &str) -> Result<(), DownloadError> {
        let job = load_job(job_id).await?;
        if let Some(active) = self.active.lock().await.remove(job_id) {
            active.cancellation.cancel();
            let _ = active.task.await;
        }
        let conn = senzo_storage::db::get_conn()
            .await
            .map_err(|_| DownloadError::Database)?;
        conn.execute("DELETE FROM download_jobs WHERE id = ?", [job_id])
            .await
            .map_err(|_| DownloadError::Database)?;
        let _ = self.credentials.delete(&job.credential_ref).await;
        let _ = tokio::fs::remove_file(part_path(&job.destination)).await;
        let _ = tokio::fs::remove_file(&job.destination).await;
        Ok(())
    }

    async fn start(&self, job: DownloadJob) {
        if self.active.lock().await.contains_key(&job.id) {
            return;
        }
        let cancellation = CancellationToken::new();
        let task_cancellation = cancellation.clone();
        let manager = self.clone();
        let job_id = job.id.clone();
        let task = tokio::spawn(async move {
            let result = manager.run_job(&job, task_cancellation.clone()).await;
            if task_cancellation.is_cancelled() {
                return;
            }
            if let Err(error) = result {
                let code = error_code(&error);
                let _ = update_state(&job.id, DownloadState::Failed, Some(code)).await;
                let _ = manager.progress.send(Some(DownloadProgress {
                    job_id: job.id.clone(),
                    state: DownloadState::Failed,
                    bytes_downloaded: job.bytes_downloaded,
                    bytes_total: job.bytes_total,
                    bytes_per_second: 0,
                }));
            }
            manager.active.lock().await.remove(&job.id);
        });
        self.active
            .lock()
            .await
            .insert(job_id, ActiveDownload { cancellation, task });
    }

    async fn run_job(
        &self,
        job: &DownloadJob,
        cancellation: CancellationToken,
    ) -> Result<(), DownloadError> {
        let _permit = tokio::select! {
            _ = cancellation.cancelled() => return Ok(()),
            permit = self.permits.acquire() => permit.map_err(|_| DownloadError::Network)?,
        };
        update_state(&job.id, DownloadState::Resolving, None).await?;
        let secret = self.credentials.get(&job.credential_ref).await?;
        let source: DownloadSource =
            serde_json::from_slice(secret.expose()).map_err(|_| DownloadError::InvalidSource)?;
        if source.headers.len() > 24
            || source
                .headers
                .iter()
                .any(|(name, value)| !valid_download_header(name, value))
        {
            return Err(DownloadError::InvalidSource);
        }
        let part_path = part_path(&job.destination);
        let mut resume_from = tokio::fs::metadata(&part_path)
            .await
            .map(|metadata| metadata.len())
            .unwrap_or_default();

        // Recover the narrow crash window after the partial file was renamed
        // but before the Completed state reached SQLite.
        if resume_from == 0 {
            if let Ok(metadata) = tokio::fs::metadata(&job.destination).await {
                let size = metadata.len();
                if destination_matches_job(size, job.bytes_downloaded, job.bytes_total) {
                    update_progress(&job.id, DownloadState::Completed, size, Some(size)).await?;
                    let _ = self.credentials.delete(&job.credential_ref).await;
                    let _ = self.progress.send(Some(DownloadProgress {
                        job_id: job.id.clone(),
                        state: DownloadState::Completed,
                        bytes_downloaded: size,
                        bytes_total: Some(size),
                        bytes_per_second: 0,
                    }));
                    return Ok(());
                }
            }
        }

        let mut response = match self
            .send_request(&source, resume_from, &cancellation)
            .await?
        {
            Some(response) => response,
            None => return Ok(()),
        };
        if resume_from > 0
            && (response.status() != StatusCode::PARTIAL_CONTENT
                || !partial_response_starts_at(&response, resume_from))
        {
            // Some hosts do not support Range, or return a stale range. Start
            // cleanly rather than append a full response to a partial file.
            drop(response);
            if tokio::fs::try_exists(&part_path).await.unwrap_or(false) {
                tokio::fs::remove_file(&part_path)
                    .await
                    .map_err(|_| DownloadError::Filesystem)?;
            }
            resume_from = 0;
            response = match self.send_request(&source, 0, &cancellation).await? {
                Some(response) => response,
                None => return Ok(()),
            };
        }
        if !response.status().is_success() {
            return Err(DownloadError::Network);
        }
        if resume_from > 0 && response.status() != StatusCode::PARTIAL_CONTENT {
            return Err(DownloadError::RangeUnsupported);
        }
        let bytes_total = response
            .content_length()
            .map(|remaining| remaining.saturating_add(resume_from));
        update_progress(
            &job.id,
            DownloadState::Downloading,
            resume_from,
            bytes_total,
        )
        .await?;
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&part_path)
            .await
            .map_err(|_| DownloadError::Filesystem)?;
        let mut downloaded = resume_from;
        let mut rate_window_started = std::time::Instant::now();
        let mut rate_window_bytes = 0_u64;
        let mut bytes_per_second = 0_u64;
        let mut stream = response.bytes_stream();
        loop {
            let next_chunk = tokio::select! {
                _ = cancellation.cancelled() => {
                    file.flush().await.map_err(|_| DownloadError::Filesystem)?;
                    return Ok(());
                }
                result = tokio::time::timeout(Duration::from_secs(45), stream.next()) => {
                    result.map_err(|_| DownloadError::Network)?
                }
            };
            let Some(chunk) = next_chunk else { break };
            let chunk = chunk.map_err(|_| DownloadError::Network)?;
            if !self.throttle(chunk.len() as u64, &cancellation).await {
                file.flush().await.map_err(|_| DownloadError::Filesystem)?;
                return Ok(());
            }
            file.write_all(&chunk)
                .await
                .map_err(|_| DownloadError::Filesystem)?;
            let chunk_bytes = chunk.len() as u64;
            downloaded = downloaded.saturating_add(chunk_bytes);
            rate_window_bytes = rate_window_bytes.saturating_add(chunk_bytes);
            let rate_elapsed = rate_window_started.elapsed();
            if rate_elapsed >= Duration::from_millis(500) {
                bytes_per_second = (rate_window_bytes as f64 / rate_elapsed.as_secs_f64()) as u64;
                rate_window_started = std::time::Instant::now();
                rate_window_bytes = 0;
            }
            update_progress(&job.id, DownloadState::Downloading, downloaded, bytes_total).await?;
            let _ = self.progress.send(Some(DownloadProgress {
                job_id: job.id.clone(),
                state: DownloadState::Downloading,
                bytes_downloaded: downloaded,
                bytes_total,
                bytes_per_second,
            }));
        }
        if cancellation.is_cancelled() {
            file.flush().await.map_err(|_| DownloadError::Filesystem)?;
            return Ok(());
        }
        file.flush().await.map_err(|_| DownloadError::Filesystem)?;
        drop(file);
        tokio::fs::rename(&part_path, &job.destination)
            .await
            .map_err(|_| DownloadError::Filesystem)?;
        update_progress(&job.id, DownloadState::Completed, downloaded, bytes_total).await?;
        let _ = self.credentials.delete(&job.credential_ref).await;
        let _ = self.progress.send(Some(DownloadProgress {
            job_id: job.id.clone(),
            state: DownloadState::Completed,
            bytes_downloaded: downloaded,
            bytes_total,
            bytes_per_second: 0,
        }));
        Ok(())
    }

    async fn send_request(
        &self,
        source: &DownloadSource,
        resume_from: u64,
        cancellation: &CancellationToken,
    ) -> Result<Option<Response>, DownloadError> {
        let mut url = validate_download_url(&source.url).await?;
        let original_origin = url.origin();
        for _ in 0..=4 {
            let mut request = self.client.get(url.clone());
            // Authorization/cookie headers may be sent to the provider origin,
            // but must never follow a redirect to an unrelated CDN or host.
            if url.origin() == original_origin {
                for (name, value) in &source.headers {
                    request = request.header(name, value);
                }
            }
            if resume_from > 0 {
                request = request.header(RANGE, format!("bytes={resume_from}-"));
            }
            let response = tokio::select! {
                _ = cancellation.cancelled() => return Ok(None),
                result = tokio::time::timeout(Duration::from_secs(45), request.send()) => {
                    result.map_err(|_| DownloadError::Network)?.map_err(|_| DownloadError::Network)?
                }
            };
            if response.status().is_redirection() {
                let location = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or(DownloadError::InvalidSource)?;
                let next = url
                    .join(location)
                    .map_err(|_| DownloadError::InvalidSource)?;
                url = validate_download_url(next.as_str()).await?;
                continue;
            }
            return Ok(Some(response));
        }
        Err(DownloadError::InvalidSource)
    }

    async fn throttle(&self, bytes: u64, cancellation: &CancellationToken) -> bool {
        let limit = self.bandwidth_limit.load(Ordering::Acquire);
        if limit == 0 || bytes == 0 {
            return !cancellation.is_cancelled();
        }
        let duration = Duration::from_secs_f64(bytes as f64 / limit as f64);
        let sleep_until = {
            let mut next = self.bandwidth_gate.lock().await;
            let now = std::time::Instant::now();
            let start = (*next).max(now);
            *next = start + duration;
            start
        };
        tokio::select! {
            _ = cancellation.cancelled() => false,
            _ = tokio::time::sleep_until(tokio::time::Instant::from_std(sleep_until)) => true,
        }
    }
}

fn should_resume_on_startup(state: DownloadState) -> bool {
    matches!(
        state,
        DownloadState::Queued | DownloadState::Resolving | DownloadState::Downloading
    )
}

fn destination_matches_job(size: u64, downloaded: u64, total: Option<u64>) -> bool {
    size > 0 && size == downloaded && total.is_none_or(|expected| expected == size)
}

fn valid_download_header(name: &str, value: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && value.len() <= 4096
        && !value.chars().any(char::is_control)
}

async fn validate_download_url(raw: &str) -> Result<url::Url, DownloadError> {
    let url = url::Url::parse(raw).map_err(|_| DownloadError::InvalidSource)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port() == Some(0)
        || is_blocked_host(&url)
    {
        return Err(DownloadError::InvalidSource);
    }
    let host = url.host_str().ok_or(DownloadError::InvalidSource)?;
    let port = url
        .port_or_known_default()
        .ok_or(DownloadError::InvalidSource)?;
    let addresses = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| DownloadError::Network)?;
    let mut found = false;
    for address in addresses {
        found = true;
        if is_blocked_ip(address.ip()) {
            return Err(DownloadError::InvalidSource);
        }
    }
    if !found {
        return Err(DownloadError::Network);
    }
    Ok(url)
}

fn content_range_starts_at(value: &str, expected: u64) -> bool {
    value
        .strip_prefix("bytes ")
        .and_then(|value| value.split_once('-'))
        .and_then(|(start, _)| start.parse::<u64>().ok())
        == Some(expected)
}

fn partial_response_starts_at(response: &Response, expected: u64) -> bool {
    response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| content_range_starts_at(value, expected))
}

async fn persist_new_job(job: &DownloadJob) -> Result<(), DownloadError> {
    let conn = senzo_storage::db::get_conn()
        .await
        .map_err(|_| DownloadError::Database)?;
    conn.execute(
        "INSERT INTO download_jobs(
            id, profile_id, title, filename, destination, state, source_kind,
            credential_ref, bytes_downloaded, bytes_total, created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        (
            job.id.as_str(),
            job.profile_id.as_str(),
            job.title.as_str(),
            job.filename.as_str(),
            job.destination.to_string_lossy().as_ref(),
            job.state.as_db(),
            job.source_kind.as_db(),
            job.credential_ref.expose_id(),
            job.bytes_downloaded as i64,
            job.bytes_total.map(|value| value as i64),
            job.created_at,
            job.updated_at,
        ),
    )
    .await
    .map_err(|_| DownloadError::Database)?;
    Ok(())
}

async fn load_job(job_id: &str) -> Result<DownloadJob, DownloadError> {
    let conn = senzo_storage::db::get_conn()
        .await
        .map_err(|_| DownloadError::Database)?;
    let mut rows = conn
        .query(
            "SELECT id, profile_id, title, filename, destination, state, source_kind,
                    credential_ref, bytes_downloaded, bytes_total, error_code, created_at, updated_at
             FROM download_jobs WHERE id = ?",
            [job_id],
        )
        .await
        .map_err(|_| DownloadError::Database)?;
    let row = rows
        .next()
        .await
        .map_err(|_| DownloadError::Database)?
        .ok_or(DownloadError::Missing)?;
    job_from_row(&row)
}

fn job_from_row(row: &turso::Row) -> Result<DownloadJob, DownloadError> {
    Ok(DownloadJob {
        id: row.get(0).map_err(|_| DownloadError::Database)?,
        profile_id: row.get(1).map_err(|_| DownloadError::Database)?,
        title: row.get(2).map_err(|_| DownloadError::Database)?,
        filename: row.get(3).map_err(|_| DownloadError::Database)?,
        destination: PathBuf::from(row.get::<String>(4).map_err(|_| DownloadError::Database)?),
        state: parse_state(&row.get::<String>(5).map_err(|_| DownloadError::Database)?),
        source_kind: parse_source_kind(&row.get::<String>(6).map_err(|_| DownloadError::Database)?),
        credential_ref: CredentialRef::new(
            row.get::<String>(7).map_err(|_| DownloadError::Database)?,
        )?,
        bytes_downloaded: row
            .get::<i64>(8)
            .map_err(|_| DownloadError::Database)?
            .max(0) as u64,
        bytes_total: row
            .get::<Option<i64>>(9)
            .map_err(|_| DownloadError::Database)?
            .map(|value| value.max(0) as u64),
        error_code: row.get(10).map_err(|_| DownloadError::Database)?,
        created_at: row.get(11).map_err(|_| DownloadError::Database)?,
        updated_at: row.get(12).map_err(|_| DownloadError::Database)?,
    })
}

async fn update_state(
    job_id: &str,
    state: DownloadState,
    error_code: Option<&str>,
) -> Result<(), DownloadError> {
    let conn = senzo_storage::db::get_conn()
        .await
        .map_err(|_| DownloadError::Database)?;
    conn.execute(
        "UPDATE download_jobs SET state = ?, error_code = ?, updated_at = ? WHERE id = ?",
        (
            state.as_db(),
            error_code,
            chrono::Utc::now().timestamp(),
            job_id,
        ),
    )
    .await
    .map_err(|_| DownloadError::Database)?;
    Ok(())
}

async fn update_progress(
    job_id: &str,
    state: DownloadState,
    downloaded: u64,
    total: Option<u64>,
) -> Result<(), DownloadError> {
    let conn = senzo_storage::db::get_conn()
        .await
        .map_err(|_| DownloadError::Database)?;
    let completed_at = (state == DownloadState::Completed).then(|| chrono::Utc::now().timestamp());
    conn.execute(
        "UPDATE download_jobs
         SET state = ?, bytes_downloaded = ?, bytes_total = ?, error_code = NULL,
             updated_at = ?, completed_at = ? WHERE id = ?",
        (
            state.as_db(),
            downloaded as i64,
            total.map(|value| value as i64),
            chrono::Utc::now().timestamp(),
            completed_at,
            job_id,
        ),
    )
    .await
    .map_err(|_| DownloadError::Database)?;
    Ok(())
}

fn parse_state(value: &str) -> DownloadState {
    match value {
        "resolving" => DownloadState::Resolving,
        "downloading" => DownloadState::Downloading,
        "paused" => DownloadState::Paused,
        "completed" => DownloadState::Completed,
        "failed" => DownloadState::Failed,
        "cancelled" => DownloadState::Cancelled,
        _ => DownloadState::Queued,
    }
}

fn parse_source_kind(value: &str) -> DownloadSourceKind {
    match value {
        "embedded-server" => DownloadSourceKind::EmbeddedServer,
        _ => DownloadSourceKind::DirectHttp,
    }
}

fn sanitize_filename(value: &str) -> String {
    let sanitized = value
        .trim()
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
                )
            {
                '_'
            } else {
                character
            }
        })
        .take(180)
        .collect::<String>()
        .trim_matches([' ', '.'])
        .to_owned();
    if sanitized.is_empty() {
        "video.mp4".to_owned()
    } else {
        sanitized
    }
}

async fn collision_safe_path(directory: &Path, filename: &str) -> PathBuf {
    let path = directory.join(filename);
    if !tokio::fs::try_exists(&path).await.unwrap_or(true) {
        return path;
    }
    let name = Path::new(filename)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("video");
    let extension = Path::new(filename)
        .extension()
        .and_then(|value| value.to_str());
    for suffix in 2..=10_000 {
        let candidate = match extension {
            Some(extension) => directory.join(format!("{name} ({suffix}).{extension}")),
            None => directory.join(format!("{name} ({suffix})")),
        };
        if !tokio::fs::try_exists(&candidate).await.unwrap_or(true) {
            return candidate;
        }
    }
    directory.join(format!("{}-{filename}", uuid::Uuid::new_v4()))
}

fn part_path(destination: &Path) -> PathBuf {
    let mut name = destination
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("video")
        .to_owned();
    name.push_str(".part");
    destination.with_file_name(name)
}

fn error_code(error: &DownloadError) -> &'static str {
    match error {
        DownloadError::InvalidSource => "invalid-source",
        DownloadError::InvalidDestination => "invalid-destination",
        DownloadError::Credential(_) => "credential-unavailable",
        DownloadError::Database => "database",
        DownloadError::Network => "network",
        DownloadError::RangeUnsupported => "range-unsupported",
        DownloadError::Filesystem => "filesystem",
        DownloadError::Missing => "missing",
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filenames_are_sanitized_without_losing_extensions() {
        assert_eq!(sanitize_filename("A/B: Episode?.mkv"), "A_B_ Episode_.mkv");
        assert_eq!(sanitize_filename("..."), "video.mp4");
    }

    #[test]
    fn part_files_are_adjacent_to_the_destination() {
        assert_eq!(
            part_path(Path::new("C:/Media/Movie.mkv")),
            PathBuf::from("C:/Media/Movie.mkv.part")
        );
    }

    #[test]
    fn restart_resumes_only_nonterminal_download_states() {
        for state in [
            DownloadState::Queued,
            DownloadState::Resolving,
            DownloadState::Downloading,
        ] {
            assert!(
                should_resume_on_startup(state),
                "{state:?} should resume after restart"
            );
        }
        for state in [
            DownloadState::Paused,
            DownloadState::Completed,
            DownloadState::Failed,
            DownloadState::Cancelled,
        ] {
            assert!(
                !should_resume_on_startup(state),
                "{state:?} is not auto-resumed"
            );
        }
    }

    #[test]
    fn completed_destination_is_recovered_only_when_saved_size_matches() {
        assert!(destination_matches_job(2048, 2048, Some(2048)));
        assert!(destination_matches_job(2048, 2048, None));
        assert!(!destination_matches_job(2048, 1024, Some(2048)));
        assert!(!destination_matches_job(2048, 2048, Some(4096)));
        assert!(!destination_matches_job(0, 0, None));
    }

    #[test]
    fn content_range_must_start_at_the_existing_partial_length() {
        assert!(content_range_starts_at("bytes 1024-2047/4096", 1024));
        assert!(!content_range_starts_at("bytes 0-2047/4096", 1024));
        assert!(!content_range_starts_at("bytes */4096", 1024));
    }

    #[test]
    fn source_headers_reject_control_characters_and_oversized_values() {
        assert!(valid_download_header("Authorization", "Bearer token"));
        assert!(!valid_download_header("Bad\\nName", "value"));
        assert!(!valid_download_header("X-Token", "bad\\r\\nvalue"));
        assert!(!valid_download_header("X-Token", &"x".repeat(4097)));
    }

    #[tokio::test]
    async fn rejects_local_download_targets_before_network_access() {
        assert!(
            validate_download_url("http://127.0.0.1/file.mp4")
                .await
                .is_err()
        );
        assert!(
            validate_download_url("http://localhost/file.mp4")
                .await
                .is_err()
        );
        assert!(
            validate_download_url("file:///tmp/movie.mp4")
                .await
                .is_err()
        );
    }
}
