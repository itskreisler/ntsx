use crate::config::get_cache_root;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

pub fn get_node_cache_root() -> PathBuf {
    get_cache_root().join("node")
}

pub fn get_dist_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "win"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

pub fn get_dist_arch() -> &'static str {
    if cfg!(target_arch = "x86") {
        "x86"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "arm") {
        "armv7l"
    } else if cfg!(all(target_arch = "powerpc64", target_endian = "little")) {
        "ppc64le"
    } else if cfg!(target_arch = "s390x") {
        "s390x"
    } else {
        "x64"
    }
}

fn node_binary_name() -> &'static str {
    if cfg!(windows) {
        "node.exe"
    } else {
        "node"
    }
}

fn node_bin_relative() -> &'static str {
    if cfg!(windows) {
        "node.exe"
    } else {
        "bin/node"
    }
}

/// The `node` executable inside `dir`, if it exists.
///
/// On Windows a version manager may expose a `node.cmd` shim instead of `node.exe`.
pub fn node_in_dir(dir: &Path) -> Option<PathBuf> {
    let exe = dir.join(node_binary_name());
    if exe.is_file() {
        return Some(exe);
    }
    #[cfg(windows)]
    {
        let cmd = dir.join("node.cmd");
        if cmd.is_file() {
            return Some(cmd);
        }
    }
    None
}

pub fn which_node() -> Option<PathBuf> {
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            if let Some(node) = node_in_dir(&dir) {
                return Some(node);
            }
        }
    }
    None
}

pub fn normalize_version(requested: &str) -> String {
    requested
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_string()
}

pub fn is_system_request(requested: &str) -> bool {
    matches!(
        requested.trim().to_ascii_lowercase().as_str(),
        "" | "current" | "system" | "host" | "default"
    )
}

pub fn is_latest_request(requested: &str) -> bool {
    matches!(
        requested.trim().to_ascii_lowercase().as_str(),
        "latest" | "node" | "*" | "x"
    )
}

pub fn is_lts_request(requested: &str) -> bool {
    matches!(
        requested.trim().to_ascii_lowercase().as_str(),
        "lts" | "lts/*" | "lts-latest" | "lts/latest"
    )
}

fn parse_version(input: &str) -> Option<(u64, u64, u64)> {
    let clean = input.trim().trim_start_matches('v').trim_start_matches('V');
    if clean.is_empty() {
        return None;
    }
    let mut parts = clean.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts
        .next()
        .unwrap_or("0")
        .split('-')
        .next()
        .unwrap_or("0")
        .parse::<u64>()
        .unwrap_or(0);
    let patch = parts
        .next()
        .unwrap_or("0")
        .split('-')
        .next()
        .unwrap_or("0")
        .parse::<u64>()
        .unwrap_or(0);
    Some((major, minor, patch))
}

