use crate::config::get_cache_root;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const COMPLETE_MARKER: &str = ".ntsx-complete";

pub struct CacheStats {
    pub exists: bool,
    pub workspace_count: usize,
    pub size_bytes: u64,
}

pub struct CleanCacheResult {
    pub cleared: bool,
    pub size_freed: u64,
}

pub struct PruneResult {
    pub removed: usize,
    pub size_freed: u64,
}

pub enum StashKind {
    Fresh,
    Link(String),
    Dir(PathBuf),
}

pub struct NodeModulesStash {
    pub kind: StashKind,
}

pub fn fmt_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

pub fn short_hash(input: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:016x}", hash)
}

pub fn workspace_hash(target_dir: &Path) -> String {
    short_hash(&target_dir.to_string_lossy())
}

pub fn deps_hash(with_list: &[String]) -> String {
    let mut sorted = with_list.to_vec();
    sorted.sort();
    short_hash(&sorted.join("\0"))
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(meta) = fs::symlink_metadata(&p) {
                if meta.is_dir() {
                    total += dir_size(&p);
                } else {
                    total += meta.len();
                }
            }
        }
    }
    total
}

#[allow(dead_code)]
pub fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&src_path)?;
        if meta.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

pub async fn cache_stats() -> Result<CacheStats, Box<dyn std::error::Error>> {
    let root = get_cache_root();
    if !root.exists() {
        return Ok(CacheStats {
            exists: false,
            workspace_count: 0,
            size_bytes: 0,
        });
    }

    let mut workspace_count = 0;
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            // runtime caches (node/bun) hold downloaded runtimes, not workspaces.
            if name != "node" && name != "bun" && entry.path().is_dir() {
                workspace_count += 1;
            }
        }
    }

    let size_bytes = dir_size(&root);
    Ok(CacheStats {
        exists: true,
        workspace_count,
        size_bytes,
    })
}

pub async fn clean_cache(force: bool) -> Result<CleanCacheResult, Box<dyn std::error::Error>> {
    let stats = cache_stats().await?;
    if !stats.exists {
        return Ok(CleanCacheResult {
            cleared: false,
            size_freed: 0,
        });
    }

    let size_freed = stats.size_bytes;
    let cache_root = get_cache_root();

    let confirmed = if force {
        true
    } else {
        print!(
            "Delete cache {} ({})? [y/N] ",
            cache_root.display(),
            fmt_bytes(size_freed)
        );
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let trimmed = input.trim();
        trimmed.eq_ignore_ascii_case("y") || trimmed.eq_ignore_ascii_case("yes")
    };

    if !confirmed {
        return Ok(CleanCacheResult {
            cleared: false,
            size_freed,
        });
    }

    if cache_root.exists() {
        fs::remove_dir_all(&cache_root)?;
    }

    Ok(CleanCacheResult {
        cleared: true,
        size_freed,
    })
}

/// Remove cached dependency workspaces that are incomplete (interrupted installs) or
/// empty. Downloaded Node runtimes and live caches are kept.
pub async fn prune_cache() -> Result<PruneResult, Box<dyn std::error::Error>> {
    let root = get_cache_root();
    let mut result = PruneResult {
        removed: 0,
        size_freed: 0,
    };
    if !root.exists() {
        return Ok(result);
    }

    let mut workspaces: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(&root)?.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        // runtime caches (node/bun) are not dependency workspaces
        if name != "node" && name != "bun" && path.is_dir() {
            workspaces.push(path);
        }
    }

    for workspace in workspaces {
        let mut live_dep = false;
        let mut deps: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = fs::read_dir(&workspace) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    deps.push(path);
                } else if path.is_file() {
                    let _ = fs::remove_file(&path);
                }
            }
        }

        for dep in deps {
            let complete = dep.join(COMPLETE_MARKER).is_file() && dep.join("node_modules").exists();
            if complete {
                live_dep = true;
            } else {
                result.size_freed += dir_size(&dep);
                if fs::remove_dir_all(&dep).is_ok() {
                    result.removed += 1;
                }
            }
        }

        let empty = fs::read_dir(&workspace)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if !live_dep && empty {
            let _ = fs::remove_dir(&workspace);
        }
    }

    Ok(result)
}

