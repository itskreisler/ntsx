//! `ntsx tool`: both the `tool run` subcommand and the legacy positional form.

mod common;

use common::*;

fn tool_case(name: &str) -> Case {
    let mut case = Case::new(name);
    case.install_node();
    case.install_npm();
    case.npm_tools(&["chalk"]);
    case
}

#[test]
fn tool_run_subcommand_runs_the_package_bin() {
    let mut case = tool_case("tool-run");
    case.npm_packages(&["chalk"]);
    let out = case.run(&["tool", "run", "chalk", "hello", "world"]);
    assert_success(&out);
    assert_stdout_contains(&out, "tool:hello world");
}

#[test]
fn tool_legacy_positional_form_runs_the_package_bin() {
    let mut case = tool_case("tool-legacy");
    case.npm_packages(&["chalk"]);
    let out = case.run(&["tool", "chalk", "hello"]);
    assert_success(&out);
    assert_stdout_contains(&out, "tool:hello");
}

#[test]
fn tool_forwards_hyphenated_arguments() {
    let mut case = tool_case("tool-args");
    case.npm_packages(&["chalk"]);
    case.env("NTSX_TOOL_ARGV_FILE", arg_file(&case, "tool.txt"));
    let out = case.run(&["tool", "run", "chalk", "--name=Kreisler", "-h"]);
    assert_success(&out);
    let args = all_recorded_tokens(&arg_file(&case, "tool.txt"));
    assert_eq!(args, vec!["--name=Kreisler", "-h"]);
}

#[test]
fn tool_propagates_the_bin_exit_code() {
    let mut case = tool_case("tool-exit");
    case.npm_packages(&["chalk"]);
    case.env("NTSX_TOOL_EXIT", "5");
    let out = case.run(&["tool", "run", "chalk"]);
    assert_eq!(out.status.code(), Some(5), "{}", stderr(&out));
}

#[test]
fn tool_node_flag_uses_a_cached_node_build() {
    let mut case = Case::new("tool-node");
    case.install_npm();
    case.npm_packages(&["chalk"]);
    case.npm_tools(&["chalk"]);
    case.install_cached_node("24.21.0");
    let out = case.run(&["tool", "run", "--node", "24.21.0", "chalk", "hi"]);
    assert_success(&out);
    assert_stdout_contains(&out, "tool:hi");
}

#[test]
fn tool_global_node_flag_also_works() {
    let mut case = Case::new("tool-global-node");
    case.install_npm();
    case.npm_packages(&["chalk"]);
    case.npm_tools(&["chalk"]);
    case.install_cached_node("24.21.0");
    let out = case.run(&["tool", "--node", "24.21.0", "chalk", "hi"]);
    assert_success(&out);
    assert_stdout_contains(&out, "tool:hi");
}

#[test]
fn tool_without_a_name_fails() {
    let case = Case::new("tool-no-name");
    let out = case.run(&["tool"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "tool name required");
}

#[test]
fn tool_reports_npm_install_failures() {
    let mut case = Case::new("tool-npm-failure");
    case.install_node();
    case.install_npm();
    case.env("NTSX_NPM_EXIT", "1");
    case.env("NTSX_NPM_STDERR", "npm ERR! 404");
    let out = case.run(&["tool", "run", "definitely-missing"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "npm install failed");
}