/// Snapshot of the places version managers keep Node, so resolution can be tested
/// without touching the real environment.
#[derive(Debug, Default, Clone)]
pub struct NodeSearch {
    pub home: PathBuf,
    pub path: Option<std::ffi::OsString>,
    /// `%APPDATA%` (roaming) on Windows. `uv tool`, fnm and nvm-windows put
    /// useful shims under here.
    pub appdata: Option<PathBuf>,
    /// `%LOCALAPPDATA%` on Windows (Volta, WinGet links, fnm, nvm-windows v2).
    pub local_appdata: Option<PathBuf>,
    /// `%PROGRAMDATA%` on Windows (Chocolatey all-user installs).
    pub programdata: Option<PathBuf>,
    /// `%ChocolateyInstall%`, usually `C:\ProgramData\chocolatey`.
    pub chocolatey_install: Option<PathBuf>,
    /// `%PROGRAMFILES%`, for the nvm-windows symlink and MSI Node installs.
    pub program_files: Option<PathBuf>,
    pub nvm_dir: Option<PathBuf>,
    pub nvm_home: Option<PathBuf>,
    pub nvm_symlink: Option<PathBuf>,
    pub fnm_dir: Option<PathBuf>,
    pub fnm_multishell: Option<PathBuf>,
    pub n_prefix: Option<PathBuf>,
    pub volta_home: Option<PathBuf>,
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

impl NodeSearch {
    pub fn from_env() -> Self {
        let home = crate::config::home_dir();
        let appdata = env_path("APPDATA");
        let local_appdata = env_path("LOCALAPPDATA");
        let programdata = env_path("PROGRAMDATA");
        let chocolatey_install = env_path("ChocolateyInstall");
        let program_files = env_path("PROGRAMFILES").or_else(|| env_path("ProgramW6432"));
        let nvm_dir = env_path("NVM_DIR").or_else(|| {
            let default = home.join(".nvm");
            default.is_dir().then_some(default)
        });
        let nvm_home = env_path("NVM_HOME");
        let fnm_dir = env_path("FNM_DIR").or_else(|| {
            let mut candidates = vec![home.join(".local/share/fnm"), home.join(".fnm")];
            if let Some(dir) = &appdata {
                candidates.insert(0, dir.join("fnm"));
            }
            if let Some(dir) = &local_appdata {
                candidates.insert(0, dir.join("fnm"));
            }
            candidates.into_iter().find(|p| p.is_dir())
        });
        NodeSearch {
            home,
            path: std::env::var_os("PATH"),
            appdata,
            local_appdata,
            programdata,
            chocolatey_install,
            program_files,
            nvm_dir,
            nvm_home,
            nvm_symlink: env_path("NVM_SYMLINK"),
            fnm_dir,
            fnm_multishell: env_path("FNM_MULTISHELL_PATH"),
            n_prefix: env_path("N_PREFIX"),
            volta_home: env_path("VOLTA_HOME"),
        }
    }

    #[allow(unused_mut)]
    fn push_candidate(out: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>, mut path: PathBuf) {
        #[cfg(windows)]
        {
            if !path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                let cmd = path.with_extension("cmd");
                if cmd.is_file() {
                    path = cmd;
                }
            }
        }
        if path.is_file() && seen.insert(path.clone()) {
            out.push(path);
        }
    }

