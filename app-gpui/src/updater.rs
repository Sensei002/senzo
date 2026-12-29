use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use url::Url;

const REPOSITORY_OWNER: &str = "Sensei002";
const REPOSITORY_NAME: &str = "senzo";
const UPDATE_MANIFEST_URL: &str = "https://senzo.sourceforge.io/updates/latest.json";
const SOURCEFORGE_RELEASES_URL: &str = "https://sourceforge.net/projects/senzo/files/releases";
const UPDATE_MANIFEST_SCHEMA: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 2 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;

fn _is_stable_channel() -> bool {
    matches!(option_env!("SENZO_UPDATE_CHANNEL"), Some(value) if value.eq_ignore_ascii_case("stable"))
}

#[derive(Debug, Clone, Deserialize)]
struct ManifestAsset {
    kind: String,
    filename: String,
    url: String,
    sha256: String,
    size: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct UpdateManifest {
    schema: u32,
    version: String,
    channel: String,
    tag: String,
    release_url: String,
    #[serde(default)]
    release_notes: String,
    assets: std::collections::BTreeMap<String, ManifestAsset>,
}

#[derive(Clone, Debug)]
pub struct AvailableUpdate {
    pub version: String,
    pub release_url: String,
    pub release_notes: String,
    pub can_install: bool,
    pub download_size: Option<u64>,
    asset: Option<ManifestAsset>,
}

#[derive(Clone, Debug, Default)]
pub struct UpdateStatus {
    pub checking: bool,
    pub installing: bool,
    pub available_version: Option<String>,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub can_install: bool,
    pub download_size: Option<u64>,
    pub last_error: Option<String>,
    pub up_to_date: bool,
}

pub struct Updater {
    available: Mutex<Option<AvailableUpdate>>,
    busy: Arc<AtomicBool>,
    installer_request: InstallerRequest,
}

#[derive(Clone)]
pub struct InstallerRequest(mpsc::SyncSender<PathBuf>);

pub struct InstallerLauncher(mpsc::Receiver<PathBuf>);

pub fn installer_handoff() -> (InstallerRequest, InstallerLauncher) {
    let (tx, rx) = mpsc::sync_channel(1);
    (InstallerRequest(tx), InstallerLauncher(rx))
}

impl InstallerLauncher {
    pub fn launch_pending(self) -> Result<()> {
        let Ok(installer) = self.0.try_recv() else {
            return Ok(());
        };
        launch_installer(&installer)
    }
}

impl Updater {
    pub fn new(installer_request: InstallerRequest) -> Self {
        Self {
            available: Mutex::new(None),
            busy: Arc::new(AtomicBool::new(false)),
            installer_request,
        }
    }

    fn try_begin(&self) -> Option<BusyGuard> {
        self.busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| BusyGuard(self.busy.clone()))
    }

