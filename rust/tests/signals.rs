//! Interrupt handling: signals must stop the child and clean up `node_modules`.

#![cfg(unix)]

mod common;

use common::*;
use std::fs;
use std::process::Command;
use std::time::Duration;

fn signal_case(name: &str) -> Case {
    let mut case = Case::new(name);
    case.install_node();
    case.install_npm();
    case.npm_packages(&["chalk"]);
    case.env("NTSX_NODE_SLEEP", "30");
    case.env("NTSX_ARGV_FILE", arg_file(&case, "argv.txt"));
    case.write_work_file("app.js", "console.log(1)\n");

    let node_modules = case.work.join("node_modules");
    fs::create_dir_all(&node_modules).unwrap();
    fs::write(node_modules.join("marker.txt"), "original\n").unwrap();
    case
}

fn wait_for_node(case: &Case) -> Vec<String> {
    let argv = arg_file(case, "argv.txt");
    let started = wait_until(Duration::from_secs(20), || !invocations(&argv).is_empty());
    assert!(started, "node never started; stderr follows");
    last_invocation(&argv)
}

fn assert_restored(case: &Case) {
    let node_modules = case.work.join("node_modules");
    let meta = fs::symlink_metadata(&node_modules).unwrap();
    assert!(
        !meta.file_type().is_symlink(),
        "node_modules was left as a cache symlink"
    );
    assert_eq!(
        fs::read_to_string(node_modules.join("marker.txt")).unwrap(),
        "original\n"
    );
}

fn send_signal(pid: u32, signal: &str) {
    let status = Command::new("kill")
        .arg(format!("-{signal}"))
        .arg(pid.to_string())
        .status()
        .unwrap();
    assert!(status.success(), "failed to send {signal}");
}

#[test]
fn sigterm_stops_the_child_and_restores_node_modules() {
    let case = signal_case("signal-term");
    let child = case.spawn(&["run", "--with", "chalk", "app.js"]);
    let pid = child.id();
    let inv = wait_for_node(&case);
    assert_eq!(inv.first().map(String::as_str), Some("node"));

    send_signal(pid, "TERM");
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(143), "{}", stderr(&out));
    assert_stderr_contains(&out, "SIGTERM");
    assert_restored(&case);
}

#[test]
fn sigint_stops_the_child_and_restores_node_modules() {
    let case = signal_case("signal-int");
    let child = case.spawn(&["run", "--with", "chalk", "app.js"]);
    let pid = child.id();
    wait_for_node(&case);

    send_signal(pid, "INT");
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(130), "{}", stderr(&out));
    assert_stderr_contains(&out, "SIGINT");
    assert_restored(&case);
}
