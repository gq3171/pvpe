//! Writable user data paths (wrong book, imported word packs).

use std::fs;
use std::path::PathBuf;

/// Per-user writable data root for the current desktop platform.
///
/// - Windows: `%LOCALAPPDATA%/pvpe`
/// - macOS: `~/Library/Application Support/pvpe`
/// - Other Unix: `$XDG_DATA_HOME/pvpe` or `~/.local/share/pvpe`
///
/// Falls back to `<crate>/data` only when no platform home is available.
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        return PathBuf::from(local).join("pvpe");
    }

    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("pvpe");
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("pvpe");
    }

    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("pvpe");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data")
}

pub fn wrong_book_path() -> PathBuf {
    data_dir().join("wrong_book.json")
}

pub fn campaign_progress_path() -> PathBuf {
    data_dir().join("campaign_progress.json")
}

pub fn player_profile_path() -> PathBuf {
    data_dir().join("player_profile.json")
}

/// User-imported packs live here so they survive rebuilds and are writable.
pub fn imported_wordpacks_dir() -> PathBuf {
    data_dir().join("wordpacks")
}

pub fn ensure_imported_wordpacks_dir() -> Result<PathBuf, String> {
    let dir = imported_wordpacks_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("创建词库目录失败 {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Directories to scan for word packs (`*.json` / `*.txt`; bundled first, then imports).
pub fn wordpack_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        dirs.push(parent.join("assets").join("wordpacks"));
    }
    for dir in [
        PathBuf::from("assets").join("wordpacks"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("wordpacks"),
        imported_wordpacks_dir(),
    ] {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}
