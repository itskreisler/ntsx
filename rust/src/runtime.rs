use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeKind {
    Node,
    Tsx,
    Bun,
}

impl RuntimeKind {
    #[expect(dead_code, reason = "kept for future runtime dispatch/refactors")]
    pub fn as_str(&self) -> &'static str {
        match self {
            RuntimeKind::Node => "node",
            RuntimeKind::Tsx => "tsx",
            RuntimeKind::Bun => "bun",
        }
    }

    pub fn from_str_loose(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "node" => Ok(RuntimeKind::Node),
            "tsx" => Ok(RuntimeKind::Tsx),
            "bun" => Ok(RuntimeKind::Bun),
            other => Err(format!(
                "Invalid runtime value: '{other}'. Allowed values are 'node', 'tsx', or 'bun'."
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RuntimeSelection {
    pub kind: RuntimeKind,
    /// Requested version (node or bun). None means system/default.
    pub requested_version: Option<String>,
}

impl RuntimeSelection {
    pub fn is_bun(&self) -> bool {
        self.kind == RuntimeKind::Bun
    }
}

pub fn normalize_runtime_name(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

pub fn parse_runtime_kind(name: &str) -> Result<RuntimeKind, String> {
    RuntimeKind::from_str_loose(name)
}

/// Decide the effective runtime.
/// Rules:
/// - explicit --bun (version selector present) implies bun unless eval-runtime was explicitly set to node/tsx?
///   We treat bun_version Some as a strong preference for bun when eval_runtime is default/tsxish for scripts.
/// - --eval-runtime / --er selects runtime.
pub fn select_runtime(
    eval_runtime: &str,
    bun_version: Option<&str>,
    node_version: Option<&str>,
    metadata_runtime: Option<&str>,
) -> Result<RuntimeSelection, String> {
    let explicit_er = normalize_runtime_name(eval_runtime);
    let er_kind = parse_runtime_kind(&explicit_er)?;

    // If user passed --bun, prefer bun unless they explicitly asked for node/tsx via --er.
    // But --er default is tsx, so we need a signal: bun_version presence means bun.
    let kind = if bun_version.is_some() {
        match er_kind {
            RuntimeKind::Node | RuntimeKind::Tsx => {
                // If user explicitly set --er bun it will be Bun; if they set node/tsx but also --bun,
                // --bun wins as the more specific selector for "use this bun".
                // Exception: keep explicit node/tsx? Better: --bun implies bun runtime.
                RuntimeKind::Bun
            }
            RuntimeKind::Bun => RuntimeKind::Bun,
        }
    } else if er_kind == RuntimeKind::Bun {
        RuntimeKind::Bun
    } else if let Some(meta) = metadata_runtime {
        // metadata runtime applies when user didn't force bun and didn't pick bun via er.
        parse_runtime_kind(meta)?
    } else {
        er_kind
    };

    let requested_version = match kind {
        RuntimeKind::Bun => bun_version.map(|s| s.to_string()),
        RuntimeKind::Node | RuntimeKind::Tsx => node_version.map(|s| s.to_string()),
    };

    // Sanity: --node and --bun together is ambiguous.
    if bun_version.is_some() && node_version.is_some() {
        return Err("Cannot use --bun and --node together. Choose one runtime selector.".into());
    }

    Ok(RuntimeSelection {
        kind,
        requested_version,
    })
}

pub fn bun_binary_name() -> &'static str {
    if cfg!(windows) {
        "bun.exe"
    } else {
        "bun"
    }
}

pub fn which_bun() -> Option<PathBuf> {
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let cand = dir.join(bun_binary_name());
            if cand.is_file() {
                return Some(cand);
            }
            #[cfg(windows)]
            {
                let cmd = dir.join("bun.cmd");
                if cmd.is_file() {
                    return Some(cmd);
                }
            }
        }
    }
    None
}

fn bun_cache_root() -> PathBuf {
    crate::config::get_cache_root().join("bun")
}

fn bun_bin_relative() -> &'static str {
    if cfg!(windows) {
        "bun.exe"
    } else {
        "bun"
    }
}

