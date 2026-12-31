use std::path::{Path, PathBuf};
use std::{
    fs, io, thread,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, anyhow};
use serde::{Deserialize, Serialize};

const STALE_CACHE_PREFIX: &str = "torrent-cache.stale-";
const ACTIVE_SLOT_FILE: &str = ".senzo-active-torrent.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ActiveTorrentSlot {
    pub info_hash: String,
    #[serde(default)]
    pub file_idx: Option<u16>,
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub updated_at_unix_ms: u64,
}

impl ActiveTorrentSlot {
    pub fn identity_key(&self) -> String {
        let hash = self.info_hash.trim().to_ascii_lowercase();
        let file = self
            .file_idx
            .map(|idx| idx.to_string())
            .or_else(|| self.file_path.as_ref().map(|p| p.trim().to_owned()))
            .unwrap_or_default();
        format!("{hash}|{file}")
    }
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn active_slot_path(cache_root: &Path) -> PathBuf {
    cache_root.join("torrent-cache").join(ACTIVE_SLOT_FILE)
}

pub(crate) fn read_active_slot() -> Option<ActiveTorrentSlot> {
    let path = active_slot_path(crate::paths::get().streaming_server_cache());
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(crate) fn write_active_slot(slot: ActiveTorrentSlot) -> anyhow::Result<()> {
    write_active_slot_under(crate::paths::get().streaming_server_cache(), slot)
}

fn write_active_slot_under(cache_root: &Path, mut slot: ActiveTorrentSlot) -> anyhow::Result<()> {
    let cache_root = ensure_cache_root(cache_root)?;
    let torrent_cache = cache_root.join("torrent-cache");
    fs::create_dir_all(&torrent_cache)
        .with_context(|| format!("could not create torrent cache: {}", torrent_cache.display()))?;
    if slot.updated_at_unix_ms == 0 {
        slot.updated_at_unix_ms = now_unix_ms();
    }
    slot.info_hash = slot.info_hash.trim().to_ascii_lowercase();
    let path = torrent_cache.join(ACTIVE_SLOT_FILE);
    let tmp = torrent_cache.join(format!("{ACTIVE_SLOT_FILE}.tmp"));
    let bytes = serde_json::to_vec_pretty(&slot)?;
    fs::write(&tmp, bytes)
        .with_context(|| format!("could not write active torrent slot: {}", tmp.display()))?;
    fs::rename(&tmp, &path).with_context(|| {
        format!(
            "could not atomically persist active torrent slot: {}",
            path.display()
        )
    })?;
    Ok(())
}

/// Preserve the active torrent cache across restarts.
///
/// Older versions rotated the entire `torrent-cache` directory away on startup,
/// which discarded downloaded pieces before the embedded engine could reuse
/// them. The persistent single-slot cache keeps the active torrent data and only
/// retries cleanup for stale directories left behind by older versions or failed
/// background removals.
pub(crate) fn prepare_stale_torrent_cache() -> anyhow::Result<Vec<PathBuf>> {
    prepare_torrent_cache_under(crate::paths::get().streaming_server_cache())
}

fn ensure_cache_root(cache_root: &Path) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(cache_root).with_context(|| {
        format!(
            "could not create stream-server cache root: {}",
            cache_root.display()
        )
    })?;
    fs::canonicalize(cache_root).with_context(|| {
        format!(
            "could not resolve stream-server cache root: {}",
            cache_root.display()
        )
    })
}

fn prepare_torrent_cache_under(cache_root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let canonical_cache_root = ensure_cache_root(cache_root)?;
    let torrent_cache = canonical_cache_root.join("torrent-cache");

    // Retry cleanup trees left behind by older versions or interrupted cleanup.
    let mut stale_paths = Vec::new();
    for entry in fs::read_dir(&canonical_cache_root).with_context(|| {
        format!(
            "could not read stream-server cache root: {}",
            canonical_cache_root.display()
        )
    })? {
        let entry = entry?;
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(STALE_CACHE_PREFIX)
        {
            continue;
        }
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .with_context(|| format!("could not inspect stale cache entry: {}", path.display()))?;
        if metadata.is_dir() || metadata.file_type().is_symlink() {
            stale_paths.push(path);
        }
    }

    match fs::symlink_metadata(&torrent_cache) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(anyhow!(
                    "refusing to use torrent cache because {} is a symbolic link",
                    torrent_cache.display()
                ));
            }
            if !metadata.is_dir() {
                return Err(anyhow!(
                    "refusing to use torrent cache because {} is not a directory",
                    torrent_cache.display()
                ));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(&torrent_cache).with_context(|| {
                format!("could not create torrent cache: {}", torrent_cache.display())
            })?;
        }
        Err(error) => {
            return Err(error).with_context(|| {
                format!(
                    "could not inspect torrent cache: {}",
                    torrent_cache.display()
                )
            });
        }
    }

    Ok(stale_paths)
}