    fn all_dirs(parent: &Path) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                }
            }
        }
        dirs
    }

    fn versioned_dirs(parent: &Path) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with('v')
                        || name.chars().next().is_some_and(|c| c.is_ascii_digit())
                    {
                        dirs.push(path);
                    }
                }
            }
        }
        dirs
    }

    fn add_version_manager_candidates(
        out: &mut Vec<PathBuf>,
        seen: &mut HashSet<PathBuf>,
        root: &Path,
        unix_relative: &str,
        windows_relative: &str,
    ) {
        let relative = if cfg!(windows) {
            windows_relative
        } else {
            unix_relative
        };
        for dir in Self::versioned_dirs(root) {
            Self::push_candidate(out, seen, dir.join(relative));
        }
        // nvm-windows keeps vX.Y.Z directories directly under NVM_HOME.
        if cfg!(windows) {
            for dir in Self::versioned_dirs(root) {
                Self::push_candidate(out, seen, dir.join("node.exe"));
            }
        }
    }

    pub fn candidates(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();

        if let Some(path_env) = &self.path {
            for dir in std::env::split_paths(path_env) {
                if let Some(node) = node_in_dir(&dir) {
                    Self::push_candidate(&mut out, &mut seen, node);
                }
            }
        }

        // Shims that installers commonly add but that are not always on PATH.
        // `%USERPROFILE%\.local\bin` is where `uv tool` and friends live.
        let mut shim_dirs: Vec<PathBuf> = vec![
            self.home.join(".local/bin"),
            self.home.join(".local").join("bin"),
            self.home.join("scoop/shims"),
        ];
        if let Some(dir) = &self.local_appdata {
            shim_dirs.push(dir.join("Microsoft/WinGet/Links"));
        }
        if let Some(dir) = &self.chocolatey_install {
            shim_dirs.push(dir.join("bin"));
        }
        if let Some(dir) = &self.programdata {
            shim_dirs.push(dir.join("chocolatey/bin"));
        }
        if let Some(dir) = &self.program_files {
            shim_dirs.push(dir.join("nodejs"));
        }
        for dir in shim_dirs {
            if let Some(node) = node_in_dir(&dir) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
        }

        let mut nvm_roots: Vec<PathBuf> = Vec::new();
        if let Some(dir) = &self.nvm_dir {
            nvm_roots.push(dir.clone());
        }
        nvm_roots.push(self.home.join(".nvm"));
        if let Some(dir) = &self.appdata {
            nvm_roots.push(dir.join("nvm"));
        }
        if let Some(dir) = &self.local_appdata {
            nvm_roots.push(dir.join("nvm"));
            // nvm-windows v2 program root and its default install root.
            let v2 = dir.join("Author Software").join("nvm");
            nvm_roots.push(v2.join("installs"));
            nvm_roots.push(v2.join(".nodejs"));
            nvm_roots.push(v2);
        }
        if let Some(dir) = &self.programdata {
            // Chocolatey's all-user nvm-windows package uses %PROGRAMDATA%\nvm.
            nvm_roots.push(dir.join("nvm"));
            nvm_roots.push(dir.join("chocolatey/lib/nvm/tools"));
        }
        if let Some(dir) = &self.chocolatey_install {
            nvm_roots.push(dir.join("lib/nvm/tools"));
        }
        if let Some(dir) = &self.program_files {
            nvm_roots.push(dir.join("nodejs"));
        }
        if let Some(dir) = &self.nvm_home {
            nvm_roots.push(dir.clone());
        }
        for root in nvm_roots {
            let versions = root.join("versions").join("node");
            if versions.is_dir() {
                Self::add_version_manager_candidates(
                    &mut out, &mut seen, &versions, "bin/node", "node.exe",
                );
            }
            Self::add_version_manager_candidates(
                &mut out, &mut seen, &root, "bin/node", "node.exe",
            );
            // The active nvm-windows v2/link-mode runtime lives in `.nodejs`.
            if let Some(node) = node_in_dir(&root) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
        }
        if let Some(dir) = &self.nvm_symlink {
            if let Some(node) = node_in_dir(dir) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
        }

        let mut fnm_roots: Vec<PathBuf> = Vec::new();
        if let Some(dir) = &self.fnm_dir {
            fnm_roots.push(dir.clone());
        }
        if let Some(dir) = &self.appdata {
            fnm_roots.push(dir.join("fnm"));
        }
        if let Some(dir) = &self.local_appdata {
            fnm_roots.push(dir.join("fnm"));
        }
        fnm_roots.push(self.home.join(".local/share/fnm"));
        fnm_roots.push(self.home.join(".fnm"));
        for root in fnm_roots {
            let versions = root.join("node-versions");
            if versions.is_dir() {
                Self::add_version_manager_candidates(
                    &mut out,
                    &mut seen,
                    &versions,
                    "installation/bin/node",
                    "installation/node.exe",
                );
            }
            // `fnm env` exposes the default alias directly; on Windows it is
            // `%APPDATA%\fnm\aliases\default\node.exe` (no `bin` folder).
            let alias = root.join("aliases").join("default");
            if let Some(node) = node_in_dir(&alias.join("bin")) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
            if let Some(node) = node_in_dir(&alias) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
        }
        if let Some(dir) = &self.fnm_multishell {
            if let Some(node) = node_in_dir(&dir.join("bin")) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
            if let Some(node) = node_in_dir(dir) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
        }
        // Fallback when FNM_MULTISHELL_PATH was not inherited (GUI launches).
        if let Some(dir) = &self.local_appdata {
            for shell in Self::all_dirs(&dir.join("fnm_multishells")) {
                if let Some(node) = node_in_dir(&shell.join("bin")) {
                    Self::push_candidate(&mut out, &mut seen, node);
                }
                if let Some(node) = node_in_dir(&shell) {
                    Self::push_candidate(&mut out, &mut seen, node);
                }
            }
        }

        let mut n_roots: Vec<PathBuf> = Vec::new();
        if let Some(dir) = &self.n_prefix {
            n_roots.push(dir.clone());
        }
        n_roots.push(self.home.join("n"));
        for root in n_roots {
            if let Some(node) = node_in_dir(&root.join("bin")) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
            if let Some(node) = node_in_dir(&root) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
        }

        let mut volta_roots: Vec<PathBuf> = Vec::new();
        if let Some(dir) = &self.volta_home {
            volta_roots.push(dir.clone());
        }
        if let Some(dir) = &self.local_appdata {
            volta_roots.push(dir.join("Volta"));
        }
        if let Some(dir) = &self.appdata {
            volta_roots.push(dir.join("Volta"));
        }
        volta_roots.push(self.home.join(".volta"));
        for root in volta_roots {
            if let Some(node) = node_in_dir(&root.join("bin")) {
                Self::push_candidate(&mut out, &mut seen, node);
            }
        }

        out
    }

    fn version_of(path: &Path) -> (u64, u64, u64) {
        for ancestor in path.ancestors() {
            if let Some(name) = ancestor.file_name().and_then(|n| n.to_str()) {
                if let Some(version) = parse_version(name) {
                    return version;
                }
            }
        }
        (0, 0, 0)
    }

    pub fn best(&self) -> Option<PathBuf> {
        self.candidates()
            .into_iter()
            .max_by_key(|path| Self::version_of(path))
    }
}