fn bun_target() -> Result<&'static str, String> {
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        return Err("Unsupported OS for automatic Bun download".into());
    };
    let arch = if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        return Err("Unsupported architecture for automatic Bun download".into());
    };
    // musl baseline for linux? bun provides linux-x64, linux-x64-musl, linux-aarch64 etc.
    // We'll prefer baseline/musl detection lightly.
    Ok(match (os, arch) {
        ("windows", "x64") => "bun-windows-x64",
        ("windows", "aarch64") => "bun-windows-aarch64",
        ("darwin", "x64") => "bun-darwin-x64",
        ("darwin", "aarch64") => "bun-darwin-aarch64",
        ("linux", "x64") => {
            // prefer baseline? use standard; musl users may need musl build.
            if cfg!(target_env = "musl") {
                "bun-linux-x64-musl"
            } else {
                "bun-linux-x64"
            }
        }
        ("linux", "aarch64") => {
            if cfg!(target_env = "musl") {
                "bun-linux-aarch64-musl"
            } else {
                "bun-linux-aarch64"
            }
        }
        _ => return Err("Unsupported Bun target".into()),
    })
}

fn normalize_bun_version(requested: &str) -> String {
    let v = requested
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V');
    if v.is_empty() || v == "latest" {
        "latest".to_string()
    } else {
        v.to_string()
    }
}

pub fn get_cached_bun_binary(version: &str) -> Option<PathBuf> {
    let ver = normalize_bun_version(version);
    let bin = bun_cache_root().join(&ver).join(bun_bin_relative());
    if bin.is_file() {
        Some(bin)
    } else {
        None
    }
}

fn parse_semver_like(name: &str) -> Option<(u64, u64, u64)> {
    let n = name.trim().trim_start_matches('v');
    let mut parts = n.split('.');
    let a = parts.next()?.parse().ok()?;
    let b = parts.next().unwrap_or("0").parse().ok()?;
    let c = parts
        .next()
        .unwrap_or("0")
        .split('-')
        .next()
        .unwrap_or("0")
        .parse()
        .ok()?;
    Some((a, b, c))
}

/// Returns the newest Bun version already downloaded in cache (by semver-ish name), if any.
pub fn latest_cached_bun_binary() -> Option<(String, PathBuf)> {
    let root = bun_cache_root();
    let mut best: Option<((u64, u64, u64), String, PathBuf)> = None;
    let entries = std::fs::read_dir(root).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if name == "latest" {
            continue;
        }
        let bin = p.join(bun_bin_relative());
        if !bin.is_file() {
            continue;
        }
        if let Some(v) = parse_semver_like(&name) {
            let replace = match &best {
                None => true,
                Some((bv, _, _)) => v > *bv,
            };
            if replace {
                best = Some((v, name.clone(), bin));
            }
        }
    }
    best.map(|(_, name, bin)| (name, bin))
}

