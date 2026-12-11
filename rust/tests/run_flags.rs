//! `ntsx run` and every one of its flags.

mod common;

use common::*;
use std::fs;

fn argv_file(case: &Case) -> std::path::PathBuf {
    arg_file(case, "argv.txt")
}

#[test]
fn run_eval_short_flag_forwards_code_to_tsx() {
    let mut case = Case::new("run-eval-short");
    case.toolchain();
    case.env("NTSX_NODE_STDOUT", "inline-ok");
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    let out = case.run(&["run", "-e", "let x: number = 1; console.log(x)"]);
    assert_success(&out);
    assert_stdout_contains(&out, "inline-ok");
    let inv = last_invocation(&argv_file(&case));
    assert_eq!(inv.first().map(String::as_str), Some("npx"));
    assert!(inv.iter().any(|a| a == "tsx"), "{inv:?}");
    assert!(inv.iter().any(|a| a == "-e"), "{inv:?}");
    assert!(inv.iter().any(|a| a.contains("let x: number")), "{inv:?}");
}

#[test]
fn run_eval_long_flag_works() {
    let mut case = Case::new("run-eval-long");
    case.toolchain();
    case.env("NTSX_NODE_STDOUT", "long-eval-ok");
    let out = case.run(&["run", "--eval", "console.log(1)"]);
    assert_success(&out);
    assert_stdout_contains(&out, "long-eval-ok");
}

#[test]
fn run_eval_runtime_node_uses_native_node() {
    let mut case = Case::new("run-eval-node");
    case.toolchain();
    case.env("NTSX_NODE_STDOUT", "node-runtime-ok");
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    let out = case.run(&[
        "run",
        "--eval-runtime",
        "node",
        "-e",
        "await Promise.resolve()",
    ]);
    assert_success(&out);
    assert_stdout_contains(&out, "node-runtime-ok");
    let inv = last_invocation(&argv_file(&case));
    assert_eq!(inv.first().map(String::as_str), Some("node"));
    assert!(inv.iter().any(|a| a == "--input-type=module"), "{inv:?}");
    assert!(inv.iter().any(|a| a == "-e"), "{inv:?}");
}

#[test]
fn run_eval_runtime_tsx_is_explicit() {
    let mut case = Case::new("run-eval-tsx");
    case.toolchain();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    let out = case.run(&["run", "--eval-runtime", "tsx", "-e", "const x = 1"]);
    assert_success(&out);
    let inv = last_invocation(&argv_file(&case));
    assert_eq!(inv.first().map(String::as_str), Some("npx"));
    assert!(inv.iter().any(|a| a == "tsx"), "{inv:?}");
}

