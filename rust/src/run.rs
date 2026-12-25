use crate::cache::{parse_spec, restore_node_modules, StashKind};
use crate::node_version::resolve_node_binary;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use tokio::process::Command as AsyncCommand;

pub use crate::runtime::RuntimeKind;

pub struct RunOptions {
    pub with_list: Vec<String>,
    pub script: Option<String>,
    pub eval_code: Option<String>,
    pub script_args: Vec<String>,
    pub eval_runtime: String,
    pub tsx_args: Vec<String>,
    pub node_args: Vec<String>,
    pub npm_args: Vec<String>,
    pub bun_args: Vec<String>,
    pub node_version: Option<String>,
    pub bun_version: Option<String>,
    pub debug: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LockfileDependency {
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LockfileRuntime {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LockfileData {
    pub version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    pub runtime: LockfileRuntime,
    pub dependencies: BTreeMap<String, LockfileDependency>,
}

#[derive(Debug, Default, Clone)]
pub struct ScriptMetadata {
    pub dependencies: Vec<String>,
    pub node: Option<String>,
    pub runtime: Option<String>,
}

pub struct CleanupGuard {
    pub target_node_modules: PathBuf,
    pub stash: Option<crate::cache::NodeModulesStash>,
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        if let Some(stash) = self.stash.take() {
            let target = &self.target_node_modules;
            let _ = fs::remove_file(target);
            let _ = fs::remove_dir_all(target);
            match stash.kind {
                StashKind::Link(ref orig) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::symlink;
                        let _ = symlink(orig, target);
                    }
                    #[cfg(windows)]
                    {
                        use std::os::windows::fs::symlink_dir;
                        if symlink_dir(orig, target).is_err() {
                            let _ = crate::cache::copy_dir_all(std::path::Path::new(orig), target);
                        }
                    }
                }
                StashKind::Dir(ref backup_path) => {
                    if backup_path.exists() {
                        let _ = fs::rename(backup_path, target);
                    }
                }
                StashKind::Fresh => {}
            }
        }
    }
}

