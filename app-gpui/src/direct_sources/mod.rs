//! GPUI-facing, UI-neutral Direct Sources host.
//! Reuses the same bounded HTTPS fetchers, parser, discovery and provider
//! implementations as the Slint client without importing Slint types.

pub mod archive;
pub mod commons;
pub mod custom;
pub mod discover;
pub mod matching;
pub mod net;
pub mod types;

use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use self::{
    net::{NetError, SafeHttp},
    types::{
        CustomSourceConfig, CustomSourceKind, DirectRequest, DirectSourcesConfig, DirectStream,
        DiscoveryCandidate, ProviderHealth,
    },
};

const SETTING_PREFIX: &str = "gpui.direct_sources.";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DirectSourcesStatus {
    pub message: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DirectSourcesSnapshot {
    pub config: DirectSourcesConfig,
    pub health: Vec<(String, ProviderHealth)>,
    pub discoveries: Vec<DiscoveryCandidate>,
    pub status: DirectSourcesStatus,
}

#[derive(Clone)]
pub struct DirectSourcesService {
    profile_id: Arc<String>,
    http: SafeHttp,
    config: Arc<Mutex<DirectSourcesConfig>>,
    health: Arc<Mutex<std::collections::HashMap<String, ProviderHealth>>>,
    discoveries: Arc<Mutex<Vec<DiscoveryCandidate>>>,
    status: Arc<Mutex<DirectSourcesStatus>>,
}

impl DirectSourcesService {
    pub async fn load(profile_id: impl Into<String>) -> anyhow::Result<Self> {
        let profile_id = profile_id.into();
        let key = format!("{SETTING_PREFIX}{profile_id}");
        let raw = senzo_storage::db::get_setting(&key).await?;
        let mut config = raw
            .as_deref()
            .and_then(|value| serde_json::from_str::<DirectSourcesConfig>(value).ok())
            .unwrap_or_default();
        config.ensure_builtin_defaults();
        let service = Self {
            profile_id: Arc::new(profile_id),
            http: SafeHttp::new(),
            config: Arc::new(Mutex::new(config)),
            health: Arc::new(Mutex::new(std::collections::HashMap::new())),
            discoveries: Arc::new(Mutex::new(Vec::new())),
            status: Arc::new(Mutex::new(DirectSourcesStatus {
                message: "Direct Sources ready".to_owned(),
                error: None,
            })),
        };
        service.seed_health();
        Ok(service)
    }

    fn seed_health(&self) {
        let config = self.config();
        let mut health = self.health.lock().unwrap_or_else(PoisonError::into_inner);
        for definition in types::builtin_definitions() {
            health
                .entry(definition.id.to_owned())
                .or_insert(ProviderHealth {
                    status: "Not checked".to_owned(),
                    checked_at: None,
                });
        }
        for source in config.custom {
            health.entry(source.id).or_insert(ProviderHealth {
                status: "Not checked".to_owned(),
                checked_at: None,
            });
        }
    }

    pub fn snapshot(&self) -> DirectSourcesSnapshot {
        let mut health = self
            .health
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect::<Vec<_>>();
        health.sort_by(|a, b| a.0.cmp(&b.0));
        DirectSourcesSnapshot {
            config: self.config(),
            health,
            discoveries: self
                .discoveries
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            status: self
                .status
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        }
    }

    fn config(&self) -> DirectSourcesConfig {
        self.config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_status(&self, message: impl Into<String>, error: Option<String>) {
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) = DirectSourcesStatus {
            message: message.into(),
            error,
        };
    }

    fn set_health(&self, id: &str, status: impl Into<String>) {
        self.health
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                id.to_owned(),
                ProviderHealth {
                    status: status.into(),
                    checked_at: Some(chrono::Utc::now().timestamp()),
                },
            );
    }

    async fn persist(&self) -> anyhow::Result<()> {
        let value = serde_json::to_string(&self.config())?;
        let key = format!("{SETTING_PREFIX}{}", self.profile_id);
        senzo_storage::db::set_setting(&key, &value).await?;
        Ok(())
    }

    pub async fn set_master(&self, enabled: bool) -> anyhow::Result<()> {
        self.config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .enabled = enabled;
        self.persist().await?;
        self.set_status(
            if enabled {
                "Direct Sources enabled"
            } else {
                "Direct Sources disabled"
            },
            None,
        );
        Ok(())
    }

    pub async fn toggle_provider(&self, id: &str, enabled: bool) -> anyhow::Result<()> {
        let changed = {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            if config.set_builtin_enabled(id, enabled) {
                true
            } else if let Some(source) = config.custom.iter_mut().find(|source| source.id == id) {
                source.enabled = enabled;
                true
            } else {
                false
            }
        };
        if !changed {
            anyhow::bail!("That Direct Source no longer exists.");
        }
        self.persist().await?;
        self.set_status(
            if enabled {
                "Provider enabled"
            } else {
                "Provider disabled"
            },
            None,
        );
        Ok(())
    }

    pub async fn save_custom(
        &self,
        id: Option<&str>,
        name: &str,
        url: &str,
        kind: CustomSourceKind,
        content_types: Vec<String>,
        formats: Vec<String>,
        enabled: bool,
    ) -> anyhow::Result<String> {
        let name = name.trim();
        if name.is_empty() {
            anyhow::bail!("Give the source a name.");
        }
        let parsed = SafeHttp::validate_url(url.trim())
            .map_err(|error| anyhow::anyhow!(direct_error(&error)))?;
        if parsed.scheme() != "https" {
            anyhow::bail!("Only HTTPS sources are allowed.");
        }
        let id = id
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("custom-{}", Uuid::new_v4()));
        let source = CustomSourceConfig {
            id: id.clone(),
            name: name.to_owned(),
            url: parsed.to_string(),
            kind,
            content_types: clean_labels(content_types, &["movie", "series"]),
            formats: clean_labels(formats, &["m3u8", "mp4"]),
            enabled,
        };
        {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(existing) = config.custom.iter_mut().find(|item| item.id == id) {
                *existing = source;
            } else {
                config.custom.push(source);
            }
        }
        self.persist().await?;
        self.set_health(&id, "Not checked");
        self.set_status(
            "Custom source saved. Validate it before relying on its results.",
            None,
        );
        Ok(id)
    }

    pub async fn remove_custom(&self, id: &str) -> anyhow::Result<()> {
        let removed = {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            let before = config.custom.len();
            config.custom.retain(|item| item.id != id);
            before != config.custom.len()
        };
        if !removed {
            anyhow::bail!("That custom source no longer exists.");
        }
        self.health
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        self.persist().await?;
        self.set_status("Custom source removed", None);
        Ok(())
    }

    pub async fn validate_provider(&self, id: &str) -> anyhow::Result<String> {
        self.set_health(id, "Checking…");
        let config = self.config();
        let result = if let Some(source) = config.custom_source(id) {
            custom::validate(&self.http, source)
                .await
                .map_err(anyhow::Error::msg)?
        } else {
            match id {
                types::INTERNET_ARCHIVE => archive::validate(&self.http)
                    .await
                    .map_err(|e| anyhow::anyhow!(direct_error(&e)))?,
                types::WIKIMEDIA_COMMONS => commons::validate(&self.http)
                    .await
                    .map_err(|e| anyhow::anyhow!(direct_error(&e)))?,
                _ => anyhow::bail!("Unknown Direct Source provider."),
            }
        };
        self.set_health(id, format!("Ready · {result}"));
        self.set_status(format!("{id} is reachable"), None);
        Ok(result)
    }

    pub async fn discover_domain(&self, domain: &str) -> anyhow::Result<Vec<DiscoveryCandidate>> {
        let results = discover::discover(&self.http, domain)
            .await
            .map_err(|error| anyhow::anyhow!(direct_error(&error)))?;
        *self
            .discoveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = results.clone();
        self.set_status(
            format!("Discovery found {} reviewable candidate(s).", results.len()),
            None,
        );
        Ok(results)
    }

    pub async fn add_discovery(&self, id: &str) -> anyhow::Result<String> {
        let candidate = self
            .discoveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|candidate| candidate.id == id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("That discovery result is no longer available."))?;
        let kind = candidate.kind.ok_or_else(|| {
            anyhow::anyhow!("This result is not a supported declarative provider format.")
        })?;
        SafeHttp::validate_url(&candidate.url)
            .map_err(|error| anyhow::anyhow!(direct_error(&error)))?;
        let id = self
            .save_custom(
                None,
                &candidate.name,
                &candidate.url,
                kind,
                candidate
                    .content_types
                    .split(',')
                    .map(str::to_owned)
                    .collect(),
                candidate.formats.split(',').map(str::to_owned).collect(),
                true,
            )
            .await?;
        self.set_status(
            "Discovered source added. No remote code was executed.",
            None,
        );
        Ok(id)
    }

    pub async fn resolve(&self, request: &DirectRequest) -> Vec<DirectStream> {
        let config = self.config();
        if !config.enabled {
            return Vec::new();
        }
        let mut streams = Vec::new();
        if config.builtin_enabled(types::INTERNET_ARCHIVE) {
            match archive::resolve(&self.http, request).await {
                Ok(mut items) => streams.append(&mut items),
                Err(error) => self.set_health(
                    types::INTERNET_ARCHIVE,
                    format!("Error · {}", direct_error(&error)),
                ),
            }
        }
        if config.builtin_enabled(types::WIKIMEDIA_COMMONS) {
            match commons::resolve(&self.http, request).await {
                Ok(mut items) => streams.append(&mut items),
                Err(error) => self.set_health(
                    types::WIKIMEDIA_COMMONS,
                    format!("Error · {}", direct_error(&error)),
                ),
            }
        }
        for source in config.enabled_custom_sources() {
            match custom::resolve(&self.http, request, source).await {
                Ok(mut items) => {
                    self.set_health(&source.id, format!("Ready · {} result(s)", items.len()));
                    streams.append(&mut items);
                }
                Err(error) => {
                    self.set_health(&source.id, format!("Error · {}", direct_error(&error)))
                }
            }
            if streams.len() >= 48 {
                break;
            }
        }
        streams.truncate(48);
        streams
    }
}