    pub fn available(&self) -> Option<AvailableUpdate> {
        self.available
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_available(&self, value: Option<AvailableUpdate>) {
        *self.available.lock().unwrap_or_else(|e| e.into_inner()) = value;
    }

    pub fn check(&self) -> Result<Option<AvailableUpdate>> {
        let _busy = match self.try_begin() {
            Some(guard) => guard,
            None => return Ok(self.available()),
        };
        let result = fetch_latest_stable()?;
        self.set_available(result.clone());
        Ok(result)
    }

    pub fn install(&self) -> Result<bool> {
        let _busy = match self.try_begin() {
            Some(guard) => guard,
            None => bail!("update operation already in progress"),
        };
        let Some(update) = self.available() else {
            bail!("no update is available");
        };
        if !update.can_install {
            open_url(&update.release_url)?;
            return Ok(false);
        }
        let Some(asset) = update.asset.clone() else {
            bail!("no installer asset for this platform");
        };
        let installer = stage_installer(&update.version, &asset)?;
        self.installer_request
            .0
            .try_send(installer)
            .map_err(|_| anyhow::anyhow!("failed to queue staged installer"))?;
        Ok(true)
    }
}

struct BusyGuard(Arc<AtomicBool>);
impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn fetch_latest_stable() -> Result<Option<AvailableUpdate>> {
    let manifest = fetch_manifest()?;
    validate_manifest(&manifest)?;
    let is_newer = bump_is_greater(env!("CARGO_PKG_VERSION"), &manifest.version);
    if !is_newer {
        return Ok(None);
    }
    let asset = selected_manifest_asset(&manifest).cloned();
    let can_install = cfg!(target_os = "windows")
        && asset
            .as_ref()
            .is_some_and(|asset| asset.kind == "installer");
    let download_size = asset.as_ref().map(|asset| asset.size);
    Ok(Some(AvailableUpdate {
        version: manifest.version,
        release_url: manifest.release_url,
        release_notes: manifest.release_notes,
        can_install,
        download_size,
        asset,
    }))
}

fn fetch_manifest() -> Result<UpdateManifest> {
    let client = blocking_client(Duration::from_secs(20))?;
    let response = get_https(&client, UPDATE_MANIFEST_URL)
        .context("failed to fetch the SourceForge update manifest")?;
    if let Some(length) = response.content_length() {
        if length > MAX_MANIFEST_BYTES {
            bail!("SourceForge update manifest is larger than {MAX_MANIFEST_BYTES} bytes");
        }
    }
    let mut body = String::new();
    response
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_string(&mut body)
        .context("failed to read the SourceForge update manifest")?;
    if body.len() as u64 > MAX_MANIFEST_BYTES {
        bail!("SourceForge update manifest is larger than {MAX_MANIFEST_BYTES} bytes");
    }
    serde_json::from_str(&body).context("SourceForge update manifest is not valid JSON")
}

fn validate_manifest(manifest: &UpdateManifest) -> Result<()> {
    if manifest.schema != UPDATE_MANIFEST_SCHEMA {
        bail!(
            "unsupported SourceForge manifest schema {}",
            manifest.schema
        );
    }
    if manifest.channel != "stable" {
        bail!("SourceForge manifest is not on the stable channel");
    }
    if !is_stable(&manifest.version) {
        bail!("SourceForge manifest has an invalid stable version");
    }
    if manifest.tag != canonical_release_tag(&manifest.version) {
        bail!("SourceForge manifest tag does not match its version");
    }
    let expected_release_url = format!(
        "https://github.com/{REPOSITORY_OWNER}/{REPOSITORY_NAME}/releases/tag/{}",
        manifest.tag
    );
    if manifest.release_url != expected_release_url {
        bail!("SourceForge manifest has an invalid GitHub release URL");
    }
    if manifest.assets.is_empty() {
        bail!("SourceForge manifest has no release assets");
    }
    let expected_prefix = format!("{SOURCEFORGE_RELEASES_URL}/{}/", manifest.version);
    for (key, asset) in &manifest.assets {
        if key.is_empty()
            || !key
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '-')
        {
            bail!("SourceForge manifest has an invalid asset key");
        }
        if asset.kind.trim().is_empty() {
            bail!("SourceForge manifest asset {key} has no kind");
        }
        if asset.filename.is_empty()
            || asset.filename.contains('/')
            || asset.filename.contains('\\')
            || asset.filename == "."
            || asset.filename == ".."
        {
            bail!("SourceForge manifest asset {key} has an invalid filename");
        }
        if asset.sha256.len() != 64
            || !asset
                .sha256
                .chars()
                .all(|character| character.is_ascii_hexdigit())
        {
            bail!("SourceForge manifest asset {key} has an invalid SHA-256 value");
        }
        if asset.size == 0 {
            bail!("SourceForge manifest asset {key} has an invalid size");
        }
        let expected_url = format!("{expected_prefix}{}/download", asset.filename);
        if asset.url != expected_url {
            bail!("SourceForge manifest asset {key} has an invalid download URL");
        }
    }
    Ok(())
}

fn selected_manifest_asset(manifest: &UpdateManifest) -> Option<&ManifestAsset> {
    let key = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("linux", "x86_64") => "linux-x64",
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x64",
        _ => return None,
    };
    manifest.assets.get(key)
}

fn blocking_client(timeout: Duration) -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("senzo/", env!("CARGO_PKG_VERSION")))
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("failed to build the update HTTP client")
}

fn get_https(
    client: &reqwest::blocking::Client,
    raw_url: &str,
) -> Result<reqwest::blocking::Response> {
    let mut url = Url::parse(raw_url).context("invalid update URL")?;
    for _ in 0..=MAX_REDIRECTS {
        if url.scheme() != "https" {
            bail!("update URL must use HTTPS");
        }
        let response = client
            .get(url.clone())
            .send()
            .with_context(|| format!("failed to request {url}"))?;
        let status = response.status();
        if status.is_redirection() {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .context("update redirect has no Location header")?
                .to_str()
                .context("update redirect has an invalid Location header")?;
            url = url
                .join(location)
                .context("update redirect has an invalid URL")?;
            continue;
        }
        if !status.is_success() {
            bail!("update request failed with HTTP {status}");
        }
        if response.url().scheme() != "https" {
            bail!("update response did not stay on HTTPS");
        }
        return Ok(response);
    }
    bail!("update request exceeded the redirect limit");
}