pub fn read_lockfile(script_path: &Path) -> Option<LockfileData> {
    let lock_path = format!("{}.lock", script_path.display());
    let content = fs::read_to_string(&lock_path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn parse_script_metadata(script_path: &Path) -> Result<ScriptMetadata, String> {
    let content = match fs::read_to_string(script_path) {
        Ok(c) => c,
        Err(_) => return Ok(ScriptMetadata::default()),
    };
    parse_metadata_string(&content)
}

pub fn parse_metadata_string(content: &str) -> Result<ScriptMetadata, String> {
    let mut target_block: Option<String> = None;
    let mut in_jsdoc = false;
    let mut current_block = String::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("/**") {
            in_jsdoc = true;
            current_block.clear();
            current_block.push_str(line);
            current_block.push('\n');
            if trimmed.contains("*/") {
                in_jsdoc = false;
                if current_block.contains("@ntsx") {
                    target_block = Some(current_block.clone());
                    break;
                }
            }
            continue;
        }

        if in_jsdoc {
            current_block.push_str(line);
            current_block.push('\n');
            if trimmed.contains("*/") {
                in_jsdoc = false;
                if current_block.contains("@ntsx") {
                    target_block = Some(current_block.clone());
                    break;
                }
            }
        }
    }

    let block = match target_block {
        Some(b) => b,
        None => return Ok(ScriptMetadata::default()),
    };

    let mut dependencies = Vec::new();
    let mut node = None;
    let mut runtime = None;

    for line in block.lines() {
        let cleaned = line
            .trim()
            .trim_start_matches("/**")
            .trim_end_matches("*/")
            .trim_start_matches('*')
            .trim();

        if cleaned.is_empty() {
            continue;
        }

        if let Some(idx) = cleaned.find("@with") {
            let after = cleaned[idx + 5..].trim();
            let raw_spec = after
                .trim_end_matches("*/")
                .trim()
                .trim_matches(|c| c == '\'' || c == '"');

            if raw_spec.is_empty() {
                return Err(format!("Invalid @with syntax in line: '{cleaned}'"));
            }

            let spec_token = raw_spec.split_whitespace().next().unwrap_or("");
            if spec_token.is_empty() {
                return Err(format!("Invalid package spec in @with: '{raw_spec}'"));
            }

            let is_scoped = spec_token.starts_with('@');
            let at_idx = if is_scoped {
                spec_token[1..].find('@').map(|i| i + 1)
            } else {
                spec_token.find('@')
            };

            let formatted_spec = if at_idx.is_none() {
                format!("{spec_token}@latest")
            } else {
                spec_token.to_string()
            };

            if !dependencies.contains(&formatted_spec) {
                dependencies.push(formatted_spec);
            }
        }

        if let Some(idx) = cleaned.find("@node") {
            let after = cleaned[idx + 5..].trim();
            if let (Some(start), Some(end)) = (after.find('{'), after.find('}')) {
                if end > start {
                    let ver = after[start + 1..end].trim().to_string();
                    if let Some(ref existing) = node {
                        if existing != &ver {
                            return Err(format!(
                                "Incompatible duplicate @node declarations: '{existing}' and '{ver}'"
                            ));
                        }
                    }
                    node = Some(ver);
                }
            }
        }

        if let Some(idx) = cleaned.find("@runtime") {
            let after = cleaned[idx + 8..].trim();
            if let (Some(start), Some(end)) = (after.find('{'), after.find('}')) {
                if end > start {
                    let rt = after[start + 1..end].trim().to_lowercase();
                    if rt != "node" && rt != "tsx" && rt != "bun" {
                        return Err(format!(
                            "Invalid @runtime value: '{rt}'. Allowed values are 'node', 'tsx', or 'bun'."
                        ));
                    }
                    if let Some(ref existing) = runtime {
                        if existing != &rt {
                            return Err(format!(
                                "Incompatible duplicate @runtime declarations: '{existing}' and '{rt}'"
                            ));
                        }
                    }
                    runtime = Some(rt);
                }
            }
        }
    }

    Ok(ScriptMetadata {
        dependencies,
        node,
        runtime,
    })
}

pub async fn generate_lockfile_with_runtime(
    script_path_str: &str,
    with_list: &[String],
    node_bin: Option<&Path>,
    bun_bin: Option<&Path>,
    runtime_name: &str,
    install_args: &[String],
) -> Result<String, Box<dyn std::error::Error>> {
    let script_path = PathBuf::from(script_path_str);
    let abs_script = fs::canonicalize(&script_path)
        .map_err(|_| format!("Script not found: {script_path_str}"))?;
    let path_str = abs_script.to_string_lossy().to_string();
    let clean_script = if cfg!(windows) && path_str.starts_with(r"\\?\") {
        PathBuf::from(&path_str[4..])
    } else {
        abs_script
    };

    let target_dir = clean_script
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    let meta = parse_script_metadata(&clean_script).unwrap_or_default();
    let mut combined_specs = Vec::new();
    combined_specs.extend(with_list.iter().cloned());
    for dep in meta.dependencies {
        if !combined_specs.contains(&dep) {
            combined_specs.push(dep);
        }
    }

    let installed_node_modules = target_dir.join("node_modules");
    let mut dependencies = BTreeMap::new();

    let use_bun = runtime_name.eq_ignore_ascii_case("bun");

    if !combined_specs.is_empty() {
        let stash = if use_bun {
            crate::cache::prepare_cache_with_pm(
                &combined_specs,
                &target_dir,
                install_args,
                crate::cache::PackageManager::Bun,
                bun_bin,
            )
            .await?
        } else {
            crate::cache::prepare_cache_with_pm(
                &combined_specs,
                &target_dir,
                install_args,
                crate::cache::PackageManager::Npm,
                None,
            )
            .await?
        };

        for spec in &combined_specs {
            let (pkg_name, _) = parse_spec(spec);
            let pkg_json_path = installed_node_modules.join(&pkg_name).join("package.json");

            let dep_info = if let Ok(raw_pkg) = fs::read(&pkg_json_path) {
                let mut hasher = Sha256::new();
                hasher.update(&raw_pkg);
                let result = hasher.finalize();
                let integrity = format!("sha256-{:x}", result);

                let parsed: serde_json::Value =
                    serde_json::from_slice(&raw_pkg).unwrap_or_default();
                let ver = parsed
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();

                LockfileDependency {
                    version: ver,
                    integrity: Some(integrity),
                }
            } else {
                LockfileDependency {
                    version: "unknown".to_string(),
                    integrity: None,
                }
            };

            dependencies.insert(pkg_name, dep_info);
        }

        restore_node_modules(&installed_node_modules, stash).await?;
    }

    let (rt_name, rt_version) = if use_bun {
        let bun_path = bun_bin
            .map(PathBuf::from)
            .or_else(crate::runtime::which_bun)
            .ok_or_else(|| {
                "Bun runtime requested for lockfile but bun binary was not found".to_string()
            })?;
        let out = std_command(&bun_path).arg("--version").output()?;
        if !out.status.success() {
            return Err(format!("Bun version command failed with {}", out.status).into());
        }
        let ver = String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_start_matches('v')
            .to_string();
        if ver.is_empty() {
            return Err("Bun version command returned no version".into());
        }
        ("bun".to_string(), ver)
    } else {
        let default_node = PathBuf::from(if cfg!(windows) { "node.exe" } else { "node" });
        let node_path = node_bin.map(Path::to_path_buf).unwrap_or(default_node);
        let node_output = std_command(&node_path).arg("--version").output()?;
        if !node_output.status.success() {
            return Err(
                format!("Node.js version command failed with {}", node_output.status).into(),
            );
        }
        let node_ver = String::from_utf8_lossy(&node_output.stdout)
            .trim()
            .trim_start_matches('v')
            .to_string();
        if node_ver.is_empty() {
            return Err("Node.js version command returned no version".into());
        }
        ("node".to_string(), node_ver)
    };

    let lock_data = LockfileData {
        version: 1,
        script: clean_script
            .file_name()
            .map(|n| n.to_string_lossy().to_string()),
        runtime: LockfileRuntime {
            name: rt_name,
            version: rt_version,
        },
        dependencies,
    };

    let lock_path = format!("{script_path_str}.lock");
    let json = serde_json::to_string_pretty(&lock_data)?;
    fs::write(&lock_path, json + "\n")?;

    Ok(lock_path)
}

fn is_ts_file(p: &str) -> bool {
    p.ends_with(".ts") || p.ends_with(".mts") || p.ends_with(".cts") || p.ends_with(".tsx")
}

fn detect_non_utf8_encoding(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = fs::File::open(path).ok()?;
    let mut buf = [0u8; 4];
    let bytes_read = file.read(&mut buf).ok()?;

    if bytes_read < 2 {
        return None;
    }

    if buf[0] == 0xFF && buf[1] == 0xFE {
        return Some("UTF-16 LE".to_string());
    }

    if buf[0] == 0xFE && buf[1] == 0xFF {
        return Some("UTF-16 BE".to_string());
    }

    if bytes_read >= 3 && buf[0] == 0xEF && buf[1] == 0xBB && buf[2] == 0xBF {
        return None;
    }

    if buf[0] == 0x00 || buf[1] == 0x00 {
        return Some("UTF-16 (no BOM)".to_string());
    }

    None
}

pub(crate) fn split_args(raws: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in raws {
        let mut current = String::new();
        let mut quote: Option<char> = None;
        let mut had_quote = false;

        for ch in raw.chars() {
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                    had_quote = true;
                } else {
                    current.push(ch);
                }
                continue;
            }
            if ch == '\'' || ch == '"' {
                quote = Some(ch);
                had_quote = true;
                continue;
            }
            if ch.is_whitespace() {
                if !current.is_empty() || had_quote {
                    out.push(std::mem::take(&mut current));
                    had_quote = false;
                }
            } else {
                current.push(ch);
            }
        }
        if !current.is_empty() || had_quote {
            out.push(current);
        }
    }
    out
}

