//! UI-neutral Nuvio-compatible plugin repository and provider host for GPUI.
//! Repository installation only stores metadata; scripts execute only after a
//! provider is enabled and a stream query explicitly requests them.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use credential_store::{CredentialError, CredentialRef, CredentialStore, SecretKind, SecretValue};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::{
    direct_sources::net::{NetError, SafeHttp},
    plugin_runtime::{self, PluginStream, ProviderQuery},
};

pub const DEFAULT_MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/Sensei002/senzo-plugin/refs/heads/main/manifest.json";
const SETTING_PREFIX: &str = "gpui.plugins.";
const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const MAX_SCRIPT_BYTES: usize = 4 * 1024 * 1024;
const MAX_REPOSITORIES: usize = 32;
const MAX_PROVIDERS: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginsConfig {
    pub enabled: bool,
    pub group_by_repository: bool,
    pub repositories: Vec<PluginRepository>,
    pub providers: Vec<PluginProvider>,
}
impl Default for PluginsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            group_by_repository: true,
            repositories: vec![PluginRepository::default()],
            providers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginRepository {
    pub manifest_url: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub last_updated: u64,
    pub enabled: bool,
}
impl Default for PluginRepository {
    fn default() -> Self {
        Self {
            manifest_url: DEFAULT_MANIFEST_URL.to_owned(),
            name: "Senzo Plugin".to_owned(),
            version: String::new(),
            description: "SENZO's first-party Nuvio-compatible providers.".to_owned(),
            last_updated: 0,
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginProvider {
    pub key: String,
    pub id: String,
    pub repository_url: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub filename: String,
    pub source_url: String,
    pub supported_types: Vec<String>,
    pub enabled: bool,
    pub manifest_enabled: bool,
    pub has_settings: bool,
    pub settings: String,
    #[serde(default)]
    pub settings_ref: Option<String>,
    pub logo: String,
    pub languages: Vec<String>,
    pub formats: Vec<String>,
}
impl Default for PluginProvider {
    fn default() -> Self {
        Self {
            key: String::new(),
            id: String::new(),
            repository_url: String::new(),
            name: String::new(),
            description: String::new(),
            version: String::new(),
            filename: String::new(),
            source_url: String::new(),
            supported_types: vec!["movie".to_owned(), "tv".to_owned()],
            enabled: false,
            manifest_enabled: true,
            has_settings: false,
            settings: "{}".to_owned(),
            settings_ref: None,
            logo: String::new(),
            languages: Vec::new(),
            formats: Vec::new(),
        }
    }
}
impl PluginProvider {
    pub fn supports_type(&self, value: &str) -> bool {
        let value = normalize_type(value);
        self.supported_types
            .iter()
            .any(|kind| normalize_type(kind) == value)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawManifest {
    name: Option<String>,
    version: Option<serde_json::Value>,
    description: Option<String>,
    scrapers: Vec<RawScraper>,
    plugin_lists: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawScraper {
    id: Option<String>,
    name: Option<String>,
    internal_name: Option<String>,
    description: Option<String>,
    version: Option<serde_json::Value>,
    filename: Option<String>,
    url: Option<String>,
    supported_types: Vec<String>,
    tv_types: Vec<String>,
    enabled: Option<bool>,
    status: Option<i64>,
    has_settings: Option<bool>,
    logo: Option<String>,
    icon_url: Option<String>,
    content_language: Option<serde_json::Value>,
    language: Option<String>,
    formats: Vec<String>,
}

#[derive(Debug, Clone)]
struct ManifestProvider {
    id: String,
    name: String,
    description: String,
    version: String,
    filename: String,
    types: Vec<String>,
    enabled: bool,
    has_settings: bool,
    logo: String,
    languages: Vec<String>,
    formats: Vec<String>,
}
#[derive(Debug, Default)]
struct RepositoryContent {
    name: String,
    version: String,
    description: String,
    providers: Vec<(String, ManifestProvider)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderStatus {
    pub message: String,
    pub error: bool,
    pub checked_at: Option<i64>,
    pub busy: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PluginsSnapshot {
    pub config: PluginsConfig,
    pub repository_status: Vec<(String, ProviderStatus)>,
    pub provider_status: Vec<(String, ProviderStatus)>,
    pub message: String,
    pub error: Option<String>,
    pub busy: bool,
}

#[derive(Clone)]
pub struct PluginsService {
    profile_id: Arc<String>,
    credentials: Arc<dyn CredentialStore>,
    http: SafeHttp,
    config: Arc<Mutex<PluginsConfig>>,
    status: Arc<Mutex<HashMap<String, ProviderStatus>>>,
    scripts: Arc<Mutex<HashMap<String, (Instant, String)>>>,
    results: Arc<Mutex<HashMap<String, (Instant, Vec<PluginStream>)>>>,
    message: Arc<Mutex<(String, Option<String>)>>,
    busy: Arc<Mutex<HashSet<String>>>,
}

impl PluginsService {
    pub async fn load(
        profile_id: impl Into<String>,
        credentials: Arc<dyn CredentialStore>,
    ) -> anyhow::Result<Self> {
        let profile_id = profile_id.into();
        let key = format!("{SETTING_PREFIX}{profile_id}");
        let raw = senzo_storage::db::get_setting(&key).await?;
        let mut config = raw
            .as_deref()
            .and_then(|value| serde_json::from_str::<PluginsConfig>(value).ok())
            .unwrap_or_default();
        repair_config(&mut config);
        let mut migrated = false;
        for provider in &mut config.providers {
            let legacy_settings = valid_settings(&provider.settings);
            let reference = match provider.settings_ref.as_deref() {
                Some(value) => Some(CredentialRef::new(value)?),
                None if legacy_settings != "{}" => {
                    let reference = provider_settings_ref(&profile_id, &provider.key)?;
                    credentials
                        .put(
                            &reference,
                            SecretKind::ProviderApiKey,
                            SecretValue::new(legacy_settings.as_bytes().to_vec()),
                        )
                        .await?;
                    provider.settings_ref = Some(reference.expose_id().to_owned());
                    migrated = true;
                    None
                }
                None => None,
            };
            if let Some(reference) = reference {
                match credentials.get(&reference).await {
                    Ok(secret) => {
                        let restored = std::str::from_utf8(secret.expose()).unwrap_or("{}");
                        provider.settings = valid_settings(restored);
                    }
                    Err(CredentialError::Missing) => {
                        if legacy_settings != "{}" {
                            credentials
                                .put(
                                    &reference,
                                    SecretKind::ProviderApiKey,
                                    SecretValue::new(legacy_settings.as_bytes().to_vec()),
                                )
                                .await?;
                            provider.settings = legacy_settings;
                        } else {
                            provider.settings = "{}".to_owned();
                            provider.settings_ref = None;
                        }
                        migrated = true;
                    }
                    Err(error) => {
                        return Err(anyhow::anyhow!(
                            "could not unlock provider settings: {error}"
                        ));
                    }
                }
            }
        }
        let service = Self {
            profile_id: Arc::new(profile_id),
            credentials,
            http: SafeHttp::new(),
            config: Arc::new(Mutex::new(config)),
            status: Arc::new(Mutex::new(HashMap::new())),
            scripts: Arc::new(Mutex::new(HashMap::new())),
            results: Arc::new(Mutex::new(HashMap::new())),
            message: Arc::new(Mutex::new(("Plugins ready".to_owned(), None))),
            busy: Arc::new(Mutex::new(HashSet::new())),
        };
        if migrated {
            service.persist().await?;
        }
        Ok(service)
    }

    pub fn snapshot(&self) -> PluginsSnapshot {
        let config = self.config();
        let status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        let busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let repository_status = config
            .repositories
            .iter()
            .map(|repo| {
                let mut item = status.get(&repo.manifest_url).cloned().unwrap_or_default();
                item.busy = busy.contains(&repo.manifest_url);
                (repo.manifest_url.clone(), item)
            })
            .collect();
        let provider_status = config
            .providers
            .iter()
            .map(|provider| {
                let mut item = status.get(&provider.key).cloned().unwrap_or_default();
                item.busy = busy.contains(&provider.key);
                (provider.key.clone(), item)
            })
            .collect();
        let busy_any = !busy.is_empty();
        drop(busy);
        drop(status);
        let (message, error) = self
            .message
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        PluginsSnapshot {
            config,
            repository_status,
            provider_status,
            message,
            error,
            busy: busy_any,
        }
    }

    pub fn config(&self) -> PluginsConfig {
        self.config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_message(&self, message: impl Into<String>, error: bool) {
        let message = message.into();
        *self.message.lock().unwrap_or_else(PoisonError::into_inner) =
            (message.clone(), if error { Some(message) } else { None });
    }
    fn set_status(&self, key: &str, message: impl Into<String>, error: bool) {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                key.to_owned(),
                ProviderStatus {
                    message: message.into(),
                    error,
                    checked_at: Some(chrono::Utc::now().timestamp()),
                    busy: false,
                },
            );
    }
    fn set_busy(&self, key: &str, active: bool) {
        let mut busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        if active {
            busy.insert(key.to_owned());
        } else {
            busy.remove(key);
        }
    }
    async fn persist(&self) -> anyhow::Result<()> {
        // Provider settings can contain API keys and account tokens. The
        // actual JSON lives in the OS credential vault; only stable references
        // and non-secret provider metadata are written to the SENZO database.
        let persisted = redacted_config(&self.config());
        let value = serde_json::to_string(&persisted)?;
        let key = format!("{SETTING_PREFIX}{}", self.profile_id);
        senzo_storage::db::set_setting(&key, &value).await?;
        Ok(())
    }
    async fn delete_provider_secrets(&self, references: Vec<CredentialRef>) {
        for reference in references {
            if let Err(error) = self.credentials.delete(&reference).await {
                tracing::warn!(error = %error, "Could not remove retired provider credentials from the OS vault");
            }
        }
    }

    fn invalidate_results(&self) {
        self.results
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.scripts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    pub async fn set_master(&self, enabled: bool) -> anyhow::Result<()> {
        self.config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .enabled = enabled;
        self.persist().await?;
        self.set_message(
            if enabled {
                "Plugin providers enabled"
            } else {
                "Plugin providers disabled"
            },
            false,
        );
        Ok(())
    }
    pub async fn set_grouped(&self, grouped: bool) -> anyhow::Result<()> {
        self.config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .group_by_repository = grouped;
        self.persist().await
    }
    pub async fn set_repository_enabled(&self, url: &str, enabled: bool) -> anyhow::Result<()> {
        {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            let repo = config
                .repositories
                .iter_mut()
                .find(|repo| repo.manifest_url == url)
                .ok_or_else(|| anyhow::anyhow!("Repository is no longer installed."))?;
            repo.enabled = enabled;
            if !enabled {
                for provider in config
                    .providers
                    .iter_mut()
                    .filter(|provider| provider.repository_url == url)
                {
                    provider.enabled = false;
                }
            }
        }
        self.invalidate_results();
        self.persist().await
    }

    pub async fn set_repository_providers_enabled(
        &self,
        url: &str,
        enabled: bool,
    ) -> anyhow::Result<()> {
        let (changed, blocked, missing) = {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            if !config
                .repositories
                .iter()
                .any(|repo| repo.manifest_url == url)
            {
                (0usize, 0usize, true)
            } else {
                let mut changed = 0usize;
                let mut blocked = 0usize;
                for provider in config
                    .providers
                    .iter_mut()
                    .filter(|provider| provider.repository_url == url)
                {
                    if enabled && !provider.manifest_enabled {
                        blocked += 1;
                        continue;
                    }
                    if provider.enabled != enabled {
                        provider.enabled = enabled;
                        changed += 1;
                    }
                }
                (changed, blocked, false)
            }
        };
        if missing {
            anyhow::bail!("Repository is no longer installed.");
        }
        if changed == 0 {
            let message = if blocked > 0 {
                "That repository does not allow its providers to be enabled."
            } else if enabled {
                "Every provider in that repository is already enabled."
            } else {
                "Every provider in that repository is already disabled."
            };
            self.set_message(message, blocked > 0);
            return Ok(());
        }
        self.invalidate_results();
        self.persist().await?;
        let message = if enabled {
            if blocked > 0 {
                format!(
                    "Enabled {changed} provider(s) in that repository. {blocked} blocked by manifest."
                )
            } else {
                format!("Enabled {changed} provider(s) in that repository.")
            }
        } else {
            format!("Disabled {changed} provider(s) in that repository.")
        };
        self.set_message(message, false);
        Ok(())
    }

    pub async fn set_all_providers_enabled(&self, enabled: bool) -> anyhow::Result<()> {
        let (changed, blocked) = {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            let mut changed = 0usize;
            let mut blocked = 0usize;
            for provider in &mut config.providers {
                if enabled && !provider.manifest_enabled {
                    blocked += 1;
                    continue;
                }
                if provider.enabled != enabled {
                    provider.enabled = enabled;
                    changed += 1;
                }
            }
            (changed, blocked)
        };
        if changed == 0 {
            let message = if blocked > 0 {
                "Providers that can be enabled are already enabled; some are blocked by manifest."
            } else if enabled {
                "All providers are already enabled."
            } else {
                "All providers are already disabled."
            };
            self.set_message(message, blocked > 0);
            return Ok(());
        }
        self.invalidate_results();
        self.persist().await?;
        let message = if enabled {
            if blocked > 0 {
                format!("Enabled {changed} provider(s). {blocked} blocked by manifest.")
            } else {
                format!("Enabled {changed} provider(s).")
            }
        } else {
            format!("Disabled {changed} provider(s).")
        };
        self.set_message(message, false);
        Ok(())
    }
    pub async fn set_provider_enabled(&self, key: &str, enabled: bool) -> anyhow::Result<()> {
        {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            let repository_url = config
                .providers
                .iter()
                .find(|provider| provider.key == key)
                .map(|provider| provider.repository_url.clone())
                .ok_or_else(|| anyhow::anyhow!("Provider is no longer installed."))?;
            let repo_enabled = config
                .repositories
                .iter()
                .any(|repo| repo.manifest_url == repository_url && repo.enabled);
            if enabled && !repo_enabled {
                anyhow::bail!("Enable its repository first.");
            }
            let provider = config
                .providers
                .iter_mut()
                .find(|provider| provider.key == key)
                .expect("provider existence was checked above");
            provider.enabled = enabled;
        }
        self.invalidate_results();
        self.persist().await?;
        self.set_status(key, if enabled { "Enabled" } else { "Disabled" }, false);
        Ok(())
    }
    pub async fn update_provider_settings(&self, key: &str, json: &str) -> anyhow::Result<()> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        if !value.is_object() {
            anyhow::bail!("Provider settings must be a JSON object.");
        }
        let settings = serde_json::to_string(&value)?;
        let existing_ref = self
            .config()
            .providers
            .iter()
            .find(|provider| provider.key == key)
            .map(|provider| provider.settings_ref.clone())
            .ok_or_else(|| anyhow::anyhow!("Provider is no longer installed."))?;
        let reference = match existing_ref {
            Some(reference) => CredentialRef::new(reference)?,
            None => provider_settings_ref(&self.profile_id, key)?,
        };
        self.credentials
            .put(
                &reference,
                SecretKind::ProviderApiKey,
                SecretValue::new(settings.as_bytes().to_vec()),
            )
            .await?;
        {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            let provider = config
                .providers
                .iter_mut()
                .find(|provider| provider.key == key)
                .ok_or_else(|| {
                    anyhow::anyhow!("Provider was removed while its settings were being saved.")
                })?;
            provider.settings = settings;
            provider.settings_ref = Some(reference.expose_id().to_owned());
        }
        self.invalidate_results();
        self.persist().await
    }

    pub async fn add_repository(&self, raw_url: &str) -> anyhow::Result<()> {
        let url = normalize_manifest_url(raw_url)?;
        if self
            .config()
            .repositories
            .iter()
            .any(|repo| repo.manifest_url == url)
        {
            anyhow::bail!("That plugin repository is already installed.");
        }
        if self.config().repositories.len() >= MAX_REPOSITORIES {
            anyhow::bail!("The repository limit has been reached.");
        }
        self.set_busy("install", true);
        let result = load_repository(&self.http, &url).await;
        match result {
            Ok(content) => {
                {
                    let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
                    config.repositories.push(PluginRepository {
                        manifest_url: url.clone(),
                        name: if content.name.trim().is_empty() {
                            fallback_name(&url)
                        } else {
                            content.name.clone()
                        },
                        version: content.version.clone(),
                        description: content.description.clone(),
                        last_updated: now_seconds(),
                        enabled: true,
                    });
                    merge_repository(&mut config, &url, content)?;
                }
                self.persist().await?;
                self.set_message("Plugin repository installed.", false);
            }
            Err(error) => {
                self.set_status(&url, &error, true);
                self.set_message(error.clone(), true);
                self.set_busy("install", false);
                return Err(anyhow::anyhow!(error));
            }
        }
        self.set_busy("install", false);
        Ok(())
    }

    pub async fn refresh_repository(&self, url: &str) -> anyhow::Result<()> {
        if !self
            .config()
            .repositories
            .iter()
            .any(|repo| repo.manifest_url == url)
        {
            anyhow::bail!("Repository is not installed.");
        }
        self.set_busy(url, true);
        self.set_status(url, "Refreshing…", false);
        match load_repository(&self.http, url).await {
            Ok(content) => {
                let retired_refs = {
                    let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
                    let previous_providers = config
                        .providers
                        .iter()
                        .filter(|provider| provider.repository_url == url)
                        .cloned()
                        .collect::<Vec<_>>();
                    if let Some(repo) = config
                        .repositories
                        .iter_mut()
                        .find(|repo| repo.manifest_url == url)
                    {
                        if !content.name.is_empty() {
                            repo.name = content.name.clone();
                        }
                        repo.version = content.version.clone();
                        repo.description = content.description.clone();
                        repo.last_updated = now_seconds();
                    }
                    merge_repository(&mut config, url, content)?;
                    let current_providers = config
                        .providers
                        .iter()
                        .filter(|provider| provider.repository_url == url)
                        .cloned()
                        .collect::<Vec<_>>();
                    retired_settings_refs(&previous_providers, &current_providers)
                };
                self.persist().await?;
                self.delete_provider_secrets(retired_refs).await;
                self.invalidate_results();
                self.set_status(url, "Up to date", false);
            }
            Err(error) => {
                self.set_status(url, &error, true);
                self.set_busy(url, false);
                return Err(anyhow::anyhow!(error));
            }
        }
        self.set_busy(url, false);
        Ok(())
    }

    pub async fn refresh_all(&self) -> anyhow::Result<()> {
        let urls = self
            .config()
            .repositories
            .into_iter()
            .map(|repo| repo.manifest_url)
            .collect::<Vec<_>>();
        let mut errors = Vec::new();
        for url in urls {
            if let Err(error) = self.refresh_repository(&url).await {
                errors.push(format!("{}: {error}", display_url(&url)));
            }
        }
        if errors.is_empty() {
            self.set_message("All plugin repositories refreshed.", false);
            Ok(())
        } else {
            let message = errors.join("; ");
            self.set_message(message.clone(), true);
            Err(anyhow::anyhow!(message))
        }
    }

    pub async fn remove_repository(&self, url: &str) -> anyhow::Result<()> {
        if url == DEFAULT_MANIFEST_URL {
            anyhow::bail!("The built-in SENZO repository cannot be removed. Disable it instead.");
        }
        let retired_refs = {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            let retired_refs = config
                .providers
                .iter()
                .filter(|provider| provider.repository_url == url)
                .filter_map(|provider| provider.settings_ref.clone())
                .filter_map(|reference| CredentialRef::new(reference).ok())
                .collect::<Vec<_>>();
            config.repositories.retain(|repo| repo.manifest_url != url);
            config
                .providers
                .retain(|provider| provider.repository_url != url);
            retired_refs
        };
        self.invalidate_results();
        self.persist().await?;
        self.delete_provider_secrets(retired_refs).await;
        self.set_message("Plugin repository removed.", false);
        Ok(())
    }

    pub async fn test_provider(&self, key: &str) -> anyhow::Result<()> {
        let provider = self
            .config()
            .providers
            .into_iter()
            .find(|provider| provider.key == key)
            .ok_or_else(|| anyhow::anyhow!("Provider is no longer installed."))?;
        self.set_busy(key, true);
        self.set_status(key, "Downloading and checking script…", false);
        let result = async {
            let script = fetch_script(&self.http, &provider.source_url).await?;
            let settings = valid_settings(&provider.settings);
            let key = provider.key.clone();
            tokio::task::spawn_blocking(move || plugin_runtime::validate(&key, &script, &settings))
                .await
                .map_err(|_| "Plugin sandbox worker failed.".to_owned())??;
            Ok::<(), String>(())
        }
        .await;
        self.set_busy(key, false);
        match result {
            Ok(()) => {
                self.set_status(key, "Ready · getStreams exported", false);
                self.set_message("Provider script passed sandbox validation.", false);
                Ok(())
            }
            Err(error) => {
                self.set_status(key, &error, true);
                self.set_message(error.clone(), true);
                Err(anyhow::anyhow!(error))
            }
        }
    }

    pub async fn run_query(&self, query: ProviderQuery) -> (Vec<PluginStream>, bool) {
        let config = self.config();
        if !config.enabled {
            return (Vec::new(), false);
        }
        let providers = config
            .providers
            .into_iter()
            .filter(|provider| {
                provider.enabled
                    && provider.supports_type(&query.media_type)
                    && config
                        .repositories
                        .iter()
                        .any(|repo| repo.manifest_url == provider.repository_url && repo.enabled)
            })
            .collect::<Vec<_>>();
        let cache_key = format!(
            "{}:{}:{}:{}",
            query.tmdb_id,
            query.media_type,
            query.season.unwrap_or_default(),
            query.episode.unwrap_or_default()
        );
        if let Some((_at, value)) = self
            .results
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&cache_key)
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(180))
            .cloned()
        {
            return (value, false);
        }

        let deadline = Instant::now() + Duration::from_secs(25);
        let mut set = tokio::task::JoinSet::new();
        let mut streams = Vec::new();
        let mut seen = HashSet::new();
        let mut timed_out = false;

        fn collect_provider_streams(
            streams: &mut Vec<PluginStream>,
            seen: &mut HashSet<String>,
            provider_streams: Vec<PluginStream>,
        ) {
            for stream in provider_streams
                .into_iter()
                .filter(PluginStream::is_playable)
            {
                let identity = stream
                    .info_hash
                    .clone()
                    .or_else(|| stream.url.clone())
                    .unwrap_or_default();
                if !identity.is_empty() && seen.insert(identity) {
                    streams.push(stream);
                }
                if streams.len() >= 160 {
                    break;
                }
            }
        }

        for provider in providers.into_iter().take(64) {
            if Instant::now() >= deadline || streams.len() >= 160 {
                timed_out = Instant::now() >= deadline;
                break;
            }
            while set.len() >= 6 {
                if let Some(result) = set.join_next().await {
                    if let Ok(Some((_key, provider_streams))) = result {
                        collect_provider_streams(&mut streams, &mut seen, provider_streams);
                    }
                } else {
                    break;
                }
                if streams.len() >= 160 {
                    break;
                }
            }
            if streams.len() >= 160 {
                break;
            }
            let this = self.clone();
            let request = query.clone();
            set.spawn(async move {
                this.set_status(&provider.key, "Searching...", false);
                let key = provider.key.clone();
                let name = provider.name.clone();
                let settings = valid_settings(&provider.settings);
                let outcome = tokio::time::timeout(Duration::from_secs(15), async {
                    let script = this.script(&provider).await?;
                    let exec = tokio::task::spawn_blocking(move || {
                        plugin_runtime::execute(&key, &name, &script, &settings, &request)
                    })
                    .await
                    .map_err(|_| "Plugin worker failed".to_owned())?;
                    Ok::<_, String>(exec)
                })
                .await;

                match outcome {
                    Ok(Ok(result)) if result.error.is_none() => {
                        let count = result.streams.iter().filter(|s| s.is_playable()).count();
                        this.set_status(&provider.key, &format!("{count} result(s)"), false);
                        Some((provider.key.clone(), result.streams))
                    }
                    Ok(Ok(result)) => {
                        this.set_status(
                            &provider.key,
                            &result.error.unwrap_or_else(|| "No result".to_owned()),
                            true,
                        );
                        None
                    }
                    Ok(Err(error)) => {
                        this.set_status(&provider.key, &error, true);
                        None
                    }
                    Err(_) => {
                        this.set_status(&provider.key, "Timed out", true);
                        None
                    }
                }
            });
        }

        while !set.is_empty() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                timed_out = true;
                break;
            }
            match tokio::time::timeout(remaining, set.join_next()).await {
                Ok(Some(Ok(Some((_key, provider_streams))))) => {
                    collect_provider_streams(&mut streams, &mut seen, provider_streams);
                }
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(_) => {
                    timed_out = true;
                    break;
                }
            }
            if streams.len() >= 160 {
                break;
            }
        }
        // Remaining tasks are aborted on drop; we keep partial results.
        drop(set);
        if timed_out {
            let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
            for entry in status.values_mut() {
                if entry.message == "Searching..." {
                    entry.message = "Timed out".to_owned();
                    entry.error = true;
                    entry.checked_at = Some(chrono::Utc::now().timestamp());
                }
            }
        }

        self.results
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(cache_key, (Instant::now(), streams.clone()));
        (streams, timed_out)
    }

    async fn script(&self, provider: &PluginProvider) -> Result<String, String> {
        if let Some((at, script)) = self
            .scripts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&provider.source_url)
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(600))
            .cloned()
        {
            let _ = at;
            return Ok(script);
        }
        let script = fetch_script(&self.http, &provider.source_url).await?;
        let mut cache = self.scripts.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(
            provider.source_url.clone(),
            (Instant::now(), script.clone()),
        );
        Ok(script)
    }
}

fn repair_config(config: &mut PluginsConfig) {
    config
        .repositories
        .retain(|repo| !repo.manifest_url.trim().is_empty());
    if !config
        .repositories
        .iter()
        .any(|repo| repo.manifest_url == DEFAULT_MANIFEST_URL)
    {
        config.repositories.push(PluginRepository::default());
    }
    config
        .providers
        .retain(|provider| !provider.key.is_empty() && !provider.source_url.is_empty());
    config.providers.truncate(MAX_PROVIDERS);
}
fn normalize_type(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "series" | "show" | "tvseries" | "tv series" => "tv".to_owned(),
        "movies" | "film" | "films" => "movie".to_owned(),
        value => value.to_owned(),
    }
}
fn fallback_name(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|url| {
            url.path_segments()
                .and_then(|mut it| it.rfind(|p| !p.is_empty()).map(str::to_owned))
        })
        .unwrap_or_else(|| "Plugin repository".to_owned())
}
fn display_url(url: &str) -> String {
    Url::parse(url)
        .ok()
        .map(|url| {
            format!(
                "{}://{}{}",
                url.scheme(),
                url.host_str().unwrap_or("unknown"),
                url.path()
            )
        })
        .unwrap_or_else(|| "plugin repository".to_owned())
}
fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|v| v.as_secs())
        .unwrap_or_default()
}

