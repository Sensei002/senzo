//! SENZO accounts, sessions and cloud state.
//!
//! Authentication and account data live in the SENZO Supabase project. The
//! Stremio account API is deliberately not used here: Stremio remains only a
//! source of add-on manifests and add-on resources.

use std::{
    sync::{
        LazyLock, Mutex, OnceLock, RwLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use chrono::{DateTime, Utc};
use credential_store::{CredentialRef, CredentialStore, SecretKind, SecretValue};
use serde::{Deserialize, Serialize};
use slint::ComponentHandle;
use stremio_core::{
    runtime::Env,
    types::{addon::Descriptor, library::LibraryBucket, profile::Profile},
};
use tokio::sync::Notify;

use crate::{AppModel, MainWindow, config::AppConfig};
use core_env::DesktopEnv;

const SESSION_KEY: &str = "senzo-session";
const AUTH_TIMEOUT: Duration = Duration::from_secs(18);
const SYNC_INTERVAL: Duration = Duration::from_secs(20);
const SYNC_DEBOUNCE: Duration = Duration::from_millis(650);

fn supabase_url() -> &'static str {
    option_env!("SENZO_SUPABASE_URL").unwrap_or("").trim()
}

fn supabase_anon_key() -> &'static str {
    option_env!("SENZO_SUPABASE_ANON_KEY").unwrap_or("").trim()
}

pub fn web_url() -> &'static str {
    option_env!("SENZO_WEB_URL")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("https://senzo-zeta.vercel.app")
}

pub fn is_configured() -> bool {
    !supabase_url().is_empty() && !supabase_anon_key().is_empty()
}

fn not_configured() -> String {
    "SENZO accounts are not configured in this build.".to_owned()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountUser {
    pub id: String,
    pub email: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Session {
    access_token: String,
    refresh_token: String,
    expires_at: i64,
    user: AccountUser,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CloudState {
    #[serde(default = "cloud_version")]
    pub version: u32,
    #[serde(default)]
    pub library: Option<LibraryBucket>,
    /// `None` means the snapshot predates addon sync; an explicit empty list
    /// means every addon was removed and must clear the other device too.
    #[serde(default)]
    pub addons: Option<Vec<Descriptor>>,
    #[serde(default)]
    pub watch_progress: Vec<crate::watch_progress::CloudProgress>,
    #[serde(default)]
    pub plugins: Option<crate::nuvio_plugins::PluginsConfig>,
}

const fn cloud_version() -> u32 {
    1
}

impl CloudState {
    fn has_data(&self) -> bool {
        self.library
            .as_ref()
            .is_some_and(|library| !library.items.is_empty())
            || self
                .addons
                .as_ref()
                .is_some_and(|addons| !addons.is_empty())
            || !self.watch_progress.is_empty()
            || self.plugins.is_some()
    }
}

#[derive(Clone, Debug)]
pub struct CloudPull {
    pub state: CloudState,
    pub updated_at: i64,
}

#[derive(Deserialize)]
struct SupabaseUser {
    id: String,
    email: String,
    #[serde(default)]
    user_metadata: serde_json::Value,
}

#[derive(Deserialize)]
struct AuthResponse {
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    user: Option<SupabaseUser>,
}

#[derive(Deserialize)]
struct AuthErrorBody {
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Deserialize)]
struct CloudRow {
    state: serde_json::Value,
    #[serde(default)]
    updated_at: Option<String>,
}

static STORE: OnceLock<std::sync::Arc<dyn CredentialStore>> = OnceLock::new();
static SESSION: LazyLock<RwLock<Option<Session>>> = LazyLock::new(|| RwLock::new(None));
static PROFILE_KEY: LazyLock<RwLock<String>> = LazyLock::new(|| RwLock::new("default".to_owned()));
static REFRESH_GATE: LazyLock<tokio::sync::Mutex<()>> =
    LazyLock::new(|| tokio::sync::Mutex::new(()));
static SYNC_NOTIFY: LazyLock<Notify> = LazyLock::new(Notify::new);
static SYNC_SAFE: AtomicBool = AtomicBool::new(false);
static LAST_PUSH: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));
static AUTH_GENERATION: AtomicUsize = AtomicUsize::new(0);
static SESSION_EPOCH: AtomicUsize = AtomicUsize::new(0);

pub fn install(store: std::sync::Arc<dyn CredentialStore>) {
    let _ = STORE.set(store);
}

pub fn set_profile_key(profile_name: &str) {
    *PROFILE_KEY
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = normalize_profile_key(profile_name);
}