pub async fn get_cached_node_binary(requested: &str) -> Option<PathBuf> {
    let clean = normalize_version(requested);
    if clean.is_empty() || is_latest_request(&clean) || is_lts_request(&clean) {
        return None;
    }
    let node_root = get_node_cache_root();
    if let Ok(entries) = fs::read_dir(&node_root) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                let exact = name == clean
                    || name == format!("v{clean}")
                    || name.trim_start_matches('v') == clean;
                let same_major = clean.chars().all(|c| c.is_ascii_digit())
                    && (name == clean
                        || name.starts_with(&format!("{clean}."))
                        || name.starts_with(&format!("v{clean}.")));
                let prefix = clean.contains('.')
                    && (name.starts_with(&format!("{clean}."))
                        || name.starts_with(&format!("v{clean}.")));
                if exact || same_major || prefix {
                    if let Some(candidate) = cached_binary_in(&entry.path()) {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    None
}

fn cached_binary_in(version_dir: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        node_in_dir(version_dir)
    } else {
        let candidate = version_dir.join("bin/node");
        candidate.is_file().then_some(candidate)
    }
}

fn dist_base_url() -> String {
    std::env::var("NTSX_NODE_MIRROR")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "https://nodejs.org/dist".to_string())
        .trim_end_matches('/')
        .to_string()
}

fn index_cache_path() -> PathBuf {
    get_node_cache_root().join("index.json")
}

fn index_is_fresh(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age < Duration::from_secs(24 * 60 * 60))
        .unwrap_or(false)
}

fn read_index(path: &Path) -> Option<Vec<(String, bool)>> {
    let raw = fs::read(path).ok()?;
    let parsed: serde_json::Value = serde_json::from_slice(&raw).ok()?;
    let entries = parsed.as_array()?;
    let mut out = Vec::new();
    for entry in entries {
        let version = entry.get("version")?.as_str()?.to_string();
        let lts = entry
            .get("lts")
            .map(|v| !matches!(v, serde_json::Value::Bool(false)))
            .unwrap_or(false);
        out.push((version, lts));
    }
    Some(out)
}

fn fetch_dist_index() -> Option<Vec<(String, bool)>> {
    if std::env::var_os("NTSX_NODE_OFFLINE").is_some() {
        return None;
    }
    let cache = index_cache_path();
    if index_is_fresh(&cache) {
        if let Some(index) = read_index(&cache) {
            return Some(index);
        }
    }

    let url = format!("{}/index.json", dist_base_url());
    let tmp = cache.with_extension("json.tmp");
    if let Some(parent) = tmp.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let status = Command::new("curl")
        .args([
            "-fsSL",
            "--connect-timeout",
            "10",
            "--max-time",
            "20",
            "-H",
            "User-Agent: ntsx",
            "-o",
        ])
        .arg(&tmp)
        .arg(&url)
        .status()
        .ok()?;
    if !status.success() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    let parsed = read_index(&tmp)?;
    let _ = fs::rename(&tmp, &cache);
    Some(parsed)
}