fn apply_repository_providers_enabled(
    config: &mut PluginsConfig,
    url: &str,
    enabled: bool,
) -> (usize, usize, bool) {
    if !config
        .repositories
        .iter()
        .any(|repo| repo.manifest_url == url)
    {
        return (0, 0, true);
    }
    let mut changed = 0usize;
    let mut blocked = 0usize;
    for provider in config
        .providers
        .iter_mut()
        .filter(|provider| provider.repository_url == url)
    {
        if enabled && !provider.manifest_enabled {
            blocked += 1;
            continue;
        }
        if provider.enabled != enabled {
            provider.enabled = enabled;
            changed += 1;
        }
    }
    (changed, blocked, false)
}

fn apply_all_providers_enabled(config: &mut PluginsConfig, enabled: bool) -> (usize, usize) {
    let mut changed = 0usize;
    let mut blocked = 0usize;
    for provider in &mut config.providers {
        if enabled && !provider.manifest_enabled {
            blocked += 1;
            continue;
        }
        if provider.enabled != enabled {
            provider.enabled = enabled;
            changed += 1;
        }
    }
    (changed, blocked)
}
fn retired_settings_refs(
    previous: &[PluginProvider],
    current: &[PluginProvider],
) -> Vec<CredentialRef> {
    let current_refs = current
        .iter()
        .filter_map(|provider| provider.settings_ref.as_deref())
        .collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    previous
        .iter()
        .filter_map(|provider| provider.settings_ref.as_deref())
        .filter(|reference| !current_refs.contains(reference) && seen.insert(*reference))
        .filter_map(|reference| CredentialRef::new(reference.to_owned()).ok())
        .collect()
}

