//! Global CLI surface: version, help, unknown commands and usage errors.

mod common;

use common::*;

#[test]
fn version_flag_reports_package_version() {
    let case = Case::new("version");
    let out = case.run(&["--version"]);
    assert_success(&out);
    assert_eq!(
        stdout(&out).trim(),
        format!("ntsx {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn short_version_flag_works() {
    let case = Case::new("version-short");
    let out = case.run(&["-V"]);
    assert_success(&out);
    assert_stdout_contains(&out, &format!("ntsx {}", env!("CARGO_PKG_VERSION")));
}

#[test]
fn top_level_help_describes_the_tool_and_examples() {
    let case = Case::new("help");
    let out = case.run(&["--help"]);
    assert_success(&out);
    assert_stdout_contains(&out, "Run Node/TS scripts with ephemeral dependencies");
    assert_stdout_contains(&out, "ntsx run --with axios --with jsdom app.ts");
    assert_stdout_contains(&out, "run");
    assert_stdout_contains(&out, "lock");
    assert_stdout_contains(&out, "tool");
    assert_stdout_contains(&out, "cache");
}

#[test]
fn run_help_lists_every_run_flag() {
    let case = Case::new("help-run");
    let out = case.run(&["run", "--help"]);
    assert_success(&out);
    for flag in [
        "--with",
        "--eval",
        "--eval-runtime",
        "--tsx-args",
        "--node-args",
        "--npm-args",
        "--debug",
        "--node",
    ] {
        assert_stdout_contains(&out, flag);
    }
}

#[test]
fn run_rejects_removed_quiet_flag() {
    let case = Case::new("removed-quiet-flag");
    let out = case.run(&["run", "--quiet", "-e", "1"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "--quiet");
}

#[test]
fn lock_help_lists_with_and_node() {
    let case = Case::new("help-lock");
    let out = case.run(&["lock", "--help"]);
    assert_success(&out);
    assert_stdout_contains(&out, "--with");
    assert_stdout_contains(&out, "--node");
    assert_stdout_contains(&out, "<SCRIPT>");
}

#[test]
fn tool_help_lists_run_subcommand_and_node() {
    let case = Case::new("help-tool");
    let out = case.run(&["tool", "--help"]);
    assert_success(&out);
    assert_stdout_contains(&out, "Run ephemeral developer tools");
    assert_stdout_contains(&out, "run");
    assert_stdout_contains(&out, "--node");
}

#[test]
fn tool_run_help_shows_tool_and_args() {
    let case = Case::new("help-tool-run");
    let out = case.run(&["tool", "run", "--help"]);
    assert_success(&out);
    assert_stdout_contains(&out, "<TOOL>");
    assert_stdout_contains(&out, "[ARGS]...");
    assert_stdout_contains(&out, "--node");
}

#[test]
fn cache_help_lists_all_subcommands() {
    let case = Case::new("help-cache");
    let out = case.run(&["cache", "--help"]);
    assert_success(&out);
    for command in ["clean", "dir", "prune", "stats"] {
        assert_stdout_contains(&out, command);
    }
}

#[test]
fn cache_clean_help_lists_force_flag() {
    let case = Case::new("help-cache-clean");
    let out = case.run(&["cache", "clean", "--help"]);
    assert_success(&out);
    assert_stdout_contains(&out, "--force");
}

#[test]
fn unknown_command_fails_with_clap_error() {
    let case = Case::new("unknown");
    let out = case.run(&["definitely-not-a-command"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "unrecognized subcommand");
}

#[test]
fn missing_subcommand_fails() {
    let case = Case::new("missing-command");
    let out = case.run(&[]);
    assert_failure(&out);
    assert_stderr_contains(&out, "Usage:");
}

#[test]
fn run_without_script_or_eval_is_an_error() {
    let case = Case::new("no-script");
    let out = case.run(&["run"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "required");
}

#[test]
fn run_with_empty_script_path_is_an_error() {
    let case = Case::new("empty-script");
    let out = case.run(&["run", ""]);
    assert_failure(&out);
    assert_stderr_contains(&out, "required");
}

#[test]
fn run_missing_script_is_an_error() {
    let case = Case::new("missing-file");
    let out = case.run(&["run", "does-not-exist.ts"]);
    assert_failure(&out);
    assert_stderr_contains(&out, "Script not found");
}
