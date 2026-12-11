//! Node resolution: managers, automatic downloads and `--node` aliases.
//!
//! These tests never touch the network. `NTSX_NODE_OFFLINE` pins alias
//! resolution to the built-in fallback table, and fake `curl`/`tar` stand in
//! for the Node distribution download.

mod common;

use common::*;
#[cfg(unix)]
use std::fs;

fn run_node_runtime(case: &Case, extra: &[&str]) -> std::process::Output {
    let mut args = vec!["run"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&["--eval-runtime", "node", "-e", "1"]);
    case.run(&args)
}

#[cfg(unix)]
#[test]
fn run_without_node_or_a_manager_downloads_node_automatically() {
    let mut case = Case::new("node-autodownload");
    case.env("NTSX_NODE_STDOUT", "downloaded-node");
    case.install_fake_download("26.15.0");

    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "downloaded-node");

    let node = if cfg!(windows) {
        case.cache.join("node/26.15.0/node.exe")
    } else {
        case.cache.join("node/26.15.0/bin/node")
    };
    assert!(
        node.is_file(),
        "node was not installed at {}",
        node.display()
    );
}

#[cfg(unix)]
#[test]
fn node_download_uses_curl_progress() {
    let mut case = Case::new("node-download-progress");
    let args_path = case.dir.path.join("curl-args");
    case.env("NTSX_CURL_ARGV_FILE", &args_path);
    case.install_fake_download("26.15.0");
    assert_success(&run_node_runtime(&case, &["--node", "26.15.0"]));
    let args = fs::read_to_string(args_path).unwrap();
    assert!(args.lines().any(|arg| arg == "--progress-bar"), "{args}");
}

#[cfg(unix)]
#[test]
fn an_auto_downloaded_node_is_reused_without_the_download_tools() {
    let mut case = Case::new("node-autodownload-reuse");
    case.env("NTSX_DEFAULT_NODE", "26.15.0");
    case.install_fake_download("26.15.0");

    assert_success(&run_node_runtime(&case, &[]));

    // Remove curl/tar: a second run must hit the cache instead of downloading.
    for name in ["curl", "tar"] {
        let path = write_exe(&case.fake_bin, name, "", "");
        let _ = fs::remove_file(path);
    }
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
}

#[cfg(unix)]
#[test]
fn node_latest_alias_downloads_the_fallback_latest() {
    let mut case = Case::new("node-latest");
    case.env("NTSX_NODE_STDOUT", "latest-node");
    case.install_fake_download("26.15.0");
    let out = run_node_runtime(&case, &["--node", "latest"]);
    assert_success(&out);
    assert_stdout_contains(&out, "latest-node");
    assert!(case.cache.join("node/26.15.0/bin/node").is_file());
}

#[cfg(unix)]
#[test]
fn node_lts_alias_downloads_the_fallback_lts() {
    let mut case = Case::new("node-lts");
    case.env("NTSX_NODE_STDOUT", "lts-node");
    case.install_fake_download("26.15.0");
    let out = run_node_runtime(&case, &["--node", "lts"]);
    assert_success(&out);
    assert_stdout_contains(&out, "lts-node");
}

#[cfg(unix)]
#[test]
fn node_major_alias_downloads_the_fallback_patch() {
    let mut case = Case::new("node-major");
    case.env("NTSX_NODE_STDOUT", "major-node");
    case.install_fake_download("26.15.0");
    let out = run_node_runtime(&case, &["--node", "26"]);
    assert_success(&out);
    assert_stdout_contains(&out, "major-node");
}

#[test]
fn nvm_node_is_found_when_it_is_not_on_path() {
    let mut case = Case::new("node-nvm");
    case.install_manager_node("nvm", "26.15.0");
    case.env("NTSX_NODE_STDOUT", "nvm-node");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "nvm-node");
}

#[test]
fn nvm_prefers_the_newest_installed_version() {
    let mut case = Case::new("node-nvm-newest");
    case.install_manager_node("nvm", "20.1.0");
    case.install_manager_node("nvm", "26.15.0");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "fake-node:v26.15.0");
}

#[test]
fn fnm_node_is_found_when_it_is_not_on_path() {
    let mut case = Case::new("node-fnm");
    case.install_manager_node("fnm", "26.15.0");
    case.env("NTSX_NODE_STDOUT", "fnm-node");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "fnm-node");
}