fn profile_key() -> String {
    PROFILE_KEY
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

fn normalize_profile_key(name: &str) -> String {
    let mut key = String::new();
    let mut last_dash = false;
    for character in name.trim().chars().flat_map(char::to_lowercase) {
        if character.is_ascii_alphanumeric() {
            key.push(character);
            last_dash = false;
        } else if !last_dash && !key.is_empty() {
            key.push('-');
            last_dash = true;
        }
    }
    while key.ends_with('-') {
        key.pop();
    }
    if key.is_empty() {
        "default".to_owned()
    } else {
        key
    }
}

pub fn current_user() -> Option<AccountUser> {
    SESSION
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .map(|session| session.user.clone())
}

pub fn is_signed_in() -> bool {
    current_user().is_some()
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(AUTH_TIMEOUT)
        .user_agent(format!("SENZO/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| {
            tracing::warn!(%error, "could not create the SENZO account HTTP client");
            "Could not start the SENZO connection.".to_owned()
        })
}

fn endpoint(path: &str) -> String {
    format!("{}{}", supabase_url().trim_end_matches('/'), path)
}

async fn response_error(response: reqwest::Response) -> String {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let parsed = serde_json::from_str::<AuthErrorBody>(&body).ok();
    if let Some(message) = parsed.and_then(|error| {
        error
            .msg
            .or(error.message)
            .or(error.error_description)
            .or(error.error)
    }) {
        return message;
    }
    match status.as_u16() {
        400 => "The account request was not accepted. Check the details and try again.".to_owned(),
        401 | 403 => "Your SENZO session is no longer valid. Please sign in again.".to_owned(),
        409 => "An account with that email already exists.".to_owned(),
        422 => "Use a valid email address and a stronger password.".to_owned(),
        429 => "Too many attempts. Please wait a minute and try again.".to_owned(),
        status if status >= 500 => "SENZO accounts are temporarily unavailable.".to_owned(),
        _ => format!("SENZO account request failed ({status})."),
    }
}

fn network_error(error: reqwest::Error) -> String {
    tracing::warn!(%error, "SENZO account network request failed");
    "Could not reach SENZO accounts. Check your connection and try again.".to_owned()
}

fn parse_user(user: SupabaseUser) -> AccountUser {
    let display_name = ["display_name", "full_name", "name"]
        .iter()
        .find_map(|key| {
            user.user_metadata
                .get(*key)
                .and_then(|value| value.as_str())
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let avatar_url = ["avatar_url", "picture"]
        .iter()
        .find_map(|key| {
            user.user_metadata
                .get(*key)
                .and_then(|value| value.as_str())
        })
        .map(ToOwned::to_owned);
    AccountUser {
        id: user.id,
        email: user.email,
        display_name,
        avatar_url,
    }
}

fn session_from_response(response: AuthResponse) -> Result<Session, String> {
    let access_token = response
        .access_token
        .filter(|token| !token.is_empty())
        .ok_or_else(|| "SENZO did not return an account session.".to_owned())?;
    let refresh_token = response
        .refresh_token
        .filter(|token| !token.is_empty())
        .ok_or_else(|| "SENZO did not return a refresh token.".to_owned())?;
    let user = response
        .user
        .ok_or_else(|| "SENZO did not return the account profile.".to_owned())?;
    Ok(Session {
        access_token,
        refresh_token,
        expires_at: Utc::now().timestamp() + response.expires_in.unwrap_or(3600),
        user: parse_user(user),
    })
}

async fn persist_session(session: &Session) -> Result<(), String> {
    let store = STORE
        .get()
        .ok_or_else(|| "The operating-system vault is unavailable.".to_owned())?;
    let reference = CredentialRef::new(SESSION_KEY)
        .map_err(|_| "The SENZO session reference is invalid.".to_owned())?;
    let value = serde_json::to_vec(session)
        .map_err(|_| "Could not serialize the SENZO session.".to_owned())?;
    store
        .put(
            &reference,
            SecretKind::SenzoSession,
            SecretValue::new(value),
        )
        .await
        .map_err(|error| {
            tracing::warn!(%error, "could not store the SENZO session in the OS vault");
            "Could not save the SENZO session in the operating-system vault.".to_owned()
        })?;
    *SESSION
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(session.clone());
    SESSION_EPOCH.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

async fn load_stored_session() -> Option<Session> {
    let store = STORE.get()?;
    let reference = CredentialRef::new(SESSION_KEY).ok()?;
    match store.get(&reference).await {
        Ok(secret) => serde_json::from_slice(secret.expose()).ok(),
        Err(credential_store::CredentialError::Missing) => None,
        Err(error) => {
            tracing::warn!(%error, "could not read the SENZO session from the OS vault");
            None
        }
    }
}

async fn delete_stored_session() {
    *SESSION
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    let Some(store) = STORE.get() else {
        return;
    };
    let Ok(reference) = CredentialRef::new(SESSION_KEY) else {
        return;
    };
    if let Err(error) = store.delete(&reference).await
        && !matches!(error, credential_store::CredentialError::Missing)
    {
        tracing::warn!(%error, "could not delete the SENZO session from the OS vault");
    }
}

async fn refresh_session(session: Session, epoch: usize) -> Result<Session, String> {
    let response = client()?
        .post(endpoint("/auth/v1/token?grant_type=refresh_token"))
        .headers(reqwest_headers())
        .json(&serde_json::json!({ "refresh_token": session.refresh_token }))
        .send()
        .await
        .map_err(network_error)?;
    if !response.status().is_success() {
        return Err(response_error(response).await);
    }
    let response = response.json::<AuthResponse>().await.map_err(|error| {
        tracing::warn!(%error, "SENZO returned an invalid session refresh response");
        "SENZO returned an invalid session response.".to_owned()
    })?;
    let refreshed = session_from_response(response)?;
    if SESSION_EPOCH.load(Ordering::SeqCst) != epoch {
        return Err("Sign-in changed while the session was refreshing.".to_owned());
    }
    persist_session(&refreshed).await?;
    Ok(refreshed)
}

fn reqwest_headers() -> reqwest::header::HeaderMap {
    let mut headers = reqwest::header::HeaderMap::new();
    if let Ok(value) = reqwest::header::HeaderValue::from_str(supabase_anon_key()) {
        headers.insert("apikey", value);
    }
    headers.insert(
        reqwest::header::CONTENT_TYPE,
        reqwest::header::HeaderValue::from_static("application/json"),
    );
    headers
}

async fn ensure_access_token() -> Result<String, String> {
    if !is_configured() {
        return Err(not_configured());
    }
    let cached = SESSION
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let session = match cached {
        Some(session) => session,
        None => load_stored_session()
            .await
            .ok_or_else(|| "Sign in to your SENZO account to sync.".to_owned())?,
    };
    if session.expires_at > Utc::now().timestamp() + 60 {
        *SESSION
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(session.clone());
        return Ok(session.access_token);
    }
    let _guard = REFRESH_GATE.lock().await;
    let current = SESSION
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .unwrap_or(session);
    if current.expires_at > Utc::now().timestamp() + 60 {
        return Ok(current.access_token);
    }
    let epoch = SESSION_EPOCH.load(Ordering::SeqCst);
    match refresh_session(current, epoch).await {
        Ok(refreshed) => Ok(refreshed.access_token),
        Err(error) => {
            tracing::warn!(%error, "SENZO session refresh failed");
            if SESSION_EPOCH.load(Ordering::SeqCst) == epoch {
                delete_stored_session().await;
            }
            Err("Your SENZO session expired. Please sign in again.".to_owned())
        }
    }
}

pub async fn restore_session() -> Option<AccountUser> {
    if !is_configured() {
        return None;
    }
    let mut session = load_stored_session().await?;
    if session.expires_at <= Utc::now().timestamp() + 60 {
        let epoch = SESSION_EPOCH.load(Ordering::SeqCst);
        match refresh_session(session, epoch).await {
            Ok(refreshed) => session = refreshed,
            Err(error) => {
                tracing::warn!(%error, "stored SENZO session could not be refreshed");
                delete_stored_session().await;
                return None;
            }
        }
    }
    *SESSION
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(session.clone());
    Some(session.user)
}

pub async fn sign_in(
    email: &str,
    password: &str,
    generation: usize,
) -> Result<AccountUser, String> {
    if !is_configured() {
        return Err(not_configured());
    }
    if !is_valid_email(email) {
        return Err("Enter a valid email address.".to_owned());
    }
    if password.is_empty() {
        return Err("Enter your SENZO password.".to_owned());
    }
    let response = client()?
        .post(endpoint("/auth/v1/token?grant_type=password"))
        .headers(reqwest_headers())
        .json(&serde_json::json!({ "email": email.trim(), "password": password }))
        .send()
        .await
        .map_err(network_error)?;
    if !response.status().is_success() {
        return Err(response_error(response).await);
    }
    let response = response.json::<AuthResponse>().await.map_err(|error| {
        tracing::warn!(%error, "SENZO returned an invalid login response");
        "SENZO returned an invalid account response.".to_owned()
    })?;
    if AUTH_GENERATION.load(Ordering::SeqCst) != generation {
        return Err("Sign-in was cancelled.".to_owned());
    }
    let session = session_from_response(response)?;
    if AUTH_GENERATION.load(Ordering::SeqCst) != generation {
        return Err("Sign-in was cancelled.".to_owned());
    }
    persist_session(&session).await?;
    SYNC_NOTIFY.notify_waiters();
    Ok(session.user)
}

pub enum SignUpOutcome {
    SignedIn(AccountUser),
    ConfirmationRequired,
}

pub async fn sign_up(
    email: &str,
    password: &str,
    marketing: bool,
    generation: usize,
) -> Result<SignUpOutcome, String> {
    if !is_configured() {
        return Err(not_configured());
    }
    if !is_valid_email(email) {
        return Err("Enter a valid email address.".to_owned());
    }
    if password.chars().count() < 8 {
        return Err("Use at least 8 characters for your SENZO password.".to_owned());
    }
    let response = client()?
        .post(endpoint("/auth/v1/signup"))
        .headers(reqwest_headers())
        .json(&serde_json::json!({
            "email": email.trim(),
            "password": password,
            "data": {
                "source": "senzo-desktop",
                "marketing_opt_in": marketing,
                "terms_accepted_at": Utc::now().to_rfc3339(),
                "privacy_accepted_at": Utc::now().to_rfc3339(),
            },
            "email_redirect_to": format!(
                "{}/auth/callback?next=/login",
                web_url().trim_end_matches('/')
            ),
        }))
        .send()
        .await
        .map_err(network_error)?;
    if !response.status().is_success() {
        return Err(response_error(response).await);
    }
    let response = response.json::<AuthResponse>().await.map_err(|error| {
        tracing::warn!(%error, "SENZO returned an invalid sign-up response");
        "SENZO returned an invalid account response.".to_owned()
    })?;
    if response.access_token.is_none() {
        return Ok(SignUpOutcome::ConfirmationRequired);
    }
    if AUTH_GENERATION.load(Ordering::SeqCst) != generation {
        return Err("Sign-up was cancelled.".to_owned());
    }
    let session = session_from_response(response)?;
    if AUTH_GENERATION.load(Ordering::SeqCst) != generation {
        return Err("Sign-up was cancelled.".to_owned());
    }
    persist_session(&session).await?;
    SYNC_NOTIFY.notify_waiters();
    Ok(SignUpOutcome::SignedIn(session.user))
}

pub fn forget_session() {
    *SESSION
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    SESSION_EPOCH.fetch_add(1, Ordering::SeqCst);
    AUTH_GENERATION.fetch_add(1, Ordering::SeqCst);
    SYNC_SAFE.store(false, Ordering::SeqCst);
    LAST_PUSH
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
}

pub async fn sign_out() {
    let token = SESSION
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .map(|session| session.access_token.clone());
    let epoch = SESSION_EPOCH.load(Ordering::SeqCst);
    forget_session();
    if let Some(token) = token {
        if let Ok(client) = client() {
            let _ = client
                .post(endpoint("/auth/v1/logout"))
                .headers(reqwest_headers())
                .bearer_auth(token)
                .send()
                .await;
        }
    }
    // A different account may have signed in while the logout request was in
    // flight. Only the session generation this task started with is removed.
    if SESSION_EPOCH.load(Ordering::SeqCst) == epoch + 1 {
        delete_stored_session().await;
    }
}

pub async fn request_password_reset(email: &str) -> Result<(), String> {
    if !is_configured() {
        return Err(not_configured());
    }
    if !is_valid_email(email) {
        return Err("Enter a valid email address.".to_owned());
    }
    let response = client()?
        .post(endpoint("/auth/v1/recover"))
        .headers(reqwest_headers())
        .json(&serde_json::json!({
            "email": email.trim(),
            "redirect_to": format!(
                "{}/auth/callback?next=/reset-password",
                web_url().trim_end_matches('/')
            ),
        }))
        .send()
        .await
        .map_err(network_error)?;
    if !response.status().is_success() {
        return Err(response_error(response).await);
    }
    Ok(())
}

pub fn is_valid_email(value: &str) -> bool {
    let value = value.trim();
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && !value.chars().any(char::is_whitespace)
}

async fn local_saved_at(user_id: &str, profile: &str) -> i64 {
    let Ok(conn) = crate::db::get_conn().await else {
        return 0;
    };
    let key = local_sync_key(user_id, profile);
    let mut rows = match conn
        .query("SELECT value FROM app_state WHERE key = ?", (key,))
        .await
    {
        Ok(rows) => rows,
        Err(_) => return 0,
    };
    rows.next()
        .await
        .ok()
        .flatten()
        .and_then(|row| row.get::<String>(0).ok())
        .and_then(|value| value.parse().ok())
        .unwrap_or_default()
}

async fn remember_saved_at(user_id: &str, profile: &str, updated_at: i64) {
    write_local_value(local_sync_key(user_id, profile), updated_at.to_string()).await;
}

fn local_sync_key(user_id: &str, profile: &str) -> String {
    format!("senzo_sync_at:{user_id}:{profile}")
}

fn local_fingerprint_key(user_id: &str, profile: &str) -> String {
    format!("senzo_sync_fp:{user_id}:{profile}")
}

const ACCOUNT_MARKER_KEY: &str = "senzo_account_user";

/// Remember which SENZO account this device last used. A different account
/// must never inherit the previous account's local library, add-ons or
/// plugins, and must never upload them into an empty cloud row.
async fn account_switched(user_id: &str) -> bool {
    read_local_value(ACCOUNT_MARKER_KEY)
        .await
        .as_deref()
        .is_some_and(|previous| previous != user_id)
}

async fn remember_account(user_id: &str) {
    write_local_value(ACCOUNT_MARKER_KEY.to_owned(), user_id.to_owned()).await;
}

async fn clear_local_account(
    runtime: &std::sync::Arc<stremio_core::runtime::Runtime<DesktopEnv, AppModel>>,
) -> Result<(), String> {
    // Keep the read guard inside this block. Holding it across the storage
    // awaits below makes the enclosing auth task non-Send.
    let (mut profile, mut library) = {
        let model = runtime
            .model()
            .map_err(|error| format!("Could not load the local profile: {error}"))?;
        (model.ctx.profile.clone(), model.ctx.library.clone())
    };
    // A fresh SENZO account starts with the same official add-ons as the
    // guest profile, never an empty board.
    profile.addons = stremio_core::constants::OFFICIAL_ADDONS.clone();
    library.items.clear();
    let mut config = crate::config::load_config();
    config.plugins = crate::nuvio_plugins::PluginsConfig::default();
    DesktopEnv::set_storage(stremio_core::constants::PROFILE_STORAGE_KEY, Some(&profile))
        .await
        .map_err(|error| format!("Could not isolate the local profile: {error}"))?;
    DesktopEnv::set_storage(stremio_core::constants::LIBRARY_STORAGE_KEY, Some(&library))
        .await
        .map_err(|error| format!("Could not isolate the local library: {error}"))?;
    DesktopEnv::set_storage(
        stremio_core::constants::LIBRARY_RECENT_STORAGE_KEY,
        Some(&library),
    )
    .await
    .map_err(|error| format!("Could not isolate the recent library: {error}"))?;
    crate::config::save_config_async(&config)
        .await
        .map_err(|error| format!("Could not reset the local plugins: {error}"))?;
    crate::watch_progress::replace_from_cloud(&[]);
    Ok(())
}

async fn read_local_value(key: &str) -> Option<String> {
    let conn = crate::db::get_conn().await.ok()?;
    let mut rows = conn
        .query("SELECT value FROM app_state WHERE key = ?", (key,))
        .await
        .ok()?;
    rows.next()
        .await
        .ok()
        .flatten()
        .and_then(|row| row.get::<String>(0).ok())
}

async fn write_local_value(key: String, value: String) {
    let Ok(conn) = crate::db::get_conn().await else {
        return;
    };
    if let Err(error) = conn
        .execute(
            "INSERT INTO app_state(key, value) VALUES (?, ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, value),
        )
        .await
    {
        tracing::warn!(%error, "could not persist SENZO sync metadata");
    }
}

async fn stored_fingerprint(user_id: &str, profile: &str) -> Option<String> {
    read_local_value(&local_fingerprint_key(user_id, profile)).await
}

async fn remember_fingerprint(user_id: &str, profile: &str, fingerprint: &str) {
    write_local_value(
        local_fingerprint_key(user_id, profile),
        fingerprint.to_owned(),
    )
    .await;
}

pub async fn pull_cloud() -> Result<Option<CloudPull>, String> {
    let token = ensure_access_token().await?;
    let user = current_user().ok_or_else(|| "Sign in to your SENZO account.".to_owned())?;
    let key = profile_key();
    let url = endpoint(&format!(
        "/rest/v1/senzo_account_state?user_id=eq.{}&profile_key=eq.{}&select=state,updated_at",
        user.id, key
    ));
    let response = client()?
        .get(url)
        .headers(reqwest_headers())
        .bearer_auth(token)
        .send()
        .await
        .map_err(network_error)?;
    if !response.status().is_success() {
        return Err(response_error(response).await);
    }
    let rows = response.json::<Vec<CloudRow>>().await.map_err(|error| {
        tracing::warn!(%error, "SENZO returned an invalid cloud snapshot");
        "SENZO returned an invalid cloud snapshot.".to_owned()
    })?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(None);
    };
    let state = serde_json::from_value::<CloudState>(row.state).map_err(|error| {
        tracing::warn!(%error, "SENZO cloud snapshot could not be decoded");
        "The cloud snapshot is not compatible with this SENZO version.".to_owned()
    })?;
    let updated_at = row
        .updated_at
        .as_deref()
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .map(|value| value.timestamp_micros())
        .unwrap_or_else(|| Utc::now().timestamp_micros());
    Ok(Some(CloudPull { state, updated_at }))
}

pub async fn push_cloud(state: &CloudState) -> Result<i64, String> {
    let token = ensure_access_token().await?;
    let user = current_user().ok_or_else(|| "Sign in to your SENZO account.".to_owned())?;
    let key = profile_key();
    let row = serde_json::json!({
        "user_id": user.id,
        "profile_key": key,
        "state": state,
    });
    let response = client()?
        .post(endpoint(
            "/rest/v1/senzo_account_state?on_conflict=user_id,profile_key",
        ))
        .headers(reqwest_headers())
        .header(
            "Prefer",
            "resolution=merge-duplicates,return=representation",
        )
        .bearer_auth(token)
        .json(&[row])
        .send()
        .await
        .map_err(network_error)?;
    if !response.status().is_success() {
        return Err(response_error(response).await);
    }
    // The database trigger sets updated_at, so use the value the server
    // returned instead of the local clock. This keeps sync watermarks correct
    // even when the device clock is wrong.
    let timestamp = response
        .json::<Vec<CloudRow>>()
        .await
        .ok()
        .and_then(|rows| rows.into_iter().next())
        .and_then(|row| row.updated_at)
        .and_then(|value| DateTime::parse_from_rfc3339(&value).ok())
        .map(|value| value.timestamp_micros())
        .unwrap_or_else(|| Utc::now().timestamp_micros());
    remember_saved_at(&user.id, &key, timestamp).await;
    remember_fingerprint(&user.id, &key, &fingerprint(state)).await;
    Ok(timestamp)
}

/// Fetch the active profile's cloud snapshot and decide whether it is newer
/// than the last snapshot this device wrote. `SYNC_SAFE` stays false when the
/// pull fails, so an offline launch can never overwrite a newer cloud snapshot.
pub async fn cloud_check() -> Result<(Option<CloudPull>, bool), String> {
    let user = current_user().ok_or_else(|| "Sign in to your SENZO account.".to_owned())?;
    let key = profile_key();
    let saved_at = local_saved_at(&user.id, &key).await;
    match pull_cloud().await {
        Ok(Some(cloud)) => {
            let apply_cloud = cloud.updated_at > saved_at && cloud.state.has_data();
            SYNC_SAFE.store(!apply_cloud, Ordering::SeqCst);
            Ok((Some(cloud), apply_cloud))
        }
        Ok(None) => {
            SYNC_SAFE.store(true, Ordering::SeqCst);
            Ok((None, false))
        }
        Err(error) => {
            SYNC_SAFE.store(false, Ordering::SeqCst);
            Err(error)
        }
    }
}

pub async fn mark_cloud_applied(updated_at: i64, state: &CloudState) {
    if let Some(user) = current_user() {
        remember_saved_at(&user.id, &profile_key(), updated_at).await;
        remember_fingerprint(&user.id, &profile_key(), &fingerprint(state)).await;
    }
    SYNC_SAFE.store(true, Ordering::SeqCst);
}

pub async fn apply_cloud_to_local(
    cloud: &CloudState,
    profile: &mut Profile,
    library: &mut LibraryBucket,
    config: &mut AppConfig,
) -> Result<(), String> {
    if let Some(cloud_library) = &cloud.library {
        *library = cloud_library.clone();
    }
    library.uid = profile.uid();
    if let Some(addons) = &cloud.addons {
        // An account created before this release may have an empty cloud
        // add-on list. Restore the official profile instead of a blank board.
        profile.addons = if addons.is_empty() {
            stremio_core::constants::OFFICIAL_ADDONS.clone()
        } else {
            addons.clone()
        };
    } else if profile.addons.is_empty() {
        profile.addons = stremio_core::constants::OFFICIAL_ADDONS.clone();
    }
    if let Some(plugins) = &cloud.plugins {
        config.plugins = plugins.clone();
    }
    if !cloud.watch_progress.is_empty() {
        crate::watch_progress::replace_from_cloud(&cloud.watch_progress);
    }
    DesktopEnv::set_storage(
        stremio_core::constants::PROFILE_STORAGE_KEY,
        Some(&*profile),
    )
    .await
    .map_err(|error| format!("Could not save the cloud profile locally: {error}"))?;
    DesktopEnv::set_storage(
        stremio_core::constants::LIBRARY_STORAGE_KEY,
        Some(&*library),
    )
    .await
    .map_err(|error| format!("Could not save the cloud library locally: {error}"))?;
    DesktopEnv::set_storage(
        stremio_core::constants::LIBRARY_RECENT_STORAGE_KEY,
        Some(&*library),
    )
    .await
    .map_err(|error| format!("Could not save the cloud library locally: {error}"))?;
    crate::config::save_config_async(config)
        .await
        .map_err(|error| format!("Could not save the cloud plugin settings: {error}"))?;
    Ok(())
}

pub fn capture_state(model: &AppModel) -> CloudState {
    CloudState {
        version: cloud_version(),
        library: Some(model.ctx.library.clone()),
        addons: Some(model.ctx.profile.addons.clone()),
        watch_progress: crate::watch_progress::cloud_snapshot(),
        plugins: Some(crate::config::load_config().plugins),
    }
}

/// Take an owned snapshot without letting the model read guard cross an
/// await point in the sync task.
fn capture_current_state(
    runtime: &stremio_core::runtime::Runtime<DesktopEnv, AppModel>,
) -> Option<CloudState> {
    runtime.model().ok().map(|model| capture_state(&model))
}

fn fingerprint(state: &CloudState) -> String {
    #[derive(Serialize)]
    struct Material<'a> {
        library: Vec<(&'a str, &'a stremio_core::types::library::LibraryItem)>,
        addons: &'a Option<Vec<Descriptor>>,
        watch_progress: Vec<&'a crate::watch_progress::CloudProgress>,
        plugins: Option<&'a crate::nuvio_plugins::PluginsConfig>,
    }
    let mut library = state
        .library
        .as_ref()
        .map(|library| {
            library
                .items
                .iter()
                .map(|(id, item)| (id.as_str(), item))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    library.sort_unstable_by(|left, right| left.0.cmp(right.0));
    let mut watch_progress: Vec<_> = state.watch_progress.iter().collect();
    watch_progress.sort_unstable_by(|left, right| {
        (&left.meta_id, &left.video_id, left.updated_at).cmp(&(
            &right.meta_id,
            &right.video_id,
            right.updated_at,
        ))
    });
    let material = Material {
        library,
        addons: &state.addons,
        watch_progress,
        plugins: state.plugins.as_ref(),
    };
    let bytes = serde_json::to_vec(&material).unwrap_or_default();
    blake3::hash(&bytes).to_hex().to_string()
}

pub fn request_sync() {
    SYNC_NOTIFY.notify_waiters();
}

pub fn start_sync(runtime: std::sync::Arc<stremio_core::runtime::Runtime<DesktopEnv, AppModel>>) {
    tokio::spawn(async move {
        // A snapshot that was just pulled from the cloud is already identical
        // to the local state. Seed the dedupe fingerprint so opening the app
        // does not rewrite the row and wake every other device.
        if let Some(user) = current_user()
            && let Some(saved) = stored_fingerprint(&user.id, &profile_key()).await
        {
            *LAST_PUSH
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = saved;
        }
        let mut interval = tokio::time::interval(SYNC_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = interval.tick() => {},
                _ = SYNC_NOTIFY.notified() => {
                    tokio::time::sleep(SYNC_DEBOUNCE).await;
                }
            }
            if !is_signed_in() || !SYNC_SAFE.load(Ordering::SeqCst) {
                continue;
            }
            let Some(state) = capture_current_state(&runtime) else {
                continue;
            };
            let fingerprint = fingerprint(&state);
            if LAST_PUSH
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .as_str()
                == fingerprint
            {
                continue;
            }
            match push_cloud(&state).await {
                Ok(_) => {
                    *LAST_PUSH
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = fingerprint;
                }
                Err(error) => tracing::warn!(%error, "SENZO cloud sync failed"),
            }
        }
    });
}

pub fn relaunch() -> Result<(), String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("Could not locate the SENZO executable: {error}"))?;
    #[cfg(windows)]
    {
        let path = executable.display().to_string().replace('\'', "''");
        std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &format!("Start-Sleep -Seconds 1; Start-Process -FilePath '{path}'"),
            ])
            .spawn()
            .map_err(|error| format!("Could not restart SENZO: {error}"))?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("sh")
            .args([
                "-c",
                "sleep 1; exec \"$1\"",
                "senzo-restart",
                executable.to_string_lossy().as_ref(),
            ])
            .spawn()
            .map_err(|error| format!("Could not restart SENZO: {error}"))?;
    }
    let _ = slint::quit_event_loop();
    Ok(())
}