fn latest_matching(index: &[(String, bool)], major: Option<u64>, lts_only: bool) -> Option<String> {
    index
        .iter()
        .filter(|(_, lts)| !lts_only || *lts)
        .filter(|(version, _)| !version.contains('-'))
        .filter_map(|(version, _)| parse_version(version).map(|parsed| (parsed, version)))
        .filter(|((m, _, _), _)| major.is_none_or(|wanted| *m == wanted))
        .max_by_key(|(parsed, _)| *parsed)
        .map(|(_, version)| version.trim_start_matches('v').to_string())
}

/// Fallback used when the Node distribution index is unavailable.
pub fn fallback_dist_version(requested: &str) -> String {
    let clean = normalize_version(requested);
    if let Some((major, minor, patch)) = parse_version(&clean) {
        if clean.contains('.') {
            return format!("{major}.{minor}.{patch}");
        }
        return match major {
            22 => "22.23.3".to_string(),
            24 => "24.21.0".to_string(),
            26 => "26.15.0".to_string(),
            _ => format!("{major}.0.0"),
        };
    }
    if is_latest_request(&clean) {
        return "26.15.0".to_string();
    }
    if is_lts_request(&clean) {
        return "26.15.0".to_string();
    }
    clean
}

/// Resolve an alias (`latest`, `lts`, `26`) to a concrete `X.Y.Z` version.
pub fn resolve_dist_version(requested: &str) -> String {
    let clean = normalize_version(requested);
    if let Some((major, minor, patch)) = parse_version(&clean) {
        if clean.contains('.') {
            return format!("{major}.{minor}.{patch}");
        }
    }
    if let Some(index) = fetch_dist_index() {
        let major = if clean.chars().all(|c| c.is_ascii_digit()) {
            clean.parse::<u64>().ok()
        } else {
            None
        };
        if let Some(found) = latest_matching(&index, major, is_lts_request(&clean)) {
            return found;
        }
    }
    fallback_dist_version(requested)
}

fn archive_for(version_no_v: &str) -> String {
    let plat = get_dist_platform();
    let arch = get_dist_arch();
    let ext = if plat == "win" { "zip" } else { "tar.gz" };
    format!("node-v{version_no_v}-{plat}-{arch}.{ext}")
}

fn extract_archive(archive: &Path, plat: &str) -> Result<(), Box<dyn std::error::Error>> {
    if plat == "win" {
        let ps_cmd = format!(
            "Expand-Archive -Path \"{}\" -DestinationPath \"{}\" -Force",
            archive.display(),
            get_node_cache_root().display()
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
            .status();
        if matches!(status, Ok(s) if s.success()) {
            return Ok(());
        }
        // Windows 10+ ships bsdtar, which can also read zip files.
        let fallback = Command::new("tar")
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(get_node_cache_root())
            .status();
        if matches!(fallback, Ok(s) if s.success()) {
            return Ok(());
        }
        return Err(format!(
            "Failed to extract {} (tried PowerShell Expand-Archive and tar)",
            archive.display()
        )
        .into());
    }

    match Command::new("tar")
        .args(["-xzf"])
        .arg(archive)
        .arg("-C")
        .arg(get_node_cache_root())
        .status()
    {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!(
            "Failed to extract {} (tar exited with {status})",
            archive.display()
        )
        .into()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            Err("`tar` was not found on PATH; it is required to extract Node.js downloads".into())
        }
        Err(err) => Err(format!("Failed to run tar: {err}").into()),
    }
}