#[cfg(windows)]
fn is_batch_file(program: &Path) -> bool {
    program
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

/// Build a `std::process::Command` that also works when the executable is a
/// Windows `.cmd`/`.bat` shim (`npm.cmd`, `npx.cmd`, `tsx.cmd`, ...). CreateProcess
/// cannot start batch files directly; they need `cmd /C`.
pub fn std_command(program: &Path) -> StdCommand {
    #[cfg(windows)]
    {
        if is_batch_file(program) {
            let mut cmd = StdCommand::new("cmd");
            cmd.arg("/D").arg("/C").arg("call").arg(program);
            return cmd;
        }
    }
    StdCommand::new(program)
}

fn async_command(program: &Path) -> AsyncCommand {
    #[cfg(windows)]
    {
        if is_batch_file(program) {
            let mut cmd = AsyncCommand::new("cmd");
            cmd.arg("/D").arg("/C").arg("call").arg(program);
            return cmd;
        }
    }
    AsyncCommand::new(program)
}

fn dev_log(debug: bool, msg: &str) {
    if debug {
        eprintln!("[ntsx:debug] {}", msg);
    }
}

pub fn which(bin: &str) -> Option<PathBuf> {
    if let Ok(path_env) = env::var("PATH") {
        for dir in env::split_paths(&path_env) {
            #[cfg(windows)]
            {
                let cand_exe = dir.join(format!("{bin}.exe"));
                if cand_exe.is_file() {
                    return Some(cand_exe);
                }
            }
            #[cfg(windows)]
            {
                let cand_cmd = dir.join(format!("{bin}.cmd"));
                if cand_cmd.is_file() {
                    return Some(cand_cmd);
                }
            }
            #[cfg(not(windows))]
            {
                let candidate = dir.join(bin);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn bun_args_request_subcommand(bun_args: &[String]) -> bool {
    let split = split_args(bun_args);
    match split.first().map(|s| s.as_str()) {
        Some(s) if s.starts_with('-') => false,
        Some(_) => true, // any bun subcommand/token (check/lint/fmt/test/run/etc.)
        None => false,
    }
}

pub async fn run(opts: RunOptions) -> Result<i32, Box<dyn std::error::Error>> {
    let is_eval = opts.eval_code.is_some();
    let wants_bun_subcommand = (opts.eval_runtime.eq_ignore_ascii_case("bun")
        || opts.bun_version.is_some())
        && bun_args_request_subcommand(&opts.bun_args);
    let wants_bun_passthrough = (opts.eval_runtime.eq_ignore_ascii_case("bun")
        || opts.bun_version.is_some())
        && !opts.bun_args.is_empty();
    if !is_eval
        && (opts.script.is_none() || opts.script.as_deref() == Some(""))
        && !wants_bun_subcommand
        && !wants_bun_passthrough
    {
        return Err("A script path or --eval code is required".into());
    }

    let mut bun_subcommand_mode = wants_bun_subcommand;
    let _ = &mut bun_subcommand_mode;
    let script_path = if is_eval {
        None
    } else if let Some(s) = opts.script.as_ref() {
        match fs::canonicalize(s) {
            Ok(abs) => {
                let path_str = abs.to_string_lossy().to_string();
                let clean_path = if cfg!(windows) && path_str.starts_with(r"\\?\") {
                    PathBuf::from(&path_str[4..])
                } else {
                    abs
                };
                Some(clean_path)
            }
            Err(_) => {
                // If bun runtime is requested and the "script" is actually a bun subcommand (e.g. fmt/check/lint),
                // treat it as a bun subcommand invocation.
                let is_bun =
                    opts.eval_runtime.eq_ignore_ascii_case("bun") || opts.bun_version.is_some();
                // If runtime is bun and the "script" token is not a file, treat it as a bun subcommand/arg
                // (e.g. `ntsx run --er bun fmt .`, `ntsx run --er bun check app.ts`).
                let looks_like_bun_cmd = !s.starts_with('-');
                if is_bun && looks_like_bun_cmd {
                    bun_subcommand_mode = true;
                    None
                } else {
                    return Err(format!("Script not found: {s}").into());
                }
            }
        }
    } else {
        None
    };

    let target_dir = script_path
        .as_ref()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let (metadata_deps, metadata_node, metadata_runtime) = if let Some(ref sp) = script_path {
        match parse_script_metadata(sp) {
            Ok(meta) => (meta.dependencies, meta.node, meta.runtime),
            Err(err) => return Err(format!("Metadata error in {}: {err}", sp.display()).into()),
        }
    } else {
        (Vec::new(), None, None)
    };

    let effective_node_version = opts.node_version.clone().or(metadata_node.clone());

    let locked_deps = if let Some(ref sp) = script_path {
        if let Some(lock) = read_lockfile(sp) {
            lock.dependencies
                .into_iter()
                .map(|(pkg, info)| format!("{pkg}@{}", info.version))
                .collect()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let mut effective_with_list = Vec::new();
    for dep in locked_deps
        .into_iter()
        .chain(metadata_deps)
        .chain(opts.with_list.clone())
    {
        if !effective_with_list.contains(&dep) {
            effective_with_list.push(dep);
        }
    }

    // Select runtime (bun/node/tsx). --bun implies bun. --er/--eval-runtime selects runtime.
    // Preserve legacy behavior: metadata runtime only forces tsx/node choice when user didn't explicitly pick bun.
    let effective_metadata_runtime = metadata_runtime.clone();
    let selection = crate::runtime::select_runtime(
        &opts.eval_runtime,
        opts.bun_version.as_deref(),
        opts.node_version.as_deref(),
        effective_metadata_runtime.as_deref(),
    )?;

    // Resolve runtime binaries.
    let (actual_node_bin, custom_node_dir, actual_bun_bin) = if selection.is_bun() {
        let bun_bin =
            crate::runtime::resolve_bun_binary(selection.requested_version.as_deref()).await?;
        (
            PathBuf::from(if cfg!(windows) { "node.exe" } else { "node" }),
            None,
            Some(bun_bin),
        )
    } else {
        let node_bin = resolve_node_binary(effective_node_version.as_deref()).await?;
        let actual_node_bin = if node_bin.as_os_str() == "node" {
            which("node").unwrap_or(node_bin)
        } else {
            node_bin
        };
        let custom_node_dir = if actual_node_bin.as_os_str() != "node" {
            actual_node_bin.parent().map(|p| p.to_path_buf())
        } else {
            None
        };
        (actual_node_bin, custom_node_dir, None)
    };

    if let Some(c_dir) = &custom_node_dir {
        let path_env = env::var("PATH").unwrap_or_default();
        let path_sep = if cfg!(windows) { ";" } else { ":" };
        let new_path = format!("{}{path_sep}{path_env}", c_dir.display());
        env::set_var("PATH", &new_path);
    }
    if let Some(ref bun_bin) = actual_bun_bin {
        if let Some(parent) = bun_bin.parent() {
            let path_env = env::var("PATH").unwrap_or_default();
            let path_sep = if cfg!(windows) { ";" } else { ":" };
            env::set_var("PATH", format!("{}{path_sep}{path_env}", parent.display()));
        }
    }

    let mut _guard = CleanupGuard {
        target_node_modules: target_dir.join("node_modules"),
        stash: None,
    };

    if !effective_with_list.is_empty() {
        let pm = if selection.is_bun() {
            crate::cache::PackageManager::Bun
        } else {
            crate::cache::PackageManager::Npm
        };
        let install_args: &Vec<String> = if selection.is_bun() {
            &opts.bun_args
        } else {
            &opts.npm_args
        };
        let s = crate::cache::prepare_cache_with_pm(
            &effective_with_list,
            &target_dir,
            install_args,
            pm,
            actual_bun_bin.as_deref(),
        )
        .await?;
        _guard.stash = Some(s);
    }

    let result = async {
        if let Some(ref sp) = script_path {
            if let Some(encoding) = detect_non_utf8_encoding(sp) {
                eprintln!(
                    "ntsx: WARNING: Script file '{}' is encoded in {}. \
                    esbuild requires UTF-8 encoding. \
                    Please convert the file to UTF-8 to avoid errors.",
                    sp.display(),
                    encoding
                );
            }
        }

        let runtime_kind = selection.kind;
        let is_ts = match runtime_kind {
            RuntimeKind::Bun => true, // bun handles TS/JS natively
            RuntimeKind::Tsx => {
                // Preserve legacy behavior: for scripts, only use TSX path for TS files (or explicit metadata tsx).
                // For eval, --eval-runtime default is tsx so TSX is used.
                if let Some(ref rt) = metadata_runtime {
                    rt.eq_ignore_ascii_case("tsx") || rt.eq_ignore_ascii_case("bun")
                } else if let Some(ref sp) = script_path {
                    is_ts_file(&sp.to_string_lossy())
                } else {
                    true // eval mode: default tsx
                }
            }
            RuntimeKind::Node => {
                // Explicit node runtime: run with node. (TS files may fail, same as before.)
                false
            }
        };

        dev_log(
            opts.debug,
            &format!("is_eval: {}, script_path: {:?}", is_eval, script_path),
        );
        dev_log(opts.debug, &format!("runtime: {:?}", runtime_kind));
        dev_log(opts.debug, &format!("is_ts: {}", is_ts));
        dev_log(
            opts.debug,
            &format!("effective_node_version: {:?}", effective_node_version),
        );
        dev_log(
            opts.debug,
            &format!("effective_with_list: {:?}", effective_with_list),
        );
        dev_log(opts.debug, &format!("target_dir: {:?}", target_dir));

        let mut child_cmd;
        let mut child_args: Vec<String> = Vec::new();

        if runtime_kind == RuntimeKind::Bun {
            let bun_bin = actual_bun_bin.clone().ok_or_else(|| {
                "Internal error: bun runtime selected but bun binary not resolved".to_string()
            })?;
            child_cmd = async_command(&bun_bin);

            let bun_args_split = split_args(&opts.bun_args);
            let first_bun_arg = bun_args_split.first().map(|s| s.as_str());
            let mut is_bun_subcommand =
                first_bun_arg.map(|s| !s.starts_with('-')).unwrap_or(false) || bun_subcommand_mode;
            for arg in &bun_args_split {
                child_args.push(arg.clone());
            }
            // If the "script" token was actually a bun subcommand (parsed as script), inject it.
            if bun_subcommand_mode && !is_bun_subcommand {
                // shouldn't happen
            }
            if script_path.is_none()
                && !is_eval
                && opts.script.is_some()
                && bun_args_split.is_empty()
            {
                // bun subcommand came through opts.script (e.g. "fmt")
                child_args.push(opts.script.clone().unwrap());
                is_bun_subcommand = true;
            }

            if is_eval {
                if !is_bun_subcommand {
                    child_args.push("-e".to_string());
                }
                child_args.push(opts.eval_code.clone().unwrap());
                if !opts.script_args.is_empty() {
                    child_args.push("--".to_string());
                    child_args.extend(opts.script_args.iter().cloned());
                }
            } else if is_bun_subcommand {
                // e.g. ntsx run --er bun --bun-args "check" script.ts  OR --bun-args "fmt" .
                if let Some(ref sp) = script_path {
                    child_args.push(sp.to_string_lossy().to_string());
                }
                child_args.extend(opts.script_args.iter().cloned());
            } else {
                // Default: run script/file with Bun (TS/JS/native).
                if let Some(ref sp) = script_path {
                    child_args.push("run".to_string());
                    child_args.push(sp.to_string_lossy().to_string());
                    child_args.extend(opts.script_args.iter().cloned());
                } else {
                    // no script: just run bun with provided args (e.g. --bun-args "--version")
                }
            }
        } else if is_ts {
            if let Some(ref c_dir) = custom_node_dir {
                let npx_path = if cfg!(windows) {
                    let npx_exe = c_dir.join("npx.exe");
                    if npx_exe.is_file() {
                        npx_exe
                    } else {
                        c_dir.join("npx.cmd")
                    }
                } else {
                    c_dir.join("npx")
                };
                child_cmd = async_command(&npx_path);
                child_args.push("-y".to_string());
                child_args.push("tsx".to_string());

                for arg in split_args(&opts.tsx_args) {
                    child_args.push(arg);
                }

                if is_eval {
                    child_args.push("-e".to_string());
                    child_args.push(opts.eval_code.clone().unwrap());
                    if !opts.script_args.is_empty() {
                        child_args.push("--".to_string());
                        child_args.extend(opts.script_args.iter().cloned());
                    }
                } else {
                    child_args.push(script_path.unwrap().to_string_lossy().to_string());
                    child_args.extend(opts.script_args.iter().cloned());
                }
            } else {
                let tsx_bin = which("tsx");
                if let Some(tsx_path) = tsx_bin {
                    child_cmd = async_command(&tsx_path);
                } else {
                    let node_dir = actual_node_bin.parent().unwrap();
                    let npx_path = if cfg!(windows) {
                        let npx_exe = node_dir.join("npx.exe");
                        if npx_exe.exists() {
                            npx_exe
                        } else {
                            node_dir.join("npx.cmd")
                        }
                    } else {
                        node_dir.join("npx")
                    };
                    child_cmd = async_command(&npx_path);
                    child_args.push("-y".to_string());
                    child_args.push("tsx".to_string());
                }

                for arg in split_args(&opts.tsx_args) {
                    child_args.push(arg);
                }

                if is_eval {
                    child_args.push("-e".to_string());
                    child_args.push(opts.eval_code.clone().unwrap());
                    if !opts.script_args.is_empty() {
                        child_args.push("--".to_string());
                        child_args.extend(opts.script_args.iter().cloned());
                    }
                } else {
                    child_args.push(script_path.unwrap().to_string_lossy().to_string());
                    child_args.extend(opts.script_args.iter().cloned());
                }
            }
        } else {
            child_cmd = async_command(&actual_node_bin);

            for arg in split_args(&opts.node_args) {
                child_args.push(arg);
            }

            if is_eval {
                child_args.push("--input-type=module".to_string());
                child_args.push("-e".to_string());
                child_args.push(opts.eval_code.clone().unwrap());
                if !opts.script_args.is_empty() {
                    child_args.push("--".to_string());
                    child_args.extend(opts.script_args.iter().cloned());
                }
            } else {
                child_args.push(script_path.unwrap().to_string_lossy().to_string());
                child_args.extend(opts.script_args.iter().cloned());
            }
        }

        child_cmd.args(&child_args);

        let mut child = child_cmd
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .map_err(|e| {
                format!(
                    "Failed to spawn process '{}': {}. \
                    Ensure the binary exists and is executable.",
                    child_cmd.as_std().get_program().to_string_lossy(),
                    e
                )
            })?;

        #[cfg(unix)]
        let terminate = async {
            use tokio::signal::unix::{signal, SignalKind};
            match signal(SignalKind::terminate()) {
                Ok(mut stream) => {
                    stream.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        };
        #[cfg(not(unix))]
        let terminate = std::future::pending::<()>();

        tokio::select! {
            status_res = child.wait() => {
                match status_res {
                    Ok(status) => Ok(status.code().unwrap_or(1)),
                    Err(e) => Err(format!("Process wait error: {e}").into()),
                }
            }
            _ = tokio::signal::ctrl_c() => {
                let _ = child.kill().await;
                eprintln!("\nntsx: process interrupted (SIGINT)");
                Ok(130)
            }
            _ = terminate => {
                let _ = child.kill().await;
                eprintln!("\nntsx: process interrupted (SIGTERM)");
                Ok(143)
            }
        }
    }
    .await;

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[tokio::test]
    async fn batch_commands_support_paths_with_spaces() {
        let dir =
            std::env::temp_dir().join(format!("ntsx batch command test {}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("echo args.cmd");
        fs::write(&script, "@echo off\r\necho %~1\r\n").unwrap();

        let output = std_command(&script).arg("sync-ok").output().unwrap();
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "sync-ok");

        let output = async_command(&script)
            .arg("async-ok")
            .output()
            .await
            .unwrap();
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "async-ok");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_typescript_extensions() {
        for path in ["a.ts", "a.mts", "a.cts", "a.tsx", "/tmp/a.ts"] {
            assert!(is_ts_file(path), "{path}");
        }
        for path in ["a.js", "a.mjs", "a.cjs", "a.jsx", "a.json", "a"] {
            assert!(!is_ts_file(path), "{path}");
        }
    }

    #[test]
    fn splits_grouped_and_quoted_arguments() {
        let raw = vec![
            "--tsconfig=./tsconfig.json --env-file=.env".to_string(),
            "--title='Hello World'".to_string(),
            "plain".to_string(),
        ];
        assert_eq!(
            split_args(&raw),
            vec![
                "--tsconfig=./tsconfig.json",
                "--env-file=.env",
                "--title=Hello World",
                "plain"
            ]
        );
    }

    #[test]
    fn metadata_is_ignored_without_an_ntsx_marker() {
        let source = "/**\n * @param {string} name\n * @returns {string}\n */\nconsole.log('x')\n";
        let meta = parse_metadata_string(source).unwrap();
        assert!(meta.dependencies.is_empty());
        assert!(meta.node.is_none());
        assert!(meta.runtime.is_none());
    }

    #[test]
    fn metadata_reads_scoped_and_unscoped_with_dependencies() {
        let source = r#"/**
 * @ntsx
 * @with chalk
 * @with @scope/pkg@^2.1.0
 * @with chalk
 * @node {26.15.0}
 * @runtime {tsx}
 */
console.log('x')
"#;
        let meta = parse_metadata_string(source).unwrap();
        assert_eq!(meta.dependencies, vec!["chalk@latest", "@scope/pkg@^2.1.0"]);
        assert_eq!(meta.node.as_deref(), Some("26.15.0"));
        assert_eq!(meta.runtime.as_deref(), Some("tsx"));
    }

    #[test]
    fn metadata_accepts_duplicate_identical_node_and_runtime() {
        let source = "/**\n * @ntsx\n * @node {26}\n * @node {26}\n * @runtime {node}\n * @runtime {node}\n */\n";
        let meta = parse_metadata_string(source).unwrap();
        assert_eq!(meta.node.as_deref(), Some("26"));
        assert_eq!(meta.runtime.as_deref(), Some("node"));
    }

    #[test]
    fn metadata_rejects_conflicting_node_and_runtime() {
        let node = "/**\n * @ntsx\n * @node {26.15.0}\n * @node {26.14.0}\n */\n";
        let err = parse_metadata_string(node).unwrap_err();
        assert!(err.contains("duplicate @node"), "{err}");

        let runtime = "/**\n * @ntsx\n * @runtime {node}\n * @runtime {tsx}\n */\n";
        let err = parse_metadata_string(runtime).unwrap_err();
        assert!(err.contains("duplicate @runtime"), "{err}");

        let bun = "/**\n * @ntsx\n * @runtime {bun}\n */\n";
        let meta = parse_metadata_string(bun).unwrap();
        assert_eq!(meta.runtime.as_deref(), Some("bun"));

        let invalid = "/**\n * @ntsx\n * @runtime {deno}\n */\n";
        let err = parse_metadata_string(invalid).unwrap_err();
        assert!(err.contains("Invalid @runtime"), "{err}");
    }

    #[test]
    fn metadata_rejects_an_empty_with_spec() {
        let source = "/**\n * @ntsx\n * @with\n */\n";
        let err = parse_metadata_string(source).unwrap_err();
        assert!(err.contains("Invalid @with"), "{err}");
    }

    #[test]
    fn metadata_stops_at_the_first_ntsx_block() {
        let source = r#"/**
 * @ntsx
 * @with first
 */
/**
 * @ntsx
 * @with second
 */
"#;
        let meta = parse_metadata_string(source).unwrap();
        assert_eq!(meta.dependencies, vec!["first@latest"]);
    }

    #[test]
    fn detects_utf16_encodings_and_accepts_utf8_bom() {
        let dir = std::env::temp_dir().join(format!("ntsx-encoding-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let utf16le = dir.join("le.js");
        fs::write(&utf16le, [0xFF, 0xFE, 0x00, 0x00]).unwrap();
        assert_eq!(
            detect_non_utf8_encoding(&utf16le).as_deref(),
            Some("UTF-16 LE")
        );

        let utf16be = dir.join("be.js");
        fs::write(&utf16be, [0xFE, 0xFF, 0x00, 0x00]).unwrap();
        assert_eq!(
            detect_non_utf8_encoding(&utf16be).as_deref(),
            Some("UTF-16 BE")
        );

        let bom = dir.join("bom.js");
        fs::write(&bom, [0xEF, 0xBB, 0xBF, b'{']).unwrap();
        assert_eq!(detect_non_utf8_encoding(&bom), None);

        let utf8 = dir.join("utf8.js");
        fs::write(&utf8, b"console.log(1)").unwrap();
        assert_eq!(detect_non_utf8_encoding(&utf8), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_a_lockfile_next_to_the_script() {
        let dir = std::env::temp_dir().join(format!("ntsx-lock-read-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("app.js");
        fs::write(&script, "console.log(1)").unwrap();
        let lock = dir.join("app.js.lock");
        fs::write(
            &lock,
            r#"{
              "version": 1,
              "script": "app.js",
              "runtime": { "name": "node", "version": "26.15.0" },
              "dependencies": { "chalk": { "version": "5.3.0" } }
            }"#,
        )
        .unwrap();

        let parsed = read_lockfile(&script).unwrap();
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.runtime.version, "26.15.0");
        assert_eq!(parsed.dependencies["chalk"].version, "5.3.0");

        fs::write(&lock, "not json").unwrap();
        assert!(read_lockfile(&script).is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn lockfile_does_not_invent_a_node_version_when_version_check_fails() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("ntsx-lock-bad-node-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("app.js");
        fs::write(&script, "console.log(1)").unwrap();
        let node = dir.join("node");
        fs::write(&node, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&node, fs::Permissions::from_mode(0o755)).unwrap();

        let result = generate_lockfile_with_runtime(
            script.to_str().unwrap(),
            &[],
            Some(&node),
            None,
            "node",
            &[],
        )
        .await;
        assert!(result.is_err());
        assert!(!dir.join("app.js.lock").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