fn finish_auth(ui_weak: &slint::Weak<MainWindow>, user: &AccountUser) {
    crate::config::set_guest_mode(false);
    let ui_weak = ui_weak.clone();
    let user = user.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui_weak.upgrade() {
            ui.set_loading(false);
            ui.set_error_message("".into());
            ui.set_username(user.email.as_str().into());
            ui.set_avatar_letter(
                user.email
                    .chars()
                    .next()
                    .unwrap_or('U')
                    .to_uppercase()
                    .to_string()
                    .into(),
            );
            ui.set_has_avatar_image(false);
        }
    });
}

fn set_auth_error(ui_weak: &slint::Weak<MainWindow>, message: String) {
    let ui_weak = ui_weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui_weak.upgrade() {
            ui.set_loading(false);
            ui.set_error_message(message.into());
        }
    });
}

async fn restart_for_cloud(ui_weak: &slint::Weak<MainWindow>, message: &'static str) {
    let ui_weak_for_message = ui_weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui_weak_for_message.upgrade() {
            ui.set_loading(true);
            ui.set_error_message(message.into());
        }
    });
    tokio::time::sleep(Duration::from_millis(900)).await;
    if let Err(error) = relaunch() {
        set_auth_error(
            ui_weak,
            format!("{error}. Close and reopen SENZO to finish loading your account."),
        );
    }
}

