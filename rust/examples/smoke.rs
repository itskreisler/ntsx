//! End-to-end smoke test for CI matrix jobs.
//!
//! Build it with `cargo build --release --example smoke` and run the resulting
//! executable. It exercises the real binary against the ambient Node (system,
//! n, nvm, fnm, ...) or against `--node` downloads inside a Node-free
//! container.
//!
//! Environment:
//! - `NTSX_BIN`: path to the ntsx binary (defaults to the sibling in `target/*/`).
//! - `NTSX_CACHE_DIR`: cache to use (a temporary one is created when unset).
//! - `NTSX_SMOKE_NODE`: pass `--node <value>` to every command.
//! - `NTSX_SMOKE_AUTO=1`: also run without `--node`, exercising auto resolution.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn main() {
    let bin = env::var_os("NTSX_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(default_bin);
    assert!(bin.is_file(), "ntsx binary not found at {}", bin.display());

    let work = env::temp_dir().join(format!("ntsx-smoke-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).expect("create smoke work dir");

    let cache = env::var_os("NTSX_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| work.join("cache"));
    env::set_var("NTSX_CACHE_DIR", &cache);

    let node_args: Vec<String> = env::var("NTSX_SMOKE_NODE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(|v| vec!["--node".to_string(), v])
        .unwrap_or_default();

    println!("ntsx: {}", bin.display());
    println!("cache: {}", cache.display());
    println!("node args: {node_args:?}");

    // Cache commands must work without any Node at all.
    let dir = expect_ok(&bin, &work, &["cache", "dir"], "cache dir");
    let printed = String::from_utf8_lossy(&dir.stdout).trim().to_string();
    assert_eq!(
        PathBuf::from(&printed),
        cache,
        "cache dir printed {printed:?}"
    );
    expect_ok(&bin, &work, &["cache", "stats"], "cache stats");
    expect_ok(&bin, &work, &["cache", "prune"], "cache prune");

    // Native node runtime.
    let out = run_with_node(
        &bin,
        &work,
        &node_args,
        &[
            "--eval-runtime",
            "node",
            "-e",
            "console.log('node-ok:' + process.version)",
        ],
        "run --eval-runtime node",
    );
    assert_contains(&out, "node-ok:v");

    // TypeScript via tsx and npx.
    let out = run_with_node(
        &bin,
        &work,
        &node_args,
        &[
            "-e",
            "const n: number = 2; console.log('tsx-ok:' + (n + 1))",
        ],
        "run tsx eval",
    );
    assert_contains(&out, "tsx-ok:3");

    // npm install, cache linking and a real dependency import.
    let out = run_with_node(
        &bin,
        &work,
        &node_args,
        &[
            "--with",
            "is-number@7",
            "-e",
            "import isNumber from 'is-number'; console.log('with-ok:' + isNumber(5))",
        ],
        "run --with",
    );
    assert_contains(&out, "with-ok:true");

    // Tool command: installs tsx as an ephemeral tool and runs its bin.
    // `--node` belongs to the `run` subcommand, so `run` must come first.
    let mut tool_args = vec!["tool".to_string(), "run".to_string()];
    tool_args.extend(node_args.iter().cloned());
    tool_args.extend(["tsx", "--version"].map(str::to_string));
    let tool_argv: Vec<&str> = tool_args.iter().map(String::as_str).collect();
    let out = expect_ok(&bin, &work, &tool_argv, "tool run tsx");
    assert_contains(&out, "tsx");

    // Lock command reads metadata, installs deps and writes the lockfile.
    let script = work.join("app.js");
    fs::write(
        &script,
        "/**\n * @ntsx\n * @with is-number@7\n */\nimport isNumber from 'is-number';\nconsole.log('script-ok:' + isNumber(9));\n",
    )
    .expect("write app.js");
    let mut lock_args = vec!["lock".to_string()];
    lock_args.extend(node_args.iter().cloned());
    lock_args.push("app.js".to_string());
    let args: Vec<&str> = lock_args.iter().map(String::as_str).collect();
    expect_ok(&bin, &work, &args, "lock app.js");
    let lock_path = work.join("app.js.lock");
    let lock = fs::read_to_string(&lock_path).expect("read app.js.lock");
    assert!(lock.contains("is-number"), "lockfile: {lock}");
    assert!(lock.contains("runtime"), "lockfile: {lock}");

    let out = run_with_node(&bin, &work, &node_args, &["app.js"], "run app.js");
    assert_contains(&out, "script-ok:true");

    // Exit code propagation (must not go through `run_with_node`, which
    // asserts success).
    let mut exit_args = vec!["run".to_string()];
    exit_args.extend(node_args.iter().cloned());
    exit_args.extend(["--eval-runtime", "node", "-e", "process.exit(7)"].map(str::to_string));
    let exit_argv: Vec<&str> = exit_args.iter().map(String::as_str).collect();
    let out = run(&bin, &work, &exit_argv);
    assert_eq!(
        out.status.code(),
        Some(7),
        "expected exit code 7\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    // Automatic resolution without --node: system node, a manager, or download.
    if env::var_os("NTSX_SMOKE_AUTO").is_some() {
        let out = run(
            &bin,
            &work,
            &[
                "run",
                "--eval-runtime",
                "node",
                "-e",
                "console.log('auto-ok:' + process.version)",
            ],
        );
        assert_success(&out, "run without --node");
        assert_contains(&out, "auto-ok:v");
    }

    println!("smoke: OK");
    let _ = fs::remove_dir_all(&work);
}

fn default_bin() -> PathBuf {
    let exe = env::current_exe().expect("current_exe");
    let dir = exe
        .parent()
        .and_then(Path::parent)
        .expect("target/<profile> directory");
    if cfg!(windows) {
        dir.join("ntsx.exe")
    } else {
        dir.join("ntsx")
    }
}

fn run_with_node(
    bin: &Path,
    work: &Path,
    node_args: &[String],
    args: &[&str],
    label: &str,
) -> Output {
    let mut full = vec!["run".to_string()];
    full.extend(node_args.iter().cloned());
    full.extend(args.iter().map(|arg| arg.to_string()));
    let args: Vec<&str> = full.iter().map(String::as_str).collect();
    let out = run(bin, work, &args);
    assert_success(&out, label);
    out
}

fn run(bin: &Path, work: &Path, args: &[&str]) -> Output {
    println!("$ ntsx {}", args.join(" "));
    Command::new(bin)
        .current_dir(work)
        .args(args)
        .output()
        .unwrap_or_else(|err| panic!("failed to run ntsx {args:?}: {err}"))
}

fn expect_ok(bin: &Path, work: &Path, args: &[&str], label: &str) -> Output {
    let out = run(bin, work, args);
    assert_success(&out, label);
    out
}

fn assert_success(out: &Output, label: &str) {
    assert!(
        out.status.success(),
        "{label} failed with {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn assert_contains(out: &Output, needle: &str) {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stdout.contains(needle) || stderr.contains(needle),
        "output does not contain {needle:?}\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