fn redacted_config(config: &PluginsConfig) -> PluginsConfig {
    let mut persisted = config.clone();
    for provider in &mut persisted.providers {
        provider.settings = "{}".to_owned();
    }
    persisted
}

fn provider_settings_ref(profile_id: &str, provider_key: &str) -> anyhow::Result<CredentialRef> {
    let digest = Sha256::digest(format!("{profile_id}:{provider_key}").as_bytes());
    Ok(CredentialRef::new(format!(
        "plugin-settings/{}",
        hex::encode(digest)
    ))?)
}

fn valid_settings(value: &str) -> String {
    serde_json::from_str::<serde_json::Value>(value)
        .ok()
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::to_string(&v).ok())
        .unwrap_or_else(|| "{}".to_owned())
}
fn normalize_manifest_url(raw: &str) -> anyhow::Result<String> {
    let value = raw.trim();
    if value.is_empty() {
        anyhow::bail!("Enter a plugin repository URL.");
    }
    let normalized = if value.starts_with("stremio://") {
        value.replacen("stremio://", "https://", 1)
    } else if value.contains("://") {
        value.to_owned()
    } else {
        format!("https://{value}")
    };
    let parsed =
        SafeHttp::validate_url(&normalized).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    Ok(parsed.to_string())
}
fn clean_strings(values: impl IntoIterator<Item = String>, default: &[&str]) -> Vec<String> {
    let mut result = values
        .into_iter()
        .map(|v| normalize_type(&v))
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>();
    result.sort();
    result.dedup();
    if result.is_empty() {
        default.iter().map(|v| (*v).to_owned()).collect()
    } else {
        result
    }
}
fn value_text(value: Option<&serde_json::Value>) -> String {
    match value {
        Some(serde_json::Value::String(v)) => v.clone(),
        Some(v) if v.is_number() || v.is_boolean() => v.to_string(),
        _ => String::new(),
    }
}
fn normalize_scraper(value: serde_json::Value) -> Option<RawScraper> {
    serde_json::from_value(value).ok()
}
fn merge_repository(
    config: &mut PluginsConfig,
    url: &str,
    content: RepositoryContent,
) -> anyhow::Result<()> {
    let old = config
        .providers
        .iter()
        .filter(|p| p.repository_url == url)
        .map(|p| (p.key.clone(), p.clone()))
        .collect::<HashMap<_, _>>();
    config.providers.retain(|p| p.repository_url != url);
    let mut seen = HashSet::new();
    for (base, scraper) in content.providers {
        let key = format!("{url}#{}", scraper.id);
        if !seen.insert(key.clone()) {
            continue;
        }
        let source = Url::parse(&base)?.join(&scraper.filename)?;
        let source =
            SafeHttp::validate_url(source.as_str()).map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let previous = old.get(&key);
        config.providers.push(PluginProvider {
            key: key.clone(),
            id: scraper.id,
            repository_url: url.to_owned(),
            name: scraper.name,
            description: scraper.description,
            version: scraper.version,
            filename: scraper.filename,
            source_url: source.to_string(),
            supported_types: scraper.types,
            enabled: previous.map(|p| p.enabled).unwrap_or(scraper.enabled),
            manifest_enabled: scraper.enabled,
            has_settings: scraper.has_settings,
            settings: previous
                .map(|p| p.settings.clone())
                .unwrap_or_else(|| "{}".to_owned()),
            settings_ref: previous.and_then(|p| p.settings_ref.clone()),
            logo: scraper.logo,
            languages: scraper.languages,
            formats: scraper.formats,
        });
    }
    config.providers.truncate(MAX_PROVIDERS);
    Ok(())
}