async fn after_auth(
    ui_weak: slint::Weak<MainWindow>,
    runtime: std::sync::Arc<stremio_core::runtime::Runtime<DesktopEnv, AppModel>>,
    user: AccountUser,
    attempt: usize,
) {
    // Until the cloud comparison completes, do not let the background loop
    // upload the local snapshot over an account that may have newer data.
    SYNC_SAFE.store(false, Ordering::SeqCst);
    LAST_PUSH
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
    let switched = account_switched(&user.id).await;
    if !switched {
        remember_account(&user.id).await;
    }
    let cloud = match pull_cloud().await {
        Ok(cloud) => cloud,
        Err(error) if AUTH_GENERATION.load(Ordering::SeqCst) == attempt => {
            set_auth_error(
                &ui_weak,
                format!(
                    "{error} Your account is signed in, but local changes are not uploaded until sync is available."
                ),
            );
            finish_auth(&ui_weak, &user);
            return;
        }
        Err(_) => return,
    };
    if AUTH_GENERATION.load(Ordering::SeqCst) != attempt {
        return;
    }
    let key = profile_key();
    let saved_at = local_saved_at(&user.id, &key).await;
    let Some(cloud) = cloud else {
        if switched {
            if let Err(error) = clear_local_account(&runtime).await {
                set_auth_error(&ui_weak, error);
                return;
            }
            remember_account(&user.id).await;
            SYNC_SAFE.store(false, Ordering::SeqCst);
            finish_auth(&ui_weak, &user);
            restart_for_cloud(&ui_weak, "Account ready. Restarting SENZO…").await;
            return;
        }
        SYNC_SAFE.store(true, Ordering::SeqCst);
        finish_auth(&ui_weak, &user);
        request_sync();
        return;
    };
    if cloud.updated_at <= saved_at || !cloud.state.has_data() {
        if switched {
            if let Err(error) = clear_local_account(&runtime).await {
                set_auth_error(&ui_weak, error);
                return;
            }
            remember_account(&user.id).await;
            SYNC_SAFE.store(false, Ordering::SeqCst);
            finish_auth(&ui_weak, &user);
            restart_for_cloud(&ui_weak, "Account ready. Restarting SENZO…").await;
            return;
        }
        SYNC_SAFE.store(true, Ordering::SeqCst);
        finish_auth(&ui_weak, &user);
        request_sync();
        return;
    }
    if AUTH_GENERATION.load(Ordering::SeqCst) != attempt {
        return;
    }

    let (mut profile, mut library, mut config) = match runtime.model() {
        Ok(model) => (
            model.ctx.profile.clone(),
            model.ctx.library.clone(),
            crate::config::load_config(),
        ),
        Err(error) => {
            set_auth_error(
                &ui_weak,
                format!("Could not load the local profile: {error}"),
            );
            return;
        }
    };
    if AUTH_GENERATION.load(Ordering::SeqCst) != attempt {
        return;
    }
    if switched {
        profile.addons = stremio_core::constants::OFFICIAL_ADDONS.clone();
        library.items.clear();
        config.plugins = crate::nuvio_plugins::PluginsConfig::default();
        crate::watch_progress::replace_from_cloud(&[]);
    }
    if let Err(error) =
        apply_cloud_to_local(&cloud.state, &mut profile, &mut library, &mut config).await
    {
        set_auth_error(&ui_weak, error);
        return;
    }
    mark_cloud_applied(cloud.updated_at, &cloud.state).await;
    if switched {
        remember_account(&user.id).await;
    }
    crate::config::set_guest_mode(false);
    restart_for_cloud(&ui_weak, "Cloud account loaded. Restarting SENZO…").await;
}