pub(crate) fn clear_active_torrent_cache() -> anyhow::Result<()> {
    clear_active_torrent_cache_under(crate::paths::get().streaming_server_cache())
}

fn clear_active_torrent_cache_under(cache_root: &Path) -> anyhow::Result<()> {
    let canonical_cache_root = ensure_cache_root(cache_root)?;
    let torrent_cache = canonical_cache_root.join("torrent-cache");
    let metadata = match fs::symlink_metadata(&torrent_cache) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).context("could not inspect torrent cache"),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(anyhow!("refusing to clear unexpected torrent cache path"));
    }
    let stale_cache = unique_stale_cache_path(&canonical_cache_root)?;
    fs::rename(&torrent_cache, &stale_cache).with_context(|| {
        format!(
            "could not detach torrent cache for clearing: {}",
            torrent_cache.display()
        )
    })?;
    fs::create_dir_all(&torrent_cache).with_context(|| {
        format!("could not recreate torrent cache: {}", torrent_cache.display())
    })?;
    remove_stale_cache_in_background(vec![stale_cache]);
    Ok(())
}

fn unique_stale_cache_path(cache_root: &Path) -> anyhow::Result<PathBuf> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();

    for attempt in 0..100_u32 {
        let candidate = cache_root.join(format!(
            "{STALE_CACHE_PREFIX}{}-{timestamp}-{attempt}",
            std::process::id()
        ));
        match fs::symlink_metadata(&candidate) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(candidate),
            Ok(_) => continue,
            Err(error) => {
                return Err(error).with_context(|| {
                    format!(
                        "could not inspect stale cache destination: {}",
                        candidate.display()
                    )
                });
            }
        }
    }

    Err(anyhow!(
        "could not allocate a unique stale torrent-cache directory"
    ))
}

fn remove_stale_path(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || metadata.is_file() {
        fs::remove_file(path)
    } else if metadata.is_dir() {
        // remove_dir_all does not traverse a symlink entry itself.
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub(crate) fn remove_stale_cache_in_background(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }

    let worker = thread::Builder::new()
        .name("senzo-torrent-cache-cleanup".to_owned())
        .spawn(move || {
            for path in paths {
                match remove_stale_path(&path) {
                    Ok(()) => tracing::info!(
                        path = %path.display(),
                        "background stale torrent-cache removal completed"
                    ),
                    Err(error) => tracing::warn!(
                        path = %path.display(),
                        %error,
                        "background stale torrent-cache removal failed; it will be retried next launch"
                    ),
                }
            }
        });

    if let Err(error) = worker {
        tracing::warn!(
            %error,
            "could not start background torrent-cache cleanup; stale data will be retried next launch"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{clear_active_torrent_cache_under, prepare_torrent_cache_under, remove_stale_path, write_active_slot_under, ActiveTorrentSlot};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn preserves_active_cache_and_retries_leftover_stale_dirs() -> anyhow::Result<()> {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let temp_root = std::env::temp_dir().join(format!(
            "senzo-torrent-cache-preserve-{}-{unique}",
            std::process::id()
        ));
        let cache_root = temp_root.join("streaming-server");
        let torrent_cache = cache_root.join("torrent-cache");
        let movie_dir = torrent_cache.join("active-movie");
        fs::create_dir_all(&movie_dir)?;
        fs::write(movie_dir.join("episode.mkv"), b"resume me")?;
        let leftover = cache_root.join("torrent-cache.stale-previous-run");
        fs::create_dir_all(&leftover)?;
        fs::write(leftover.join("leftover.bin"), b"stale")?;

        let stale_paths = prepare_torrent_cache_under(&cache_root)?;

        assert_eq!(stale_paths, vec![leftover.clone()]);
        assert!(torrent_cache.is_dir());
        assert_eq!(fs::read(torrent_cache.join("active-movie").join("episode.mkv"))?, b"resume me");
        remove_stale_path(&leftover)?;
        assert!(!leftover.exists());
        fs::remove_dir_all(temp_root)?;
        Ok(())
    }

    #[test]
    fn clear_active_cache_replaces_directory_and_removes_old_data() -> anyhow::Result<()> {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let temp_root = std::env::temp_dir().join(format!(
            "senzo-torrent-cache-clear-{}-{unique}",
            std::process::id()
        ));
        let cache_root = temp_root.join("streaming-server");
        let torrent_cache = cache_root.join("torrent-cache");
        fs::create_dir_all(&torrent_cache)?;
        fs::write(torrent_cache.join("old.bin"), b"old")?;
        write_active_slot_under(&cache_root, ActiveTorrentSlot { info_hash: "abc".into(), file_idx: Some(1), file_path: None, display_name: Some("x".into()), updated_at_unix_ms: 1 })?;
        clear_active_torrent_cache_under(&cache_root)?;
        assert!(torrent_cache.is_dir());
        assert!(!torrent_cache.join("old.bin").exists());
        assert!(!torrent_cache.join(".senzo-active-torrent.json").exists());
        fs::remove_dir_all(temp_root)?;
        Ok(())
    }
}