async fn load_repository(http: &SafeHttp, root_url: &str) -> Result<RepositoryContent, String> {
    let mut level = vec![(0usize, root_url.to_owned())];
    let mut visited = HashSet::new();
    let mut content = RepositoryContent::default();
    while let Some((depth, url)) = level.pop() {
        if !visited.insert(url.clone()) || visited.len() > 24 {
            continue;
        }
        let body = fetch_text(http, &url, MAX_MANIFEST_BYTES).await?;
        let value: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| format!("Invalid plugin manifest: {e}"))?;
        match value {
            serde_json::Value::Array(items) => {
                for item in items {
                    if let Some(scraper) = normalize_scraper(item) {
                        add_scraper(&mut content, &url, scraper);
                    }
                }
            }
            serde_json::Value::Object(_) => {
                let manifest: RawManifest = serde_json::from_value(value).unwrap_or_default();
                if content.name.is_empty() {
                    content.name = manifest.name.unwrap_or_default();
                }
                if content.version.is_empty() {
                    content.version = value_text(manifest.version.as_ref());
                }
                if content.description.is_empty() {
                    content.description = manifest.description.unwrap_or_default();
                }
                for scraper in manifest.scrapers {
                    add_scraper(&mut content, &url, scraper);
                }
                if depth < 2 {
                    for list in manifest.plugin_lists.into_iter().rev() {
                        let next = Url::parse(&url)
                            .and_then(|base| base.join(&list))
                            .map_err(|_| "Invalid plugin list URL.".to_owned())?;
                        SafeHttp::validate_url(next.as_str()).map_err(|e| e.to_string())?;
                        level.push((depth + 1, next.to_string()));
                    }
                }
            }
            _ => {}
        }
    }
    if content.providers.is_empty() {
        return Err("This repository declares no usable providers.".to_owned());
    }
    Ok(content)
}
fn add_scraper(content: &mut RepositoryContent, base: &str, raw: RawScraper) {
    let name = raw
        .name
        .clone()
        .or(raw.internal_name.clone())
        .unwrap_or_default()
        .trim()
        .to_owned();
    let filename = raw
        .filename
        .clone()
        .or(raw.url.clone())
        .unwrap_or_default()
        .trim()
        .to_owned();
    if name.is_empty() || filename.is_empty() {
        return;
    }
    let id = raw
        .id
        .clone()
        .or(raw.internal_name.clone())
        .unwrap_or_else(|| name.clone());
    let types = clean_strings(
        raw.supported_types.into_iter().chain(raw.tv_types),
        &["movie", "tv"],
    );
    let languages = match raw.content_language {
        Some(serde_json::Value::Array(items)) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        Some(serde_json::Value::String(v)) if !v.trim().is_empty() => vec![v],
        _ => raw.language.into_iter().collect(),
    };
    content.providers.push((
        base.to_owned(),
        ManifestProvider {
            id,
            name,
            description: raw.description.unwrap_or_default(),
            version: value_text(raw.version.as_ref()),
            filename,
            types,
            enabled: raw
                .enabled
                .or_else(|| raw.status.map(|v| v != 0))
                .unwrap_or(true),
            has_settings: raw.has_settings.unwrap_or(false),
            logo: raw.logo.or(raw.icon_url).unwrap_or_default(),
            languages,
            formats: raw.formats,
        },
    ));
}
async fn fetch_text(http: &SafeHttp, url: &str, limit: usize) -> Result<String, String> {
    let fetched = http.get_text(url, limit).await.map_err(|e| match e {
        NetError::TooLarge => "Plugin response is larger than the allowed limit.".to_owned(),
        NetError::ContentType => "Plugin response had an unsupported content type.".to_owned(),
        NetError::PrivateAddress => {
            "Plugin URLs cannot target private or local addresses.".to_owned()
        }
        NetError::NotHttps => "Plugin repositories and scripts must use HTTPS.".to_owned(),
        _ => format!("Could not fetch plugin document: {e}"),
    })?;
    Ok(fetched.body)
}
async fn fetch_script(http: &SafeHttp, url: &str) -> Result<String, String> {
    fetch_text(http, url, MAX_SCRIPT_BYTES).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_nuvio_content_types() {
        assert_eq!(normalize_type("TvSeries"), "tv");
        assert_eq!(normalize_type("Movies"), "movie");
        assert_eq!(normalize_type("anime"), "anime");
    }
    #[test]
    fn normalizes_only_https_manifest_urls() {
        assert!(normalize_manifest_url("http://example.com/manifest.json").is_err());
        assert!(normalize_manifest_url("https://127.0.0.1/manifest.json").is_err());
        assert!(normalize_manifest_url("example.com/manifest.json").is_ok());
    }
    #[test]
    fn settings_must_be_objects() {
        assert_eq!(valid_settings(r#"{"token":"x"}"#), r#"{"token":"x"}"#);
        assert_eq!(valid_settings(r#"["not","an","object"]"#), "{}");
    }

    #[test]
    fn provider_settings_refs_are_stable_and_do_not_expose_provider_urls() {
        let first =
            provider_settings_ref("profile-a", "https://example.com/repo#provider").unwrap();
        let second =
            provider_settings_ref("profile-a", "https://example.com/repo#provider").unwrap();
        let other_profile =
            provider_settings_ref("profile-b", "https://example.com/repo#provider").unwrap();
        assert_eq!(first, second);
        assert_ne!(first, other_profile);
        assert!(!first.expose_id().contains("example.com"));
    }

    #[test]
    fn removed_or_replaced_providers_retire_their_secret_refs() {
        let previous = vec![
            PluginProvider {
                key: "old".to_owned(),
                settings_ref: Some("plugin-settings/old".to_owned()),
                ..Default::default()
            },
            PluginProvider {
                key: "kept".to_owned(),
                settings_ref: Some("plugin-settings/kept".to_owned()),
                ..Default::default()
            },
        ];
        let current = vec![PluginProvider {
            key: "kept".to_owned(),
            settings_ref: Some("plugin-settings/kept".to_owned()),
            ..Default::default()
        }];
        let retired = retired_settings_refs(&previous, &current);
        assert_eq!(retired.len(), 1);
        assert_eq!(retired[0].expose_id(), "plugin-settings/old");
    }

    #[test]
    fn database_config_redacts_provider_credentials() {
        let mut config = PluginsConfig::default();
        let mut provider = PluginProvider::default();
        provider.key = "repo#provider".to_owned();
        provider.settings = r#"{"apiKey":"top-secret-token"}"#.to_owned();
        provider.settings_ref = Some("plugin-settings/opaque-reference".to_owned());
        config.providers.push(provider);

        let persisted = serde_json::to_string(&redacted_config(&config)).unwrap();
        assert!(persisted.contains(r#""settings":"{}""#));
        assert!(persisted.contains("plugin-settings/opaque-reference"));
        assert!(!persisted.contains("top-secret-token"));
        assert_eq!(
            config.providers[0].settings,
            r#"{"apiKey":"top-secret-token"}"#
        );
    }

    #[test]
    fn bulk_enable_repository_respects_manifest_disabled_providers() {
        let mut config = PluginsConfig::default();
        config.repositories.push(PluginRepository {
            manifest_url: "https://repo.example/manifest.json".to_owned(),
            name: "Repo".to_owned(),
            version: "1".to_owned(),
            description: String::new(),
            last_updated: 0,
            enabled: true,
        });
        config.providers.push(PluginProvider {
            key: "a".to_owned(),
            repository_url: "https://repo.example/manifest.json".to_owned(),
            name: "A".to_owned(),
            manifest_enabled: true,
            enabled: false,
            ..Default::default()
        });
        config.providers.push(PluginProvider {
            key: "b".to_owned(),
            repository_url: "https://repo.example/manifest.json".to_owned(),
            name: "B".to_owned(),
            manifest_enabled: false,
            enabled: false,
            ..Default::default()
        });

        let (changed, blocked, missing) = apply_repository_providers_enabled(
            &mut config,
            "https://repo.example/manifest.json",
            true,
        );
        assert!(!missing);
        assert_eq!(changed, 1);
        assert_eq!(blocked, 1);
        assert!(config.providers[0].enabled);
        assert!(!config.providers[1].enabled);
    }

    #[test]
    fn bulk_disable_all_providers_disables_everything() {
        let mut config = PluginsConfig::default();
        config.providers.push(PluginProvider {
            key: "a".to_owned(),
            enabled: true,
            manifest_enabled: true,
            ..Default::default()
        });
        config.providers.push(PluginProvider {
            key: "b".to_owned(),
            enabled: true,
            manifest_enabled: false,
            ..Default::default()
        });
        let (changed, blocked) = apply_all_providers_enabled(&mut config, false);
        assert_eq!(changed, 2);
        assert_eq!(blocked, 0);
        assert!(config.providers.iter().all(|p| !p.enabled));
    }
}
