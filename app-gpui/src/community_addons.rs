use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::Deserialize;

const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const PAGE_SIZE: u32 = 25;
const RISING_SEARCH_LIMIT: u32 = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AddonSort {
    Rising,
    Stars,
    Newest,
}

impl AddonSort {
    pub const ALL: [Self; 3] = [Self::Rising, Self::Stars, Self::Newest];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Rising => "Rising",
            Self::Stars => "Most starred",
            Self::Newest => "Newest",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommunityAddonFilters {
    pub sort: AddonSort,
    pub category: Option<String>,
    pub query: Option<String>,
    pub include_nsfw: bool,
    pub page: u32,
}

impl Default for CommunityAddonFilters {
    fn default() -> Self {
        Self {
            sort: AddonSort::Rising,
            category: None,
            query: None,
            include_nsfw: false,
            page: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommunityAddon {
    pub name: String,
    pub description: String,
    pub manifest_url: String,
    pub logo: Option<String>,
    pub version: String,
    pub resource_types: Vec<String>,
    pub categories: Vec<String>,
    pub stars: u64,
    pub recent_stars: Option<u64>,
    pub adult: bool,
    pub configurable: bool,
    pub configuration_required: bool,
    pub configuration_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommunityAddonPage {
    pub addons: Vec<CommunityAddon>,
    pub has_next_page: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiAddonPage {
    addons: Vec<ApiAddon>,
    #[serde(default)]
    pagination: Option<ApiPagination>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiAddon {
    manifest_url: String,
    manifest: ApiManifest,
    #[serde(default)]
    stars: u64,
    #[serde(default)]
    recent_stars: Option<u64>,
    #[serde(default)]
    categories: Vec<ApiCategory>,
    #[serde(default)]
    configure_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiManifest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    logo: Option<String>,
    #[serde(default)]
    types: Vec<String>,
    #[serde(default)]
    behavior_hints: ApiBehaviorHints,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiBehaviorHints {
    #[serde(default)]
    configurable: bool,
    #[serde(default)]
    configuration_required: bool,
    #[serde(default)]
    adult: bool,
}

#[derive(Debug, Deserialize)]
struct ApiCategory {
    name: String,
    slug: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiPagination {
    has_next_page: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum CommunityAddonError {
    #[error("community endpoint URL is invalid")]
    InvalidEndpoint,
    #[error("community endpoint is unavailable")]
    Unavailable,
    #[error("community endpoint returned invalid data")]
    InvalidResponse,
    #[error("addon configuration URL is not trusted")]
    UntrustedConfigurationUrl,
}

#[derive(Clone)]
pub struct CommunityAddonClient {
    endpoint: url::Url,
    client: reqwest::Client,
}

impl CommunityAddonClient {
    pub fn new(endpoint: &str) -> Result<Self, CommunityAddonError> {
        let mut endpoint =
            url::Url::parse(endpoint).map_err(|_| CommunityAddonError::InvalidEndpoint)?;
        if endpoint.scheme() != "https" && endpoint.host_str() != Some("localhost") {
            return Err(CommunityAddonError::InvalidEndpoint);
        }
        if !endpoint.path().ends_with('/') {
            let path = format!("{}/", endpoint.path());
            endpoint.set_path(&path);
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent("SENZO/1")
            .build()
            .map_err(|_| CommunityAddonError::Unavailable)?;
        Ok(Self { endpoint, client })
    }

    pub async fn fetch(
        &self,
        filters: &CommunityAddonFilters,
    ) -> Result<Arc<CommunityAddonPage>, CommunityAddonError> {
        let endpoint = build_request_url(&self.endpoint, filters)?;
        let response = self
            .client
            .get(endpoint)
            .send()
            .await
            .map_err(|_| CommunityAddonError::Unavailable)?;
        if !response.status().is_success() {
            return Err(CommunityAddonError::Unavailable);
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
        {
            return Err(CommunityAddonError::InvalidResponse);
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|_| CommunityAddonError::InvalidResponse)?;
        let page = parse_community_page(&bytes, filters)?;
        Ok(Arc::new(page))
    }
}

fn build_request_url(
    base: &url::Url,
    filters: &CommunityAddonFilters,
) -> Result<url::Url, CommunityAddonError> {
    let rising = filters.sort == AddonSort::Rising;
    let mut endpoint = base
        .join(if rising { "rising" } else { "addons" })
        .map_err(|_| CommunityAddonError::InvalidEndpoint)?;
    {
        let mut query = endpoint.query_pairs_mut();
        if rising {
            let limit = if filters.query.is_some() {
                RISING_SEARCH_LIMIT
            } else {
                PAGE_SIZE
            };
            query.append_pair("limit", &limit.to_string());
        } else {
            query
                .append_pair("page", &filters.page.max(1).to_string())
                .append_pair("limit", &PAGE_SIZE.to_string())
                .append_pair(
                    "sort_by",
                    match filters.sort {
                        AddonSort::Stars => "stars",
                        AddonSort::Newest | AddonSort::Rising => "createdAt",
                    },
                )
                .append_pair("order", "desc");
            if let Some(search) = filters.query.as_deref() {
                query.append_pair("search", search);
            }
        }
        if let Some(category) = filters.category.as_deref() {
            query.append_pair("category", category);
        }
        if !filters.include_nsfw {
            query.append_pair("nsfw", "exclude");
        }
    }
    Ok(endpoint)
}

fn parse_community_page(
    bytes: &[u8],
    filters: &CommunityAddonFilters,
) -> Result<CommunityAddonPage, CommunityAddonError> {
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err(CommunityAddonError::InvalidResponse);
    }
    let response: ApiAddonPage =
        serde_json::from_slice(bytes).map_err(|_| CommunityAddonError::InvalidResponse)?;
    let query = filters
        .query
        .as_deref()
        .map(str::trim)
        .filter(|query| !query.is_empty())
        .map(str::to_ascii_lowercase);
    let addons = response
        .addons
        .into_iter()
        .filter_map(normalize_api_addon)
        .filter(|addon| {
            query.as_ref().is_none_or(|query| {
                addon.name.to_ascii_lowercase().contains(query)
                    || addon.description.to_ascii_lowercase().contains(query)
            })
        })
        .collect();
    Ok(CommunityAddonPage {
        addons,
        has_next_page: filters.sort != AddonSort::Rising
            && response
                .pagination
                .is_some_and(|pagination| pagination.has_next_page),
    })
}

fn normalize_api_addon(api: ApiAddon) -> Option<CommunityAddon> {
    let manifest_url = url::Url::parse(&api.manifest_url).ok()?;
    if manifest_url.scheme() != "https" && manifest_url.host_str() != Some("localhost") {
        return None;
    }
    let categories = api
        .categories
        .iter()
        .map(|category| category.name.trim().to_owned())
        .filter(|category| !category.is_empty())
        .collect::<Vec<_>>();
    let adult = api.manifest.behavior_hints.adult
        || api
            .categories
            .iter()
            .any(|category| category.slug == "nsfw");
    let configuration_url = api.configure_url.and_then(|configuration_url| {
        validate_configuration_url(manifest_url.as_str(), &configuration_url)
            .ok()
            .map(|url| url.to_string())
    });
    let configurable = api.manifest.behavior_hints.configurable && configuration_url.is_some();
    let name = api.manifest.name.trim().chars().take(120).collect();
    let description = api
        .manifest
        .description
        .trim()
        .chars()
        .take(2_000)
        .collect();
    let version = api.manifest.version.trim().chars().take(80).collect();
    Some(CommunityAddon {
        name,
        description,
        manifest_url: manifest_url.to_string(),
        logo: api.manifest.logo,
        version,
        resource_types: api.manifest.types,
        categories,
        stars: api.stars,
        recent_stars: api.recent_stars,
        adult,
        configurable,
        configuration_required: api.manifest.behavior_hints.configuration_required,
        configuration_url,
    })
}

pub fn validate_configuration_url(
    manifest_url: &str,
    configuration_url: &str,
) -> Result<url::Url, CommunityAddonError> {
    let manifest = url::Url::parse(manifest_url)
        .map_err(|_| CommunityAddonError::UntrustedConfigurationUrl)?;
    let configuration = url::Url::parse(configuration_url)
        .map_err(|_| CommunityAddonError::UntrustedConfigurationUrl)?;
    if configuration.scheme() != "https"
        || configuration.host_str().is_none()
        || manifest.host_str() != configuration.host_str()
    {
        return Err(CommunityAddonError::UntrustedConfigurationUrl);
    }
    Ok(configuration)
}

pub fn default_client() -> &'static CommunityAddonClient {
    static CLIENT: OnceLock<CommunityAddonClient> = OnceLock::new();
    CLIENT.get_or_init(|| {
        CommunityAddonClient::new("https://stremio-addons.net/api/v0/")
            .expect("default community addon endpoint must be valid")
    })
}

pub fn addon_identity(value: &str) -> String {
    let Ok(mut url) = url::Url::parse(value) else {
        return value.trim().trim_end_matches('/').to_ascii_lowercase();
    };
    url.set_query(None);
    url.set_fragment(None);
    url.as_str().trim_end_matches('/').to_ascii_lowercase()
}

pub fn addon_host(value: &str) -> String {
    let Ok(url) = url::Url::parse(value) else {
        return String::new();
    };
    url.host_str()
        .map(|host| host.trim_end_matches('.').to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn addon_matches(left: &str, right: &str) -> bool {
    if addon_identity(left) == addon_identity(right) {
        return true;
    }
    let left_host = addon_host(left);
    !left_host.is_empty() && left_host == addon_host(right)
}

pub fn category_slug(label: &str) -> Option<&'static str> {
    match label {
        "Movies" => Some("movies"),
        "TV shows" => Some("tv+shows"),
        "Anime" => Some("anime"),
        "Live TV" => Some("live+tv"),
        "Debrid support" => Some("debrid+support"),
        "HTTP streams" => Some("http+streams"),
        "Metadata" => Some("metadata"),
        "Subtitles" => Some("subtitles"),
        "Torrents" => Some("torrents"),
        "Usenet" => Some("usenet"),
        "NSFW" => Some("nsfw"),
        _ => None,
    }
}

pub fn type_category_slug(label: &str) -> Option<&'static str> {
    match label {
        "Movie" => Some("movies"),
        "Series" => Some("tv+shows"),
        "Anime" => Some("anime"),
        "TV Channel" => Some("live+tv"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addon_identity_normalizes_configured_manifest_urls() {
        let base = "https://torrentio.strem.fun/manifest.json";
        let configured = "https://torrentio.strem.fun/qualityfilter=1080p/manifest.json";
        assert_ne!(addon_identity(base), addon_identity(configured));
        assert_eq!(addon_host(base), addon_host(configured));
        assert!(addon_matches(base, configured));
        assert!(addon_matches(configured, base));
    }

    #[test]
    fn configuration_url_requires_https_and_same_host() {
        let manifest = "https://torrentio.strem.fun/manifest.json";
        assert!(
            validate_configuration_url(manifest, "https://torrentio.strem.fun/configure").is_ok()
        );
        assert!(
            validate_configuration_url(manifest, "http://torrentio.strem.fun/configure").is_err()
        );
        assert!(validate_configuration_url(manifest, "https://evil.example/configure").is_err());
    }

    #[test]
    fn parses_directory_page_and_keeps_pagination() {
        let json = r#"{
          "addons":[
            {
              "manifestUrl":"https://torrentio.strem.fun/manifest.json",
              "manifest":{
                "name":"Torrentio",
                "description":"Torrent streams",
                "version":"0.0.15",
                "logo":"https://cdn.example/logo.png",
                "types":["movie","series"],
                "behaviorHints":{"configurable":true,"configurationRequired":true,"adult":false}
              },
              "stars":1234,
              "recentStars":12,
              "categories":[{"name":"Torrents","slug":"torrents"}],
              "configureUrl":"https://torrentio.strem.fun/configure"
            }
          ],
          "pagination":{"hasNextPage":true}
        }"#;
        let filters = CommunityAddonFilters {
            sort: AddonSort::Stars,
            page: 2,
            ..Default::default()
        };
        let page = parse_community_page(json.as_bytes(), &filters).unwrap();
        assert_eq!(page.addons.len(), 1);
        assert_eq!(page.addons[0].name, "Torrentio");
        assert!(page.addons[0].configurable);
        assert!(page.addons[0].configuration_required);
        assert_eq!(
            page.addons[0].configuration_url.as_deref(),
            Some("https://torrentio.strem.fun/configure")
        );
        assert!(page.has_next_page);
    }

    #[test]
    fn rising_sort_has_no_next_page() {
        let json = r#"{"addons":[],"pagination":{"hasNextPage":true}}"#;
        let filters = CommunityAddonFilters {
            sort: AddonSort::Rising,
            page: 1,
            ..Default::default()
        };
        let page = parse_community_page(json.as_bytes(), &filters).unwrap();
        assert!(!page.has_next_page);
    }
}