pub async fn download_node_release(requested: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let version_no_v = resolve_dist_version(requested);
    let clean = version_no_v.trim_start_matches('v').to_string();
    let full_version = format!("v{clean}");

    let plat = get_dist_platform();
    let ver_dir = get_node_cache_root().join(&clean);
    let bin_relative = node_bin_relative();
    let expected_bin = ver_dir.join(bin_relative);

    if expected_bin.exists() {
        return Ok(expected_bin);
    }

    fs::create_dir_all(&ver_dir)?;

    let archive_name = archive_for(&clean);
    let archive_url = format!("{}/{}/{}", dist_base_url(), full_version, archive_name);
    let archive_path = get_node_cache_root().join(&archive_name);

    if archive_path.exists() {
        let _ = fs::remove_file(&archive_path);
    }

    eprintln!(
        "ntsx: downloading Node.js {full_version} ({}-{})...",
        plat,
        get_dist_arch()
    );

    let curl = Command::new("curl")
        .args([
            "-fL",
            "--show-error",
            "--progress-bar",
            "--connect-timeout",
            "15",
            "--max-time",
            "600",
            "-H",
            "User-Agent: ntsx",
            "-o",
        ])
        .arg(&archive_path)
        .arg(&archive_url)
        .status();
    let downloaded = match curl {
        Ok(status) => status.success(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let wget = Command::new("wget")
                .arg("--show-progress")
                .arg("-O")
                .arg(&archive_path)
                .arg(&archive_url)
                .status();
            match wget {
                Ok(status) => status.success(),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    let _ = fs::remove_file(&archive_path);
                    return Err(
                        "Failed to download Node.js: neither 'curl' nor 'wget' is available in this environment.\n\
                         Hint: install a downloader and CA certificates, for example:\n\
                         \x20 Debian/Ubuntu: apt-get update && apt-get install -y curl ca-certificates\n\
                         \x20 Alpine:        apk add curl ca-certificates\n\
                         \x20 If Node.js is already installed on the host, use it directly with `--node system`."
                            .into(),
                    );
                }
                Err(err) => {
                    let _ = fs::remove_file(&archive_path);
                    return Err(format!("Failed to run wget: {err}").into());
                }
            }
        }
        Err(err) => {
            let _ = fs::remove_file(&archive_path);
            return Err(format!("Failed to run curl: {err}").into());
        }
    };

    if !downloaded {
        let _ = fs::remove_file(&archive_path);
        return Err(format!(
            "Failed to download Node.js from {archive_url}.\n\
             Hint: check network/proxy settings and that CA certificates are installed\n\
             (Debian/Ubuntu: `apt-get install -y ca-certificates`; Alpine: `apk add ca-certificates`),\n\
             or use an existing Node.js with `--node system`."
        )
        .into());
    }

    eprintln!("ntsx: extracting Node.js {full_version}...");
    let extract_result = extract_archive(&archive_path, plat);
    let _ = fs::remove_file(&archive_path);
    extract_result?;

    let extracted_folder =
        get_node_cache_root().join(format!("node-v{clean}-{plat}-{}", get_dist_arch()));
    if extracted_folder.exists() {
        if let Ok(entries) = fs::read_dir(&extracted_folder) {
            for entry in entries.flatten() {
                let target = ver_dir.join(entry.file_name());
                let _ = fs::remove_file(&target);
                let _ = fs::remove_dir_all(&target);
                let _ = fs::rename(entry.path(), target);
            }
        }
        let _ = fs::remove_dir_all(&extracted_folder);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if expected_bin.exists() {
            let _ = fs::set_permissions(&expected_bin, fs::Permissions::from_mode(0o755));
        }
    }

    if expected_bin.exists() {
        Ok(expected_bin)
    } else {
        Err(format!("Node binary not found at {}", expected_bin.display()).into())
    }
}

