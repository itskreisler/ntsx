mod cache;
mod cli;
mod config;
mod node_version;
mod run;
mod runtime;

use clap::Parser;
use cli::{CacheCommand, Cli, Command as CliCommand, ToolCommand};
use std::path::Path;
use std::process::ExitCode;

/// Node.js exit codes are 0..=255. Never let a value wrap around to success.
fn exit_code(code: i32) -> ExitCode {
    if (0..=255).contains(&code) {
        ExitCode::from(code as u8)
    } else {
        ExitCode::from(1)
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        CliCommand::Run(mut args) => {
            // Heuristic: `--bun script.ts` may be parsed as bun_version=script.ts because --bun takes optional value.
            // If bun_version looks like an existing script path and no script was provided, reinterpret it.
            if args.script.is_none() && args.eval.is_none() {
                if let Some(ref bv) = args.bun.clone() {
                    let looks_like_version = bv.eq_ignore_ascii_case("latest")
                        || bv.eq_ignore_ascii_case("system")
                        || bv.eq_ignore_ascii_case("current")
                        || bv
                            .chars()
                            .next()
                            .map(|c| c.is_ascii_digit())
                            .unwrap_or(false)
                        || bv.starts_with('v');
                    let p = Path::new(bv);
                    if !looks_like_version && p.exists() {
                        args.script = Some(bv.clone());
                        args.bun = Some("latest".to_string());
                    }
                }
            }

            let is_eval = args.eval.is_some();
            let effective_script_args = if is_eval {
                if let Some(script) = args.script.clone() {
                    let mut vec = vec![script];
                    vec.extend(args.script_args);
                    vec
                } else {
                    args.script_args
                }
            } else {
                args.script_args
            };
            let effective_script = if is_eval { None } else { args.script };

            let opts = run::RunOptions {
                with_list: args.with,
                script: effective_script,
                eval_code: args.eval,
                script_args: effective_script_args,
                eval_runtime: args.eval_runtime,
                tsx_args: args.tsx_args,
                node_args: args.node_args,
                npm_args: args.npm_args,
                bun_args: args.bun_args,
                node_version: args.node,
                bun_version: args.bun,
                debug: args.debug,
            };
            match run::run(opts).await {
                Ok(code) => exit_code(code),
                Err(err) => {
                    eprintln!("ntsx: ERROR: {err}");
                    ExitCode::from(1)
                }
            }
        }
        CliCommand::Lock(mut args) => {
            // Heuristic: `--bun script.ts` may be parsed as bun version because --bun takes optional value.
            if let Some(ref bv) = args.bun.clone() {
                let looks_like_version = bv.eq_ignore_ascii_case("latest")
                    || bv.eq_ignore_ascii_case("system")
                    || bv.eq_ignore_ascii_case("current")
                    || bv
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_digit())
                        .unwrap_or(false)
                    || bv.starts_with('v');
                let p = Path::new(bv);
                if !looks_like_version && p.exists() && !Path::new(&args.script).exists() {
                    args.script = bv.clone();
                    args.bun = Some("latest".to_string());
                }
            }

            if !Path::new(&args.script).is_file() {
                eprintln!("ntsx: ERROR: Script not found: {}", args.script);
                return ExitCode::from(1);
            }
            let meta = match run::parse_script_metadata(Path::new(&args.script)) {
                Ok(meta) => meta,
                Err(err) => {
                    eprintln!("ntsx: ERROR: Metadata error: {err}");
                    return ExitCode::from(1);
                }
            };
            let selection = match runtime::select_runtime(
                &args.eval_runtime,
                args.bun.as_deref(),
                args.node.as_deref(),
                meta.runtime.as_deref(),
            ) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("ntsx: ERROR: {err}");
                    return ExitCode::from(1);
                }
            };

            let (node_bin, bun_bin, runtime_name, install_args): (
                Option<std::path::PathBuf>,
                Option<std::path::PathBuf>,
                &str,
                Vec<String>,
            ) = if selection.is_bun() {
                let bun = match runtime::resolve_bun_binary(selection.requested_version.as_deref())
                    .await
                {
                    Ok(b) => b,
                    Err(err) => {
                        eprintln!("ntsx: ERROR: {err}");
                        return ExitCode::from(1);
                    }
                };
                (None, Some(bun), "bun", args.bun_args.clone())
            } else {
                let effective_node = args.node.clone().or(meta.node.clone());
                let node_bin =
                    match node_version::resolve_node_binary(effective_node.as_deref()).await {
                        Ok(bin) => bin,
                        Err(err) => {
                            eprintln!("ntsx: ERROR: {err}");
                            return ExitCode::from(1);
                        }
                    };
                if let Some(parent) = node_bin.parent() {
                    let path_env = std::env::var("PATH").unwrap_or_default();
                    let path_sep = if cfg!(windows) { ";" } else { ":" };
                    std::env::set_var("PATH", format!("{}{path_sep}{path_env}", parent.display()));
                }
                (Some(node_bin), None, "node", args.npm_args.clone())
            };

            match run::generate_lockfile_with_runtime(
                &args.script,
                &args.with,
                node_bin.as_deref(),
                bun_bin.as_deref(),
                runtime_name,
                &install_args,
            )
            .await
            {
                Ok(lock_path) => {
                    println!("Lockfile generated at {lock_path}");
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("ntsx: ERROR: {err}");
                    return ExitCode::from(1);
                }
            }
        }
        CliCommand::Tool(args) => {
            let (requested_node, tool_name, tool_args) = match args.command {
                Some(ToolCommand::Run { node, tool, args }) => (node, tool, args),
                None => {
                    if args.tool_args.is_empty() {
                        eprintln!("ntsx: tool name required");
                        return ExitCode::from(1);
                    }
                    (
                        args.node,
                        args.tool_args[0].clone(),
                        args.tool_args[1..].to_vec(),
                    )
                }
            };

            let node_bin = match node_version::resolve_node_binary(requested_node.as_deref()).await
            {
                Ok(bin) => bin,
                Err(err) => {
                    eprintln!("ntsx: {err}");
                    return ExitCode::from(1);
                }
            };

            if let Some(parent) = node_bin.parent() {
                if let Ok(path_env) = std::env::var("PATH") {
                    let path_sep = if cfg!(windows) { ";" } else { ":" };
                    std::env::set_var("PATH", format!("{}{path_sep}{path_env}", parent.display()));
                }
            }

            let target_dir =
                std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));

            let stash = match cache::prepare_cache(
                std::slice::from_ref(&tool_name),
                &target_dir,
                &[],
                false,
            )
            .await
            {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("ntsx: {err}");
                    return ExitCode::from(1);
                }
            };

            let _guard = run::CleanupGuard {
                target_node_modules: target_dir.join("node_modules"),
                stash: Some(stash),
            };

            let (pkg_name, _) = cache::parse_spec(&tool_name);
            let installed_node_modules = target_dir.join("node_modules");
            let pkg_json_path = installed_node_modules.join(&pkg_name).join("package.json");

            let mut possible_bins = Vec::new();
            if let Ok(raw) = std::fs::read(&pkg_json_path) {
                if let Ok(parsed) = serde_json::from_slice::<serde_json::Value>(&raw) {
                    if let Some(bin_val) = parsed.get("bin") {
                        if bin_val.is_string() {
                            let unscoped = if pkg_name.starts_with('@') {
                                pkg_name.split('/').nth(1).unwrap_or(&pkg_name).to_string()
                            } else {
                                pkg_name.clone()
                            };
                            possible_bins.push(unscoped);
                        } else if let Some(obj) = bin_val.as_object() {
                            for k in obj.keys() {
                                possible_bins.push(k.clone());
                            }
                        }
                    }
                }
            }

            let default_bin = if pkg_name.starts_with('@') {
                pkg_name.split('/').nth(1).unwrap_or(&pkg_name).to_string()
            } else {
                pkg_name.clone()
            };
            if !possible_bins.contains(&default_bin) {
                possible_bins.insert(0, default_bin);
            }

            let bin_dir = installed_node_modules.join(".bin");
            let mut found_bin: Option<std::path::PathBuf> = None;

            for b in &possible_bins {
                if cfg!(windows) {
                    // Prefer .exe over .cmd: nvm-windows v2 exposes global
                    // package shims as .exe rather than .cmd.
                    let cand_exe = bin_dir.join(format!("{b}.exe"));
                    if cand_exe.is_file() {
                        found_bin = Some(cand_exe);
                        break;
                    }
                    let cand_cmd = bin_dir.join(format!("{b}.cmd"));
                    if cand_cmd.is_file() {
                        found_bin = Some(cand_cmd);
                        break;
                    }
                } else {
                    let cand = bin_dir.join(b);
                    if cand.is_file() {
                        found_bin = Some(cand);
                        break;
                    }
                }
            }

            let mut child_cmd = if let Some(ref bin_path) = found_bin {
                let mut cmd = run::std_command(bin_path);
                cmd.args(&tool_args);
                cmd
            } else {
                let npx_cmd = if cfg!(windows) {
                    if let Some(parent) = node_bin.parent() {
                        let npx_exe = parent.join("npx.exe");
                        if npx_exe.exists() {
                            npx_exe
                        } else {
                            let npx_cmd_path = parent.join("npx.cmd");
                            if npx_cmd_path.exists() {
                                npx_cmd_path
                            } else {
                                std::path::PathBuf::from("npx.cmd")
                            }
                        }
                    } else {
                        std::path::PathBuf::from("npx.cmd")
                    }
                } else {
                    if let Some(parent) = node_bin.parent() {
                        let npx = parent.join("npx");
                        if npx.exists() {
                            npx
                        } else {
                            std::path::PathBuf::from("npx")
                        }
                    } else {
                        std::path::PathBuf::from("npx")
                    }
                };
                let mut cmd = run::std_command(&npx_cmd);
                cmd.arg("-y").arg(&tool_name);
                cmd.args(&tool_args);
                cmd
            };

            child_cmd.stdout(std::process::Stdio::inherit());
            child_cmd.stderr(std::process::Stdio::inherit());
            child_cmd.stdin(std::process::Stdio::inherit());

            let mut child = match child_cmd.spawn() {
                Ok(c) => c,
                Err(err) => {
                    eprintln!("ntsx: {err}");
                    return ExitCode::from(1);
                }
            };
            let status = match child.wait() {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("ntsx: {err}");
                    return ExitCode::from(1);
                }
            };
            exit_code(status.code().unwrap_or(1))
        }
        CliCommand::Cache(args) => match args.command {
            CacheCommand::Clean { force } => match cache::clean_cache(force).await {
                Ok(res) => {
                    if res.cleared {
                        println!("Cache cleared (freed {})", cache::fmt_bytes(res.size_freed));
                    } else if res.size_freed == 0 {
                        println!("Cache does not exist or is empty");
                    } else {
                        println!("Aborted");
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("ntsx: {err}");
                    ExitCode::from(1)
                }
            },
            CacheCommand::Dir => {
                println!("{}", config::get_cache_root().display());
                ExitCode::SUCCESS
            }
            CacheCommand::Prune => match cache::prune_cache().await {
                Ok(res) => {
                    println!(
                        "Cache pruned ({} item(s), freed {})",
                        res.removed,
                        cache::fmt_bytes(res.size_freed)
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("ntsx: {err}");
                    ExitCode::from(1)
                }
            },
            CacheCommand::Stats => match cache::cache_stats().await {
                Ok(stats) => {
                    if !stats.exists {
                        println!("No cache at {}", config::get_cache_root().display());
                    } else {
                        println!("Cache: {}", config::get_cache_root().display());
                        println!("Workspaces: {}", stats.workspace_count);
                        println!("Size: {}", cache::fmt_bytes(stats.size_bytes));
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("ntsx: {err}");
                    ExitCode::from(1)
                }
            },
        },
    }
}