fn clean_labels(values: Vec<String>, defaults: &[&str]) -> Vec<String> {
    let mut labels = values
        .into_iter()
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty() && v.len() <= 32)
        .collect::<Vec<_>>();
    labels.sort();
    labels.dedup();
    if labels.is_empty() {
        defaults.iter().map(|v| (*v).to_owned()).collect()
    } else {
        labels
    }
}

fn direct_error(error: &NetError) -> String {
    match error {
        NetError::NotHttps => "Only HTTPS sources are allowed".to_owned(),
        NetError::InvalidUrl => "The source URL is invalid".to_owned(),
        NetError::PrivateAddress => "Private and loopback addresses are blocked".to_owned(),
        NetError::Timeout => "The source timed out".to_owned(),
        NetError::Status(code) => format!("The source returned HTTP {code}"),
        NetError::TooLarge => "The source response is too large".to_owned(),
        NetError::ContentType => "The source format is not supported".to_owned(),
        NetError::Request => "The source could not be reached".to_owned(),
        NetError::UnsafeRedirect => "The source redirected to an unsafe address".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_bounded_normalized_and_deduplicated() {
        assert_eq!(
            clean_labels(
                vec![" Movie ".into(), "movie".into(), "".into()],
                &["series"]
            ),
            vec!["movie"]
        );
    }

    #[test]
    fn custom_source_urls_require_https_and_public_hosts() {
        assert!(SafeHttp::validate_url("http://example.com/list.m3u").is_err());
        assert!(SafeHttp::validate_url("https://127.0.0.1/list.m3u").is_err());
        assert!(SafeHttp::validate_url("https://example.com/list.m3u").is_ok());
    }

    #[test]
    fn defaults_include_only_the_vetted_public_domain_providers() {
        let config = DirectSourcesConfig::default();
        assert!(config.enabled);
        assert!(config.builtin_enabled(types::INTERNET_ARCHIVE));
        assert!(config.builtin_enabled(types::WIKIMEDIA_COMMONS));
        assert!(config.custom.is_empty());
    }
}
