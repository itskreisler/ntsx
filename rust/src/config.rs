use std::path::PathBuf;

pub fn home_dir() -> PathBuf {
    if cfg!(windows) {
        std::env::var("USERPROFILE")
            .ok()
            .map(PathBuf::from)
            .or_else(|| std::env::var("HOME").ok().map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        std::env::var("HOME")
            .ok()
            .map(PathBuf::from)
            .or_else(|| std::env::var("USERPROFILE").ok().map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

/// Root of the ntsx cache.
///
/// `NTSX_CACHE_DIR` overrides the default (`~/.cache/ntsx`), which keeps tests and
/// sandboxes from touching the user's real cache.
pub fn get_cache_root() -> PathBuf {
    if let Ok(dir) = std::env::var("NTSX_CACHE_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    home_dir().join(".cache").join("ntsx")
}
