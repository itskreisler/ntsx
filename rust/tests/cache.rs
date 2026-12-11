//! `ntsx cache`: dir, stats, clean (--force) and prune.

mod common;

use common::*;
use std::fs;

#[test]
fn cache_dir_prints_the_configured_cache_root() {
    let case = Case::new("cache-dir");
    let out = case.run(&["cache", "dir"]);
    assert_success(&out);
    assert_eq!(stdout(&out).trim(), case.cache.to_string_lossy());
}

#[test]
fn cache_stats_without_a_cache_says_so() {
    let case = Case::new("cache-stats-missing");
    fs::remove_dir_all(&case.cache).unwrap();
    let out = case.run(&["cache", "stats"]);
    assert_success(&out);
    assert_stdout_contains(&out, "No cache at");
}

#[test]
fn cache_stats_counts_workspaces_but_not_the_node_runtime_cache() {
    let case = Case::new("cache-stats");
    fs::create_dir_all(case.cache.join("workspace-a/dep/node_modules")).unwrap();
    fs::create_dir_all(case.cache.join("workspace-b/dep/node_modules")).unwrap();
    fs::create_dir_all(case.cache.join("node/v24.21.0")).unwrap();
    fs::write(case.cache.join("node/v24.21.0/node"), vec![0u8; 128]).unwrap();

    let out = case.run(&["cache", "stats"]);
    assert_success(&out);
    assert_stdout_contains(&out, "Workspaces: 2");
    assert_stdout_contains(&out, "Size:");
}

#[test]
fn cache_clean_force_removes_everything() {
    let case = Case::new("cache-clean-force");
    fs::create_dir_all(case.cache.join("workspace/dep")).unwrap();
    fs::write(case.cache.join("workspace/dep/file"), b"data").unwrap();

    let long = case.run(&["cache", "clean", "--force"]);
    assert_success(&long);
    assert_stdout_contains(&long, "Cache cleared");
    assert!(!case.cache.exists(), "cache still exists");

    fs::create_dir_all(case.cache.join("another")).unwrap();
    let short = case.run(&["cache", "clean", "-f"]);
    assert_success(&short);
    assert_stdout_contains(&short, "Cache cleared");
    assert!(!case.cache.exists());
}

#[test]
fn cache_clean_aborts_when_confirmation_is_denied() {
    let case = Case::new("cache-clean-abort");
    fs::create_dir_all(case.cache.join("workspace/dep")).unwrap();
    fs::write(case.cache.join("workspace/dep/file"), b"data").unwrap();

    let out = case.run_with_stdin(&["cache", "clean"], "n\n");
    assert_success(&out);
    assert_stdout_contains(&out, "Aborted");
    assert!(case.cache.join("workspace/dep/file").is_file());
}

#[test]
fn cache_clean_accepts_confirmation() {
    let case = Case::new("cache-clean-yes");
    fs::create_dir_all(case.cache.join("workspace/dep")).unwrap();
    fs::write(case.cache.join("workspace/dep/file"), b"data").unwrap();

    let out = case.run_with_stdin(&["cache", "clean"], "yes\n");
    assert_success(&out);
    assert_stdout_contains(&out, "Cache cleared");
    assert!(!case.cache.exists());
}

#[test]
fn cache_clean_on_a_missing_cache_is_a_noop() {
    let case = Case::new("cache-clean-missing");
    fs::remove_dir_all(&case.cache).unwrap();
    let out = case.run(&["cache", "clean", "--force"]);
    assert_success(&out);
    assert_stdout_contains(&out, "does not exist or is empty");
}

#[test]
fn cache_prune_removes_incomplete_and_empty_workspaces_only() {
    let case = Case::new("cache-prune");
    let complete = case.cache.join("ws-complete/dep-complete");
    fs::create_dir_all(complete.join("node_modules")).unwrap();
    fs::write(complete.join(".ntsx-complete"), b"ok\n").unwrap();

    let incomplete = case.cache.join("ws-incomplete/dep-incomplete");
    fs::create_dir_all(incomplete.join("node_modules")).unwrap();

    fs::create_dir_all(case.cache.join("ws-empty")).unwrap();
    fs::create_dir_all(case.cache.join("node/v24.21.0")).unwrap();
    fs::write(case.cache.join("node/v24.21.0/node"), b"runtime").unwrap();

    let out = case.run(&["cache", "prune"]);
    assert_success(&out);
    assert_stdout_contains(&out, "Cache pruned");
    assert_stdout_contains(&out, "1 item(s)");

    assert!(complete.is_dir(), "complete cache was removed");
    assert!(!incomplete.exists(), "incomplete cache was kept");
    assert!(
        !case.cache.join("ws-empty").exists(),
        "empty workspace was kept"
    );
    assert!(
        case.cache.join("node/v24.21.0/node").is_file(),
        "node runtime cache was removed"
    );
}

#[test]
fn cache_prune_without_a_cache_is_a_noop() {
    let case = Case::new("cache-prune-missing");
    fs::remove_dir_all(&case.cache).unwrap();
    let out = case.run(&["cache", "prune"]);
    assert_success(&out);
    assert_stdout_contains(&out, "Cache pruned (0 item(s), freed 0 B)");
}