#[test]
fn run_rejects_an_invalid_eval_runtime() {
    let case = Case::new("run-eval-invalid");
    let out = case.run(&["run", "--eval-runtime", "bun", "-e", "1"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "tsx");
    assert_stderr_contains(&out, "node");
}

#[test]
fn run_tsx_args_are_split_and_forwarded() {
    let mut case = Case::new("run-tsx-args");
    case.toolchain();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    let out = case.run(&[
        "run",
        "--tsx-args",
        "--tsconfig=tsconfig.custom.json --env-file=.env",
        "-e",
        "1",
    ]);
    assert_success(&out);
    let inv = last_invocation(&argv_file(&case));
    assert!(
        inv.iter().any(|a| a == "--tsconfig=tsconfig.custom.json"),
        "{inv:?}"
    );
    assert!(inv.iter().any(|a| a == "--env-file=.env"), "{inv:?}");
}

#[test]
fn run_tsx_args_keep_windows_paths_intact() {
    let mut case = Case::new("run-tsx-args-path");
    case.toolchain();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    let out = case.run(&[
        "run",
        "--tsx-args",
        r"--tsconfig=C:\repo\tsconfig.json",
        "-e",
        "1",
    ]);
    assert_success(&out);
    let inv = last_invocation(&argv_file(&case));
    assert!(
        inv.iter().any(|a| a == r"--tsconfig=C:\repo\tsconfig.json"),
        "{inv:?}"
    );
}

#[test]
fn run_node_args_are_split_and_forwarded() {
    let mut case = Case::new("run-node-args");
    case.toolchain();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    let out = case.run(&[
        "run",
        "--eval-runtime",
        "node",
        "--node-args",
        "--experimental-foo --bar=1",
        "-e",
        "1",
    ]);
    assert_success(&out);
    let inv = last_invocation(&argv_file(&case));
    assert!(inv.iter().any(|a| a == "--experimental-foo"), "{inv:?}");
    assert!(inv.iter().any(|a| a == "--bar=1"), "{inv:?}");
}

#[test]
fn run_with_long_and_short_flags_install_packages() {
    let mut case = Case::new("run-with");
    case.toolchain();
    case.npm_packages(&["chalk", "zod"]);
    case.env("NTSX_NPM_ARGV_FILE", arg_file(&case, "npm.txt"));
    let out = case.run(&[
        "run",
        "--with",
        "chalk",
        "-w",
        "zod",
        "-e",
        "console.log(1)",
    ]);
    assert_success(&out);
    let inv = last_invocation(&arg_file(&case, "npm.txt"));
    assert_eq!(inv.first().map(String::as_str), Some("npm"));
    assert!(inv.iter().any(|a| a == "install"), "{inv:?}");
}

#[test]
fn run_npm_args_are_split_and_forwarded() {
    let mut case = Case::new("run-npm-args");
    case.toolchain();
    case.npm_packages(&["chalk"]);
    case.env("NTSX_NPM_ARGV_FILE", arg_file(&case, "npm.txt"));
    let out = case.run(&[
        "run",
        "--with",
        "chalk",
        "--npm-args",
        "--registry=https://registry.test --no-fund",
        "-e",
        "1",
    ]);
    assert_success(&out);
    let inv = last_invocation(&arg_file(&case, "npm.txt"));
    assert!(
        inv.iter().any(|a| a == "--registry=https://registry.test"),
        "{inv:?}"
    );
    assert!(inv.iter().any(|a| a == "--no-fund"), "{inv:?}");
}

#[test]
fn run_quiet_hides_npm_output() {
    let mut case = Case::new("run-quiet");
    case.toolchain();
    case.npm_packages(&["chalk"]);
    let loud = case.run(&["run", "--with", "chalk", "-e", "1"]);
    assert_success(&loud);
    assert_stdout_contains(&loud, "fake npm install");

    let short = case.run(&["run", "--with", "chalk", "-q", "-e", "1"]);
    assert_success(&short);
    assert!(
        !stdout(&short).contains("fake npm install"),
        "{}",
        stdout(&short)
    );

    let long = case.run(&["run", "--with", "chalk", "--quiet", "-e", "1"]);
    assert_success(&long);
    assert!(
        !stdout(&long).contains("fake npm install"),
        "{}",
        stdout(&long)
    );
}

#[test]
fn run_debug_traces_the_internal_steps() {
    let mut case = Case::new("run-debug");
    case.toolchain();
    let short = case.run(&["run", "-d", "-e", "1"]);
    assert_success(&short);
    assert_stderr_contains(&short, "[ntsx:debug]");

    let long = case.run(&["run", "--debug", "-e", "1"]);
    assert_success(&long);
    assert_stderr_contains(&long, "[ntsx:debug]");
}

#[test]
fn run_node_system_uses_the_host_node() {
    let mut case = Case::new("run-node-system");
    case.toolchain();
    case.env("NTSX_NODE_STDOUT", "system-node-ok");
    let out = case.run(&[
        "run",
        "--node",
        "system",
        "--eval-runtime",
        "node",
        "-e",
        "1",
    ]);
    assert_success(&out);
    assert_stdout_contains(&out, "system-node-ok");
}

#[test]
fn run_node_exact_version_uses_the_download_cache() {
    let mut case = Case::new("run-node-exact");
    case.install_cached_node("26.15.0");
    case.env("NTSX_NODE_STDOUT", "cached-node-ok");
    let out = case.run(&[
        "run",
        "--node",
        "26.15.0",
        "--eval-runtime",
        "node",
        "-e",
        "1",
    ]);
    assert_success(&out);
    assert_stdout_contains(&out, "cached-node-ok");
    assert!(case.cache.join("node/26.15.0").exists());
}

#[test]
fn run_node_major_version_reuses_a_matching_cached_build() {
    let mut case = Case::new("run-node-major");
    case.install_cached_node("26.15.0");
    case.env("NTSX_NODE_STDOUT", "major-cache-ok");
    let out = case.run(&["run", "--node", "26", "--eval-runtime", "node", "-e", "1"]);
    assert_success(&out);
    assert_stdout_contains(&out, "major-cache-ok");
}

#[test]
fn run_forwards_script_arguments() {
    let mut case = Case::new("run-script-args");
    case.toolchain();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    case.write_work_file("app.js", "console.log(1)\n");
    let out = case.run(&["run", "app.js", "--name=Kreisler", "-h", "file.txt"]);
    assert_success(&out);
    let inv = last_invocation(&argv_file(&case));
    assert!(inv.iter().any(|a| a.ends_with("app.js")), "{inv:?}");
    assert!(inv.iter().any(|a| a == "--name=Kreisler"), "{inv:?}");
    assert!(inv.iter().any(|a| a == "-h"), "{inv:?}");
    assert!(inv.iter().any(|a| a == "file.txt"), "{inv:?}");
}

#[test]
fn run_forwards_eval_arguments_after_the_separator() {
    let mut case = Case::new("run-eval-args");
    case.toolchain();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    let out = case.run(&[
        "run",
        "-e",
        "console.log(process.argv)",
        "--",
        "-h",
        "--name=Kreisler",
    ]);
    assert_success(&out);
    let inv = last_invocation(&argv_file(&case));
    assert!(inv.iter().any(|a| a == "--"), "{inv:?}");
    assert!(inv.iter().any(|a| a == "-h"), "{inv:?}");
    assert!(inv.iter().any(|a| a == "--name=Kreisler"), "{inv:?}");
}

#[test]
fn run_chooses_tsx_for_typescript_and_node_for_javascript() {
    let mut case = Case::new("run-runtime-choice");
    case.toolchain();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    case.write_work_file("app.ts", "const x: number = 1\n");
    case.write_work_file("app.js", "console.log(1)\n");

    let ts = case.run(&["run", "app.ts"]);
    assert_success(&ts);
    assert_eq!(
        last_invocation(&argv_file(&case))
            .first()
            .map(String::as_str),
        Some("npx")
    );

    let js = case.run(&["run", "app.js"]);
    assert_success(&js);
    assert_eq!(
        last_invocation(&argv_file(&case))
            .first()
            .map(String::as_str),
        Some("node")
    );
}

#[test]
fn run_script_metadata_adds_dependencies_node_and_runtime() {
    let mut case = Case::new("run-metadata");
    case.install_npm();
    case.npm_packages(&["chalk"]);
    case.install_cached_node("26.15.0");
    case.env("NTSX_NODE_STDOUT", "metadata-ok");
    case.write_work_file(
        "meta.ts",
        "/**\n * @ntsx\n * @with chalk\n * @node {26.15.0}\n * @runtime {tsx}\n */\nconsole.log(1)\n",
    );
    let out = case.run(&["run", "meta.ts"]);
    assert_success(&out);
    assert_stdout_contains(&out, "metadata-ok");
}

#[test]
fn run_metadata_error_is_reported() {
    let mut case = Case::new("run-metadata-error");
    case.toolchain();
    case.write_work_file(
        "bad.ts",
        "/**\n * @ntsx\n * @node {26.15.0}\n * @node {26.14.0}\n */\nconsole.log(1)\n",
    );
    let out = case.run(&["run", "bad.ts"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "Metadata error");
    assert_stderr_contains(&out, "duplicate @node");
}

#[test]
fn run_npm_failure_is_reported_as_install_failure() {
    let mut case = Case::new("run-npm-failure");
    case.toolchain();
    case.env("NTSX_NPM_EXIT", "1");
    case.env("NTSX_NPM_STDERR", "npm ERR! 404 Not Found");
    let out = case.run(&["run", "--with", "missing-pkg", "-e", "1"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "npm install failed");
    assert_stderr_contains(&out, "Invalid package spec");
}

#[test]
fn run_propagates_the_child_exit_code() {
    let mut case = Case::new("run-exit-code");
    case.toolchain();
    case.env("NTSX_TSX_EXIT", "7");
    let tsx = case.run(&["run", "-e", "1"]);
    assert_eq!(tsx.status.code(), Some(7));

    case.env("NTSX_NODE_EXIT", "9");
    let node = case.run(&["run", "--eval-runtime", "node", "-e", "1"]);
    assert_eq!(node.status.code(), Some(9));
}

#[test]
fn run_restores_an_existing_node_modules_directory() {
    let mut case = Case::new("run-restore");
    case.toolchain();
    case.npm_packages(&["chalk"]);
    let node_modules = case.work.join("node_modules");
    fs::create_dir_all(&node_modules).unwrap();
    fs::write(node_modules.join("marker.txt"), "original\n").unwrap();

    let out = case.run(&["run", "--with", "chalk", "-e", "1"]);
    assert_success(&out);

    let meta = fs::symlink_metadata(&node_modules).unwrap();
    assert!(
        !meta.file_type().is_symlink(),
        "node_modules was left as a symlink"
    );
    assert_eq!(
        fs::read_to_string(node_modules.join("marker.txt")).unwrap(),
        "original\n"
    );
}

#[test]
fn run_does_not_create_node_modules_without_dependencies() {
    let mut case = Case::new("run-no-node-modules");
    case.toolchain();
    let out = case.run(&["run", "-e", "1"]);
    assert_success(&out);
    assert!(!case.work.join("node_modules").exists());
}

#[test]
fn run_reports_non_utf8_scripts_with_a_warning() {
    let mut case = Case::new("run-encoding");
    case.toolchain();
    let script = case.work.join("utf16.js");
    fs::write(&script, [0xFF, 0xFE, 0x00, 0x00]).unwrap();
    let out = case.run(&["run", "utf16.js"]);
    // The fake node runs fine; the warning is what matters.
    assert_stderr_contains(&out, "UTF-16 LE");
    assert_stderr_contains(&out, "UTF-8");
}
