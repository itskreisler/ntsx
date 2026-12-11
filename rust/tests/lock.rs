//! `ntsx lock`: lockfile generation and the `--with` / `--node` flags.

mod common;

use common::*;
use std::fs;

fn lock_json(path: &std::path::Path) -> serde_json::Value {
    let raw = fs::read_to_string(path).unwrap();
    serde_json::from_str(&raw).unwrap()
}

#[test]
fn lock_generates_a_lockfile_next_to_the_script() {
    let mut case = Case::new("lock-basic");
    case.install_cached_node("26.15.0");
    case.env("NTSX_NODE_VERSION", "26.15.0");
    case.write_work_file("app.js", "console.log(1)\n");

    let out = case.run(&["lock", "--node", "26.15.0", "app.js"]);
    assert_success(&out);
    assert_stdout_contains(&out, "Lockfile generated at app.js.lock");

    let lock = case.work.join("app.js.lock");
    assert!(lock.is_file(), "lockfile was not written");
    let json = lock_json(&lock);
    assert_eq!(json["version"], 1);
    assert_eq!(json["script"], "app.js");
    assert_eq!(json["runtime"]["name"], "node");
    assert_eq!(json["runtime"]["version"], "26.15.0");
    assert!(json["dependencies"].as_object().unwrap().is_empty());
}

#[test]
fn lock_with_and_short_with_record_dependencies() {
    let mut case = Case::new("lock-with");
    case.install_npm();
    case.npm_packages(&["chalk", "zod"]);
    case.install_cached_node("26.15.0");
    case.env("NTSX_NODE_VERSION", "26.15.0");
    case.env("NTSX_FAKE_VERSION", "5.3.0");
    case.write_work_file("app.js", "console.log(1)\n");

    let out = case.run(&[
        "lock", "--node", "26.15.0", "--with", "chalk", "-w", "zod", "app.js",
    ]);
    assert_success(&out);

    let json = lock_json(&case.work.join("app.js.lock"));
    let deps = json["dependencies"].as_object().unwrap();
    assert_eq!(deps["chalk"]["version"], "5.3.0");
    assert_eq!(deps["zod"]["version"], "5.3.0");
    assert!(deps["chalk"]["integrity"]
        .as_str()
        .unwrap()
        .starts_with("sha256-"));
}

#[test]
fn lock_reads_dependencies_and_node_from_script_metadata() {
    let mut case = Case::new("lock-metadata");
    case.install_npm();
    case.npm_packages(&["chalk"]);
    case.install_cached_node("26.15.0");
    case.env("NTSX_NODE_VERSION", "26.15.0");
    case.write_work_file(
        "meta.js",
        "/**\n * @ntsx\n * @with chalk\n * @node {26.15.0}\n */\nconsole.log(1)\n",
    );

    let out = case.run(&["lock", "meta.js"]);
    assert_success(&out);

    let json = lock_json(&case.work.join("meta.js.lock"));
    assert!(json["dependencies"]
        .as_object()
        .unwrap()
        .contains_key("chalk"));
    assert_eq!(json["runtime"]["version"], "26.15.0");
}

#[test]
fn lock_node_flag_overrides_metadata() {
    let mut case = Case::new("lock-node-flag");
    case.install_cached_node("26.14.0");
    case.install_cached_node("26.15.0");
    case.env("NTSX_NODE_VERSION", "26.14.0");
    case.write_work_file(
        "meta.js",
        "/**\n * @ntsx\n * @node {26.15.0}\n */\nconsole.log(1)\n",
    );

    let out = case.run(&["lock", "--node", "26.14.0", "meta.js"]);
    assert_success(&out);
    let json = lock_json(&case.work.join("meta.js.lock"));
    assert_eq!(json["runtime"]["version"], "26.14.0");
}

#[test]
fn lock_uses_the_script_extension_verbatim() {
    let mut case = Case::new("lock-ts");
    case.install_cached_node("26.15.0");
    case.env("NTSX_NODE_VERSION", "26.15.0");
    case.write_work_file("app.ts", "const x: number = 1\n");
    let out = case.run(&["lock", "--node", "26.15.0", "app.ts"]);
    assert_success(&out);
    assert!(case.work.join("app.ts.lock").is_file());
}

#[test]
fn lock_reports_a_missing_script() {
    let case = Case::new("lock-missing");
    let out = case.run(&["lock", "nope.js"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "Script not found");
}

#[cfg(unix)]
#[test]
fn lock_without_node_available_fails_instead_of_writing_a_bogus_runtime() {
    // No fake node, no manager, offline and a fake curl that fails: resolution
    // must surface the download error instead of silently writing a bogus runtime version.
    let mut case = Case::new("lock-no-node");
    case.write_work_file("app.js", "console.log(1)\n");
    let fail_bin = case.dir.path.join("fail-bin");
    write_exe(&fail_bin, "curl", "exit 1\n", "exit /b 1\r\n");
    case.env("PATH", fail_bin.into_os_string());

    let out = case.run(&["lock", "app.js"]);
    assert_failure(&out);
    assert!(!case.work.join("app.js.lock").exists());
}