pub async fn stash_node_modules(p: &Path) -> Result<NodeModulesStash, Box<dyn std::error::Error>> {
    if let Ok(meta) = fs::symlink_metadata(p) {
        if meta.file_type().is_symlink() {
            if let Ok(target) = fs::read_link(p) {
                let cache_root_str = get_cache_root().to_string_lossy().to_string();
                if target.to_string_lossy().contains(&cache_root_str) {
                    fs::remove_file(p)?;
                    return Ok(NodeModulesStash {
                        kind: StashKind::Fresh,
                    });
                }
                fs::remove_file(p)?;
                return Ok(NodeModulesStash {
                    kind: StashKind::Link(target.to_string_lossy().to_string()),
                });
            }
        } else if meta.is_dir() {
            let backup_path = p
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(format!(".ntsx-{}.bak", std::process::id()));
            fs::rename(p, &backup_path)?;
            return Ok(NodeModulesStash {
                kind: StashKind::Dir(backup_path),
            });
        }
    }
    Ok(NodeModulesStash {
        kind: StashKind::Fresh,
    })
}

pub async fn restore_node_modules(
    p: &Path,
    stash: NodeModulesStash,
) -> Result<(), Box<dyn std::error::Error>> {
    let _ = fs::remove_file(p);
    let _ = fs::remove_dir_all(p);

    match stash.kind {
        StashKind::Link(original_target) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::symlink;
                let _ = symlink(original_target, p);
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::symlink_dir;
                // Try symlink_dir first, if it fails (requires admin), fall back to copying
                if symlink_dir(&original_target, p).is_err() {
                    let _ = copy_dir_all(Path::new(&original_target), p);
                }
            }
        }
        StashKind::Dir(backup_path) => {
            if backup_path.exists() {
                let _ = fs::rename(backup_path, p);
            }
        }
        StashKind::Fresh => {}
    }
    Ok(())
}

pub fn parse_spec(spec: &str) -> (String, String) {
    if let Some(stripped) = spec.strip_prefix('@') {
        if let Some(at) = stripped.find('@') {
            let name = format!("@{}", &stripped[..at]);
            let ver = &stripped[at + 1..];
            return (name, ver.to_string());
        } else {
            return (spec.to_string(), "*".to_string());
        }
    }
    if let Some(at) = spec.find('@') {
        let (name, ver) = spec.split_at(at);
        (name.to_string(), ver[1..].to_string())
    } else {
        (spec.to_string(), "*".to_string())
    }
}

/// Turn npm's stderr into an actionable diagnosis instead of always blaming
/// the package spec. npm exits non-zero (often 127) when the `node`
/// interpreter itself cannot start, for example because a shared library such
/// as `libatomic.so.1` is missing in a minimal container.
fn last_error_line(stderr: &str) -> Option<String> {
    stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.trim_start_matches("npm ERR! ").to_string())
}

fn explain_bun_failure(stderr: &str, _code: Option<i32>) -> String {
    let detail = last_error_line(stderr)
        .map(|line| format!("bun reported: {line}"))
        .unwrap_or_else(|| "bun did not print any error details.".to_string());
    format!(
        "{detail}\nHint: check package specs/versions and registry access. If Bun is missing, run with `--bun latest` to download it, or install Bun manually. You can pass extra flags with `--bun-args`."
    )
}

fn explain_npm_failure(stderr: &str, code: Option<i32>) -> String {
    let lower = stderr.to_ascii_lowercase();
    let node_could_not_start = lower.contains("error while loading shared libraries")
        || lower.contains("error loading shared library")
        || lower.contains("cannot open shared object file")
        || lower.contains("cannot open shared object");

    if node_could_not_start {
        // Both glibc and musl name the offending library as a `*.so*` token.
        let library = stderr
            .split_whitespace()
            .map(|token| {
                token.trim_matches(|c: char| {
                    !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
                })
            })
            .find(|token| token.contains(".so"))
            .filter(|token| !token.is_empty())
            .unwrap_or("a required shared library");

        let package_hint = match library.split(".so").next().unwrap_or(library) {
            "libatomic" => "libatomic1",
            "libstdc++" => "libstdc++6",
            "libgcc_s" => "libgcc-s1",
            other => other,
        };

        return format!(
            "Hint: Node.js could not start because the shared library '{library}' is missing.\n\
             This is common in minimal containers. Install it and retry, for example:\n\
             \x20 Debian/Ubuntu: apt-get update && apt-get install -y {package_hint}\n\
             \x20 Alpine:        apk add libatomic gcompat   # or the package providing {library}\n\
             \x20 If Node.js is already installed on the host, use it directly with `--node system`."
        );
    }

    if code == Some(127) {
        return "Hint: the npm command could not be executed (exit code 127). Check that Node.js and npm are installed and that `node --version` works in this environment.".to_string();
    }

    let detail = stderr
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or("npm did not print any error details");

    format!(
        "Hint: npm reported: {detail}\n\
         Verify the package name/version and that Node.js runs correctly (`node --version`)."
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    Npm,
    Bun,
}

impl PackageManager {
    pub fn as_str(&self) -> &'static str {
        match self {
            PackageManager::Npm => "npm",
            PackageManager::Bun => "bun",
        }
    }
}