#[cfg(not(windows))]
#[test]
fn node_in_user_local_bin_is_found_when_it_is_not_on_path() {
    // `uv tool` and similar installers put executables in ~/.local/bin.
    let mut case = Case::new("node-local-bin");
    case.install_local_bin_node("26.15.0");
    case.env("NTSX_NODE_STDOUT", "local-bin-node");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "local-bin-node");
}

#[test]
fn nvm_windows_appdata_layout_is_found_without_env_vars() {
    let mut case = Case::new("node-appdata-nvm");
    case.install_appdata_manager_node("nvm", "26.15.0");
    case.env("NTSX_NODE_STDOUT", "appdata-nvm");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "appdata-nvm");
}

#[test]
fn fnm_local_appdata_layout_is_found_without_env_vars() {
    let mut case = Case::new("node-appdata-fnm");
    case.install_appdata_manager_node("fnm", "26.15.0");
    case.env("NTSX_NODE_STDOUT", "appdata-fnm");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "appdata-fnm");
}

#[test]
fn nvm_windows_v2_author_software_layout_is_found() {
    // winget installs nvm-windows v2 under %LOCALAPPDATA%\Author Software\nvm.
    let mut case = Case::new("node-nvm-v2");
    case.install_nvm_v2_node("26.15.0");
    case.env("NTSX_NODE_STDOUT", "nvm-v2");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "nvm-v2");
}

#[test]
fn chocolatey_all_user_nvm_layout_is_found() {
    // choco installs nvm-windows under %PROGRAMDATA%\nvm.
    let mut case = Case::new("node-choco-nvm");
    case.install_chocolatey_nvm_node("26.15.0");
    case.env("NTSX_NODE_STDOUT", "choco-nvm");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "choco-nvm");
}

#[test]
fn fnm_default_alias_is_found_without_fnm_env() {
    let mut case = Case::new("node-fnm-alias");
    case.install_fnm_alias_node("26.15.0");
    case.env("NTSX_NODE_STDOUT", "fnm-alias");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "fnm-alias");
}

#[cfg(windows)]
#[test]
fn winget_portable_link_node_is_found() {
    let mut case = Case::new("node-winget-link");
    case.install_winget_link_node("26.15.0");
    case.env("NTSX_NODE_STDOUT", "winget-link");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "winget-link");
}

#[cfg(windows)]
#[test]
fn node_cmd_shim_in_a_path_with_spaces_is_launchable() {
    let mut case = Case::new("node-path-spaces");
    let scratch_path = case.dir.path.clone();
    case.dir.path = case.dir.path.join("node manager with spaces");
    case.install_appdata_manager_node("fnm", "26.15.0");
    case.dir.path = scratch_path;
    case.env("NTSX_NODE_STDOUT", "node-with-spaces");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "node-with-spaces");
}

#[test]
fn volta_local_appdata_layout_is_found_without_env_vars() {
    let mut case = Case::new("node-appdata-volta");
    case.install_appdata_manager_node("volta", "26.15.0");
    case.env("NTSX_NODE_STDOUT", "appdata-volta");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "appdata-volta");
}

#[test]
fn n_prefix_node_is_found_when_it_is_not_on_path() {
    let mut case = Case::new("node-n");
    case.install_manager_node("n", "26.15.0");
    case.env("NTSX_NODE_STDOUT", "n-node");
    let out = run_node_runtime(&case, &[]);
    assert_success(&out);
    assert_stdout_contains(&out, "n-node");
}

#[cfg(unix)]
#[test]
fn node_system_falls_back_to_auto_download_when_no_host_node_exists() {
    let mut case = Case::new("node-system-download");
    case.env("NTSX_DEFAULT_NODE", "26.15.0");
    case.install_fake_download("26.15.0");
    case.env("NTSX_NODE_STDOUT", "system-fallback");
    let out = run_node_runtime(&case, &["--node", "system"]);
    assert_success(&out);
    assert_stdout_contains(&out, "system-fallback");
}

#[cfg(unix)]
#[test]
fn node_flag_errors_are_reported_clearly() {
    let mut case = Case::new("node-download-failure");
    case.env("NTSX_DEFAULT_NODE", "26.15.0");
    let fail_bin = case.dir.path.join("fail-bin");
    write_exe(&fail_bin, "curl", "exit 1\n", "exit /b 1\r\n");
    case.env("PATH", fail_bin.into_os_string());

    let out = run_node_runtime(&case, &[]);
    assert_failure(&out);
    assert_stderr_contains(&out, "Failed to download");
}