fn download_asset(asset: &ManifestAsset, destination: &Path) -> Result<()> {
    let parent = destination
        .parent()
        .context("update destination has no parent directory")?;
    std::fs::create_dir_all(parent)
        .with_context(|| format!("failed to create {}", parent.display()))?;

    let part = destination.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let client = blocking_client(Duration::from_secs(900))?;
    let mut response = get_https(&client, &asset.url)?;
    if let Some(length) = response.content_length() {
        if length != asset.size {
            bail!("downloaded update has an unexpected Content-Length");
        }
    }

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .with_context(|| format!("failed to create {}", part.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut written = 0u64;

    let result = (|| -> Result<()> {
        loop {
            let read = response
                .read(&mut buffer)
                .context("failed to read the update download")?;
            if read == 0 {
                break;
            }
            written = written
                .checked_add(read as u64)
                .context("update download size overflow")?;
            if written > asset.size {
                bail!("downloaded update is larger than the manifest declares");
            }
            file.write_all(&buffer[..read])
                .context("failed to write the update download")?;
            hasher.update(&buffer[..read]);
        }
        file.flush()
            .context("failed to flush the update download")?;
        file.sync_all()
            .context("failed to sync the update download")?;
        if written != asset.size {
            bail!("downloaded update size does not match the manifest");
        }
        let digest = hex::encode(hasher.finalize());
        if !digest.eq_ignore_ascii_case(&asset.sha256) {
            bail!("downloaded update SHA-256 does not match the manifest");
        }
        Ok(())
    })();

    if let Err(error) = result {
        drop(file);
        let _ = std::fs::remove_file(&part);
        return Err(error);
    }
    drop(file);
    if destination.exists() {
        std::fs::remove_file(destination)
            .with_context(|| format!("failed to replace {}", destination.display()))?;
    }
    std::fs::rename(&part, destination)
        .with_context(|| format!("failed to finalize {}", destination.display()))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn stage_installer(version: &str, asset: &ManifestAsset) -> Result<PathBuf> {
    let update_dir = senzo_storage::paths::get()
        .updates()
        .join(display_version(version));
    std::fs::create_dir_all(&update_dir)
        .with_context(|| format!("failed to create {}", update_dir.display()))?;
    let installer = update_dir.join("senzo-installer.exe");
    if installer.exists() {
        std::fs::remove_file(&installer)
            .with_context(|| format!("failed to remove stale {}", installer.display()))?;
    }
    download_asset(asset, &installer)?;
    Ok(installer)
}

#[cfg(not(target_os = "windows"))]
fn stage_installer(_version: &str, _asset: &ManifestAsset) -> Result<PathBuf> {
    bail!("automatic installation is not available on this platform")
}

#[cfg(target_os = "windows")]
fn launch_installer(installer: &Path) -> Result<()> {
    std::process::Command::new(installer)
        .args([
            "/SP-",
            "/SILENT",
            "/SUPPRESSMSGBOXES",
            "/CLOSEAPPLICATIONS",
            "/RESTARTAPPLICATIONS",
            "/LOG",
        ])
        .spawn()
        .with_context(|| format!("failed to launch {}", installer.display()))?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn launch_installer(_installer: &Path) -> Result<()> {
    bail!("automatic installation is not available on this platform")
}

pub fn open_url(url: &str) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .context("failed to open URL")?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
        bail!("open_url not implemented for this platform")
    }
}

fn display_version(version: &str) -> &str {
    version.trim().trim_start_matches(['v', 'V'])
}

fn canonical_release_tag(version: &str) -> String {
    format!("v{}", display_version(version))
}

fn is_stable(version: &str) -> bool {
    let version = display_version(version);
    let mut parts = version.split('.');
    let (Some(major), Some(minor), Some(patch), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    [major, minor, patch]
        .iter()
        .all(|part| !part.is_empty() && part.chars().all(|character| character.is_ascii_digit()))
}

fn bump_is_greater(current: &str, candidate: &str) -> bool {
    let parse = |v: &str| -> Option<(u64, u64, u64)> {
        let mut parts = display_version(v).split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some((major, minor, patch))
    };
    match (parse(current), parse(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}