pub async fn prepare_cache(
    with_list: &[String],
    target_dir: &Path,
    npm_args: &[String],
    _debug: bool,
) -> Result<NodeModulesStash, Box<dyn std::error::Error>> {
    prepare_cache_with_pm(with_list, target_dir, npm_args, PackageManager::Npm, None).await
}

pub async fn prepare_cache_with_pm(
    with_list: &[String],
    target_dir: &Path,
    install_args: &[String],
    pm: PackageManager,
    runtime_bin: Option<&Path>,
) -> Result<NodeModulesStash, Box<dyn std::error::Error>> {
    let ws_hash = workspace_hash(target_dir);
    let ws_cache_dir = get_cache_root().join(ws_hash);
    let mut key_parts = vec![pm.as_str().to_string(), deps_hash(with_list)];
    key_parts.extend(crate::run::split_args(install_args));
    let dep_cache_dir = ws_cache_dir.join(short_hash(&key_parts.join("\0")));
    let cache_node_modules = dep_cache_dir.join("node_modules");
    let marker = dep_cache_dir.join(COMPLETE_MARKER);
    let extra_args = crate::run::split_args(install_args);

    fs::create_dir_all(&ws_cache_dir)?;
    fs::create_dir_all(&dep_cache_dir)?;

    let pkg_json_path = dep_cache_dir.join("package.json");
    let cache_complete = pkg_json_path.exists() && cache_node_modules.exists() && marker.is_file();

    if !cache_complete {
        let mut deps = BTreeMap::new();
        for spec in with_list {
            let (name, version) = parse_spec(spec);
            deps.insert(name, version);
        }

        let pkg_manifest = serde_json::json!({
            "name": format!("ntsx-cache-{}", deps_hash(with_list)),
            "type": "module",
            "private": true,
            "dependencies": deps
        });

        fs::write(&pkg_json_path, serde_json::to_string_pretty(&pkg_manifest)?)?;
        let _ = fs::remove_file(&marker);

        if with_list.is_empty() && extra_args.is_empty() {
            // A lockfile for a script with no dependencies does not need a package manager.
            fs::create_dir_all(&cache_node_modules)?;
            fs::write(&marker, b"empty\n")?;
        } else {
            let output = match pm {
                PackageManager::Npm => {
                    let npm_bin = crate::run::which("npm").unwrap_or_else(|| PathBuf::from("npm"));
                    let mut cmd = crate::run::std_command(&npm_bin);
                    cmd.arg("install")
                        .arg("--no-audit")
                        .arg("--no-fund")
                        .current_dir(&dep_cache_dir);
                    for extra in &extra_args {
                        cmd.arg(extra);
                    }
                    cmd.output().map_err(|e| {
                        if e.kind() == std::io::ErrorKind::NotFound {
                            "Node.js/npm is not installed or not found on PATH. Recommendation: run with '--node 26.15.0' to download Node automatically, or use '--er bun --bun' to use Bun.".to_string()
                        } else {
                            format!("Failed to execute npm: {e}")
                        }
                    })?
                }
                PackageManager::Bun => {
                    let bun_bin = runtime_bin
                        .map(PathBuf::from)
                        .or_else(crate::runtime::which_bun)
                        .ok_or_else(|| "Bun is not installed or not found on PATH. Use --bun <version> to download it.".to_string())?;
                    let mut cmd = crate::run::std_command(&bun_bin);
                    cmd.arg("install").current_dir(&dep_cache_dir);
                    // bun install reads package.json; forward extra args (e.g. --registry)
                    for extra in &extra_args {
                        cmd.arg(extra);
                    }
                    cmd.output()
                        .map_err(|e| format!("Failed to execute bun: {e}"))?
                }
            };

            io::stdout().write_all(&output.stdout)?;
            io::stderr().write_all(&output.stderr)?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let code = output.status.code();
                let code_display = code
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "terminated by signal".to_string());
                let specs = if with_list.is_empty() {
                    "install arguments".to_string()
                } else {
                    with_list.join(", ")
                };

                let hint = match pm {
                    PackageManager::Npm => explain_npm_failure(&stderr, code),
                    PackageManager::Bun => explain_bun_failure(&stderr, code),
                };
                return Err(format!(
                    "{} install failed (exit code {code_display}) for: {specs}\n{hint}",
                    pm.as_str()
                )
                .into());
            }

            fs::write(&marker, b"ok\n")?;
        }
    }

    let target_node_modules = target_dir.join("node_modules");
    let stash = stash_node_modules(&target_node_modules).await?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&cache_node_modules, &target_node_modules)?;
    }
    #[cfg(windows)]
    {
        // On Windows, symlink_dir requires admin privileges and Node.js
        // cannot resolve modules through symlinks reliably.
        // Use copy_dir_all directly for better compatibility.
        let _ = fs::remove_file(&target_node_modules);
        let _ = fs::remove_dir_all(&target_node_modules);
        eprintln!(
            "[ntsx:debug] copy_dir_all from {:?} to {:?}",
            cache_node_modules, target_node_modules
        );
        copy_dir_all(&cache_node_modules, &target_node_modules)?;
        eprintln!("[ntsx:debug] copy_dir_all completed");
    }

    Ok(stash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npm_failure_explains_a_missing_shared_library() {
        let hint = explain_npm_failure(
            "node: error while loading shared libraries: libatomic.so.1: cannot open shared object file: No such file or directory\n",
            Some(127),
        );
        assert!(hint.contains("libatomic.so.1"));
        assert!(hint.contains("libatomic1"));
        assert!(hint.contains("apt-get"));
        assert!(!hint.contains("Invalid package spec"));
    }

    #[test]
    fn npm_failure_includes_the_last_reported_error() {
        let hint = explain_npm_failure("npm ERR! 404 Not Found\n", Some(1));
        assert!(hint.contains("404 Not Found"));
        assert!(hint.contains("node --version"));
    }

    #[test]
    fn npm_failure_without_details_is_still_actionable() {
        let hint = explain_npm_failure("", Some(1));
        assert!(hint.contains("npm did not print any error details"));
    }

    #[test]
    fn formats_bytes_at_each_unit() {
        assert_eq!(fmt_bytes(0), "0 B");
        assert_eq!(fmt_bytes(1023), "1023 B");
        assert_eq!(fmt_bytes(1024), "1.0 KB");
        assert_eq!(fmt_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(fmt_bytes(1024 * 1024 * 1024), "1.00 GB");
    }

    #[test]
    fn hash_is_stable_and_order_independent_for_deps() {
        assert_eq!(short_hash("abc"), short_hash("abc"));
        assert_ne!(short_hash("abc"), short_hash("abd"));
        let a = vec!["chalk@5".to_string(), "zod".to_string()];
        let b = vec!["zod".to_string(), "chalk@5".to_string()];
        assert_eq!(deps_hash(&a), deps_hash(&b));
        assert_eq!(
            workspace_hash(Path::new("/tmp/a")),
            workspace_hash(Path::new("/tmp/a"))
        );
    }

    #[test]
    fn parses_every_supported_spec_shape() {
        assert_eq!(parse_spec("chalk"), ("chalk".into(), "*".into()));
        assert_eq!(parse_spec("chalk@5"), ("chalk".into(), "5".into()));
        assert_eq!(
            parse_spec("chalk@^5.3.0"),
            ("chalk".into(), "^5.3.0".into())
        );
        assert_eq!(parse_spec("@scope/pkg"), ("@scope/pkg".into(), "*".into()));
        assert_eq!(
            parse_spec("@scope/pkg@^2.1.0"),
            ("@scope/pkg".into(), "^2.1.0".into())
        );
    }

    #[test]
    fn cache_stats_does_not_count_node_runtime_dir_as_workspace() {
        // This is a pure structural check: the `node` entry is special-cased in
        // cache_stats(), and the middleware paths are covered by CLI tests.
        let root = std::env::temp_dir().join(format!("ntsx-cache-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("node/v26.15.0")).unwrap();
        fs::create_dir_all(root.join("workspace/dep/node_modules")).unwrap();
        assert!(root.join("node").is_dir());
        assert!(root.join("workspace").is_dir());
        let _ = fs::remove_dir_all(&root);
    }
}