pub fn setup(
    ui: &MainWindow,
    runtime: &std::sync::Arc<stremio_core::runtime::Runtime<DesktopEnv, AppModel>>,
) {
    let ui_weak = ui.as_weak();

    ui.on_submit_login({
        let ui_weak = ui_weak.clone();
        let runtime = runtime.clone();
        move |email, password| {
            if !is_valid_email(email.as_str()) {
                set_auth_error(&ui_weak, "Enter a valid email address.".to_owned());
                return;
            }
            if password.is_empty() {
                set_auth_error(&ui_weak, "Enter your SENZO password.".to_owned());
                return;
            }
            crate::config::set_guest_mode(false);
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_loading(true);
                ui.set_error_message("".into());
            }
            let attempt = AUTH_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
            let email = email.to_string();
            let password = password.to_string();
            let ui_weak = ui_weak.clone();
            let runtime = runtime.clone();
            tokio::spawn(async move {
                match sign_in(&email, &password, attempt).await {
                    Ok(user) if AUTH_GENERATION.load(Ordering::SeqCst) == attempt => {
                        after_auth(ui_weak, runtime, user, attempt).await;
                    }
                    Ok(_) => {}
                    Err(error) if AUTH_GENERATION.load(Ordering::SeqCst) == attempt => {
                        set_auth_error(&ui_weak, error);
                    }
                    Err(_) => {}
                }
            });
        }
    });

    ui.on_submit_register({
        let ui_weak = ui_weak.clone();
        let runtime = runtime.clone();
        move |email, password, tos, privacy, marketing| {
            if !tos || !privacy {
                set_auth_error(
                    &ui_weak,
                    "Accept the Terms of Service and Privacy Policy to create a SENZO account."
                        .to_owned(),
                );
                return;
            }
            if !is_valid_email(email.as_str()) {
                set_auth_error(&ui_weak, "Enter a valid email address.".to_owned());
                return;
            }
            if password.chars().count() < 8 {
                set_auth_error(
                    &ui_weak,
                    "Use at least 8 characters for your SENZO password.".to_owned(),
                );
                return;
            }
            crate::config::set_guest_mode(false);
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_loading(true);
                ui.set_error_message("".into());
            }
            let attempt = AUTH_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
            let email = email.to_string();
            let password = password.to_string();
            let ui_weak = ui_weak.clone();
            let runtime = runtime.clone();
            tokio::spawn(async move {
                match sign_up(&email, &password, marketing, attempt).await {
                    Ok(SignUpOutcome::SignedIn(user))
                        if AUTH_GENERATION.load(Ordering::SeqCst) == attempt =>
                    {
                        after_auth(ui_weak, runtime, user, attempt).await;
                    }
                    Ok(SignUpOutcome::ConfirmationRequired)
                        if AUTH_GENERATION.load(Ordering::SeqCst) == attempt =>
                    {
                        if let Some(ui) = ui_weak.upgrade() {
                            ui.set_loading(false);
                            ui.set_error_message(
                                "Account created. Check your email to confirm it, then log in."
                                    .into(),
                            );
                        }
                    }
                    Ok(_) => {}
                    Err(error) if AUTH_GENERATION.load(Ordering::SeqCst) == attempt => {
                        set_auth_error(&ui_weak, error);
                    }
                    Err(_) => {}
                }
            });
        }
    });

    ui.on_cancel_auth({
        let ui_weak = ui_weak.clone();
        move || {
            AUTH_GENERATION.fetch_add(1, Ordering::SeqCst);
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_loading(false);
            }
        }
    });

    ui.on_request_password_reset({
        let ui_weak = ui_weak.clone();
        move |email| {
            let email = email.to_string();
            let ui_weak = ui_weak.clone();
            tokio::spawn(async move {
                match request_password_reset(&email).await {
                    Ok(()) => {
                        if let Some(ui) = ui_weak.upgrade() {
                            ui.set_loading(false);
                            ui.set_error_message(
                                "If that email has a SENZO account, a password reset link is on its way."
                                    .into(),
                            );
                        }
                    }
                    Err(error) => set_auth_error(&ui_weak, error),
                }
            });
        }
    });

    ui.on_guest_login({
        let ui_weak = ui_weak.clone();
        move || {
            forget_session();
            tokio::spawn(async move {
                sign_out().await;
            });
            crate::config::set_guest_mode(true);
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_username("Guest".into());
                ui.set_avatar_letter("G".into());
                ui.set_has_avatar_image(false);
                ui.set_error_message("".into());
                ui.set_loading(false);
            }
        }
    });

    ui.on_logout({
        let ui_weak = ui_weak.clone();
        move || {
            forget_session();
            crate::config::set_guest_mode(false);
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_username("".into());
                ui.set_has_avatar_image(false);
                ui.set_avatar_letter("".into());
                ui.set_loading(false);
                ui.set_error_message("".into());
            }
            tokio::spawn(async move {
                sign_out().await;
            });
        }
    });
}

/// Remove the operating-system credential that belonged to the retired
/// Stremio account session. The stored profile itself is sanitized before the
/// runtime is created, so no core Logout action (which also clears the local
/// library) is ever dispatched.
pub fn delete_legacy_credential(profile_id: &str) {
    let profile_id = profile_id.to_owned();
    tokio::spawn(async move {
        if let Err(error) = core_env::delete_profile_credential(&profile_id).await {
            tracing::debug!(%error, "no legacy Stremio credential was present to delete");
        }
    });
}