fn default_node_request() -> String {
    std::env::var("NTSX_DEFAULT_NODE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "26.15.0".to_string())
}

pub async fn resolve_node_binary(
    version: Option<&str>,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let requested = version.map(str::trim).filter(|v| !v.is_empty());

    // No `--node` (or `--node system`) means: use what the machine already has,
    // whether it is on PATH or installed by nvm/fnm/n. Only download when there is
    // truly no Node, so ntsx also works in a bare container.
    if requested.is_none_or(is_system_request) {
        if let Some(host_node) = which_node() {
            return Ok(host_node);
        }
        if let Some(managed) = NodeSearch::from_env().best() {
            return Ok(managed);
        }
        let fallback = default_node_request();
        return download_node_release(&fallback).await;
    }

    let requested = requested.unwrap();
    if is_latest_request(requested) || is_lts_request(requested) {
        return download_node_release(requested).await;
    }

    if let Some(cached) = get_cached_node_binary(requested).await {
        return Ok(cached);
    }

    let resolved = resolve_dist_version(requested);
    if let Some(cached) = get_cached_node_binary(&resolved).await {
        return Ok(cached);
    }

    download_node_release(&resolved).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn scratch(name: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ntsx-node-search-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"fake node").unwrap();
    }

    #[test]
    fn parses_versions_with_or_without_v() {
        assert_eq!(parse_version("v26.15.0"), Some((26, 15, 0)));
        assert_eq!(parse_version("26"), Some((26, 0, 0)));
        assert_eq!(parse_version("1.2.3-rc.1"), Some((1, 2, 3)));
        assert_eq!(parse_version("not-a-version"), None);
    }

    #[test]
    fn classifies_system_latest_and_lts_requests() {
        for value in ["", "current", "system", "host", "default", " SYSTEM "] {
            assert!(is_system_request(value), "{value:?}");
        }
        for value in ["latest", "node", "*", "x"] {
            assert!(is_latest_request(value), "{value:?}");
        }
        for value in ["lts", "lts/*", "lts-latest", "lts/latest"] {
            assert!(is_lts_request(value), "{value:?}");
        }
        assert!(!is_system_request("26"));
        assert!(!is_latest_request("26"));
        assert!(!is_lts_request("26"));
    }

    #[test]
    fn fallback_versions_are_concrete() {
        assert_eq!(fallback_dist_version("26"), "26.15.0");
        assert_eq!(fallback_dist_version("20.18.0"), "20.18.0");
        assert_eq!(fallback_dist_version("latest"), "26.15.0");
        assert_eq!(fallback_dist_version("lts"), "26.15.0");
        assert_eq!(fallback_dist_version("19"), "19.0.0");
    }

    #[test]
    fn latest_matching_ignores_prereleases() {
        let index = vec![
            ("v26.15.0".to_string(), true),
            ("v27.0.0-alpha.0.3.0".to_string(), false),
        ];
        assert_eq!(
            latest_matching(&index, None, false),
            Some("26.15.0".to_string())
        );
        assert_eq!(
            latest_matching(&index, None, true),
            Some("26.15.0".to_string())
        );
    }

    #[test]
    fn dist_platform_and_arch_are_known_node_names() {
        assert!(matches!(get_dist_platform(), "linux" | "darwin" | "win"));
        assert!(!get_dist_arch().is_empty());
        assert!(!archive_for("26.15.0").is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn best_manager_prefers_highest_nvm_version() {
        let root = scratch("nvm");
        let v20 = root.join(if cfg!(windows) {
            "versions/node/v20.1.0/bin/node.exe"
        } else {
            "versions/node/v20.1.0/bin/node"
        });
        let v26 = root.join(if cfg!(windows) {
            "versions/node/v26.15.0/bin/node.exe"
        } else {
            "versions/node/v26.15.0/bin/node"
        });
        write_file(&v20);
        write_file(&v26);
        let search = NodeSearch {
            home: root.join("home"),
            nvm_dir: Some(root.clone()),
            ..NodeSearch::default()
        };
        assert_eq!(search.best(), Some(v26));
    }

    #[test]
    fn best_manager_walks_nvm_windows_layout() {
        let root = scratch("nvm-win");
        let v18 = root.join("v18.20.0/node.exe");
        let v26 = root.join("v26.15.0/node.exe");
        write_file(&v18);
        write_file(&v26);
        let search = NodeSearch {
            home: root.join("home"),
            nvm_home: Some(root.clone()),
            ..NodeSearch::default()
        };
        let best = search.best();
        if cfg!(windows) {
            assert_eq!(best, Some(v26));
        } else {
            // The nvm-windows layout is only probed on Windows.
            assert_eq!(best, None);
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn best_manager_reads_fnm_layout() {
        let root = scratch("fnm");
        let v26 = root.join(if cfg!(windows) {
            "node-versions/v26.15.0/installation/bin/node.exe"
        } else {
            "node-versions/v26.15.0/installation/bin/node"
        });
        write_file(&v26);
        let search = NodeSearch {
            home: root.join("home"),
            fnm_dir: Some(root.clone()),
            ..NodeSearch::default()
        };
        assert_eq!(search.best(), Some(v26));
    }

    #[test]
    fn best_manager_reads_fnm_multishell_and_n_prefix() {
        let root = scratch("fnm-multi");
        let multishell = root.join("multishell");
        let node = multishell.join(if cfg!(windows) {
            "bin/node.exe"
        } else {
            "bin/node"
        });
        write_file(&node);
        let search = NodeSearch {
            home: root.join("home"),
            fnm_multishell: Some(multishell),
            ..NodeSearch::default()
        };
        assert_eq!(search.best(), Some(node));

        let prefix = scratch("n-prefix");
        let n_node = prefix.join(if cfg!(windows) {
            "bin/node.exe"
        } else {
            "bin/node"
        });
        write_file(&n_node);
        let search = NodeSearch {
            home: prefix.join("home"),
            n_prefix: Some(prefix),
            ..NodeSearch::default()
        };
        if cfg!(not(windows)) {
            assert_eq!(search.best(), Some(n_node));
        }
    }

    #[test]
    fn best_manager_reads_user_local_bin_and_scoop_shims() {
        let root = scratch("local-bin");
        let local = root.join(if cfg!(windows) {
            "home/.local/bin/node.exe"
        } else {
            "home/.local/bin/node"
        });
        write_file(&local);
        let search = NodeSearch {
            home: root.join("home"),
            ..NodeSearch::default()
        };
        assert_eq!(search.best(), Some(local));

        let scoop_root = scratch("scoop");
        let scoop = scoop_root.join(if cfg!(windows) {
            "home/scoop/shims/node.exe"
        } else {
            "home/scoop/shims/node"
        });
        write_file(&scoop);
        let search = NodeSearch {
            home: scoop_root.join("home"),
            ..NodeSearch::default()
        };
        assert_eq!(search.best(), Some(scoop));
    }

    #[test]
    fn best_manager_reads_appdata_nvm_and_fnm_layouts() {
        let root = scratch("appdata");
        let appdata = root.join("AppData/Roaming");
        let local = root.join("AppData/Local");

        let nvm = if cfg!(windows) {
            appdata.join("nvm/v26.15.0/node.exe")
        } else {
            if cfg!(windows) {
                appdata.join("nvm/v26.15.0/node.exe")
            } else {
                appdata.join("nvm/v26.15.0/bin/node")
            }
        };
        write_file(&nvm);
        let search = NodeSearch {
            home: root.join("home"),
            appdata: Some(appdata.clone()),
            ..NodeSearch::default()
        };
        assert_eq!(search.best(), Some(nvm));

        let fnm = if cfg!(windows) {
            local.join("fnm/node-versions/v26.15.0/installation/node.exe")
        } else {
            if cfg!(windows) {
                local.join("fnm/node-versions/v26.15.0/installation/node.exe")
            } else {
                local.join("fnm/node-versions/v26.15.0/installation/bin/node")
            }
        };
        write_file(&fnm);
        let search = NodeSearch {
            home: root.join("home"),
            local_appdata: Some(local.clone()),
            ..NodeSearch::default()
        };
        assert_eq!(search.best(), Some(fnm));
    }

    #[test]
    fn best_manager_reads_volta_from_local_appdata() {
        let root = scratch("volta");
        let local = root.join("AppData/Local");
        let node = if cfg!(windows) {
            local.join("Volta/bin/node.exe")
        } else {
            local.join(if cfg!(windows) {
                "Volta/bin/node.exe"
            } else {
                "Volta/bin/node"
            })
        };
        write_file(&node);
        let search = NodeSearch {
            home: root.join("home"),
            local_appdata: Some(local),
            ..NodeSearch::default()
        };
        assert_eq!(search.best(), Some(node));
    }

    #[cfg(not(windows))]
    #[test]
    fn candidates_are_unique_and_ignore_missing_files() {
        let root = scratch("unique");
        let node = root.join(if cfg!(windows) {
            "versions/node/v26.15.0/bin/node.exe"
        } else {
            "versions/node/v26.15.0/bin/node"
        });
        write_file(&node);
        let search = NodeSearch {
            home: root.join("home"),
            nvm_dir: Some(root.clone()),
            ..NodeSearch::default()
        };
        let found = search.candidates();
        assert_eq!(found.iter().filter(|p| *p == &node).count(), 1);
        assert!(found.iter().all(|p| p.is_file()));
    }
}