pub async fn download_bun_release(requested: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let ver = normalize_bun_version(requested);
    let target = bun_target().map_err(|e| e.to_string())?;
    let (url, folder_ver) = if ver == "latest" {
        (
            format!(
                "https://github.com/oven-sh/bun/releases/latest/download/{}.zip",
                target
            ),
            "latest".to_string(),
        )
    } else {
        (
            format!(
                "https://github.com/oven-sh/bun/releases/download/bun-v{}/{}.zip",
                ver, target
            ),
            ver.clone(),
        )
    };

    let ver_dir = bun_cache_root().join(&folder_ver);
    let expected = ver_dir.join(bun_bin_relative());
    if expected.is_file() {
        return Ok(expected);
    }
    std::fs::create_dir_all(&ver_dir)?;

    let archive_path = bun_cache_root().join(format!("{}.zip", target));
    if archive_path.exists() {
        let _ = std::fs::remove_file(&archive_path);
    }

    eprintln!("ntsx: downloading Bun {} ({})...", folder_ver, target);

    // try curl then wget
    let curl = std::process::Command::new("curl")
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
        .arg(&url)
        .status();
    let downloaded = match curl {
        Ok(s) => s.success(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let wget = std::process::Command::new("wget")
                .arg("--show-progress")
                .arg("-O")
                .arg(&archive_path)
                .arg(&url)
                .status();
            match wget {
                Ok(s) => s.success(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    let _ = std::fs::remove_file(&archive_path);
                    return Err("Failed to download Bun: neither 'curl' nor 'wget' is available. Install Bun manually or install curl/wget.".into());
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&archive_path);
                    return Err(format!("Failed to run wget: {e}").into());
                }
            }
        }
        Err(err) => {
            let _ = std::fs::remove_file(&archive_path);
            return Err(format!("Failed to run curl: {err}").into());
        }
    };
    if !downloaded {
        let _ = std::fs::remove_file(&archive_path);
        return Err(format!("Failed to download Bun from {url}. Use an existing Bun with --bun (system PATH) or install Bun manually.").into());
    }

    eprintln!("ntsx: extracting Bun {}...", folder_ver);
    // unzip -o archive -d ver_dir
    let unzip = std::process::Command::new("unzip")
        .arg("-o")
        .arg(&archive_path)
        .arg("-d")
        .arg(&ver_dir)
        .status();
    let extracted = match unzip {
        Ok(s) => s.success(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            // try powershell on windows? or bsdtar/tar
            let tar = std::process::Command::new("tar")
                .args(["-xf"])
                .arg(&archive_path)
                .arg("-C")
                .arg(&ver_dir)
                .status();
            match tar {
                Ok(s) => s.success(),
                Err(_) => {
                    let _ = std::fs::remove_file(&archive_path);
                    return Err(
                        "`unzip` (or tar) not found; required to extract Bun download.".into(),
                    );
                }
            }
        }
        Err(err) => {
            let _ = std::fs::remove_file(&archive_path);
            return Err(format!("Failed to run unzip: {err}").into());
        }
    };
    let _ = std::fs::remove_file(&archive_path);
    if !extracted {
        return Err("Failed to extract Bun archive".into());
    }

    // bun zip contains a folder like bun-windows-x64/bun.exe
    let nested = ver_dir.join(target).join(bun_bin_relative());
    if nested.is_file() && !expected.exists() {
        std::fs::copy(&nested, &expected)?;
    }
    // also sometimes extracted directly
    if !expected.is_file() {
        // search one level deep
        if let Ok(entries) = std::fs::read_dir(&ver_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let cand = p.join(bun_bin_relative());
                    if cand.is_file() {
                        let _ = std::fs::copy(&cand, &expected);
                        break;
                    }
                } else if p.file_name().and_then(|n| n.to_str()) == Some(bun_bin_relative()) {
                    // already there
                }
            }
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if expected.exists() {
            let _ = std::fs::set_permissions(&expected, std::fs::Permissions::from_mode(0o755));
        }
    }

    if expected.is_file() {
        Ok(expected)
    } else {
        Err(format!(
            "Bun binary not found at {} after extraction",
            expected.display()
        )
        .into())
    }
}

pub async fn resolve_bun_binary(
    version: Option<&str>,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let requested = version.map(str::trim).filter(|v| !v.is_empty());
    match requested {
        None => {
            // No explicit --bun version: prefer newest cached download (user previously fetched one),
            // then system bun, then download latest.
            if let Some((_ver, bin)) = latest_cached_bun_binary() {
                return Ok(bin);
            }
            if let Some(b) = which_bun() {
                return Ok(b);
            }
            download_bun_release("latest").await
        }
        Some(v) if v.eq_ignore_ascii_case("system") || v.eq_ignore_ascii_case("current") => {
            which_bun().ok_or_else(|| {
                "Bun runtime requested (--bun system) but 'bun' was not found on PATH.".into()
            })
        }
        Some(v) => {
            let norm = normalize_bun_version(v);
            if norm == "latest" {
                // Prefer newest cached specific version to avoid redundant downloads; fall back to system, then download latest.
                if let Some((_ver, bin)) = latest_cached_bun_binary() {
                    return Ok(bin);
                }
                if let Some(b) = which_bun() {
                    return Ok(b);
                }
                return download_bun_release("latest").await;
            }
            if let Some(cached) = get_cached_bun_binary(&norm) {
                return Ok(cached);
            }
            download_bun_release(&norm).await
        }
    }
}
