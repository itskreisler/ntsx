//! Bun runtime support tests.

mod common;

use common::*;
use std::fs;

fn argv_file(case: &Case) -> std::path::PathBuf {
    arg_file(case, "argv.txt")
}

#[test]
fn run_er_bun_eval_uses_bun() {
    let mut case = Case::new("run-er-bun-eval");
    case.install_bun();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    case.env("NTSX_BUN_STDOUT", "bun-eval-ok");
    let out = case.run(&["run", "--er", "bun", "-e", "console.log('hi')"]);
    assert_success(&out);
    assert_stdout_contains(&out, "bun-eval-ok");
    let inv = last_invocation(&argv_file(&case));
    assert_eq!(inv.first().map(String::as_str), Some("bun"));
    assert!(inv.iter().any(|a| a == "-e"), "{inv:?}");
    assert!(inv.iter().any(|a| a.contains("console.log")), "{inv:?}");
}

#[test]
fn run_bun_flag_implies_bun_runtime() {
    let mut case = Case::new("run-bun-flag");
    case.install_bun();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    case.env("NTSX_BUN_STDOUT", "bun-flag-ok");
    let script = case.write_work_file("app.ts", "console.log('x')");
    let out = case.run(&["run", "--bun", script.to_str().unwrap()]);
    assert_success(&out);
    assert_stdout_contains(&out, "bun-flag-ok");
    let inv = last_invocation(&argv_file(&case));
    assert_eq!(inv.first().map(String::as_str), Some("bun"));
    assert!(inv.iter().any(|a| a == "run"), "{inv:?}");
    assert!(inv.iter().any(|a| a.ends_with("app.ts")), "{inv:?}");
}

#[test]
fn run_er_bun_uses_cached_downloaded_version_when_no_system_bun() {
    let mut case = Case::new("run-er-bun-cached");
    // Install a fake bun in ntsx cache (as if --bun 1.2.3 was used before).
    let cache_bun_dir = case.cache.join("bun").join("1.2.3");
    fs::create_dir_all(&cache_bun_dir).unwrap();
    // Reuse helper by writing executable manually via fake script style.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = cache_bun_dir.join("bun");
        fs::write(&p, "#!/usr/bin/env bash\nif [ \"$1\" = \"--version\" ]; then echo '1.2.3'; exit 0; fi\nif [ -n \"$NTSX_ARGV_FILE\" ]; then { printf 'bun'; for a in \"$@\"; do printf '\\t%s' \"$a\"; done; printf '\\n'; } >> \"$NTSX_ARGV_FILE\"; fi\necho 'cached-bun-ok'\nexit 0\n").unwrap();
        let mut perm = fs::metadata(&p).unwrap().permissions();
        perm.set_mode(0o755);
        fs::set_permissions(&p, perm).unwrap();
    }
    #[cfg(windows)]
    {
        let p = cache_bun_dir.join("bun.cmd");
        fs::write(&p, "@echo off\r\nif \"%~1\"==\"--version\" (echo 1.2.3 & exit /b 0)\r\nif defined NTSX_ARGV_FILE echo bun %*>>\"%NTSX_ARGV_FILE%\"\r\necho cached-bun-ok\r\nexit /b 0\r\n").unwrap();
    }

    case.env("NTSX_ARGV_FILE", argv_file(&case));
    let out = case.run(&["run", "--er", "bun", "-e", "console.log('hi')"]);
    assert_success(&out);
    assert_stdout_contains(&out, "cached-bun-ok");
    let inv = last_invocation(&argv_file(&case));
    assert_eq!(inv.first().map(String::as_str), Some("bun"));
}

#[test]
fn run_with_bun_uses_bun_install_and_bun_args() {
    let mut case = Case::new("run-with-bun-install");
    case.install_bun();
    case.npm_packages(&["chalk"]); // fake bun install script reads this
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    case.env(
        "NTSX_BUN_INSTALL_ARGS_FILE",
        arg_file(&case, "bun-install.txt"),
    );
    case.env("NTSX_BUN_STDOUT", "bun-with-ok");

    let out = case.run(&[
        "run",
        "--er",
        "bun",
        "--with",
        "chalk",
        "--bun-args",
        "--silent",
        "-e",
        "import 'chalk'; console.log('ok')",
    ]);
    assert_success(&out);
    assert_stdout_contains(&out, "bun-with-ok");

    let install = invocations(&arg_file(&case, "bun-install.txt"));
    assert!(!install.is_empty(), "expected bun install invocation");
    let flat: Vec<String> = install.into_iter().flatten().collect();
    assert!(flat.iter().any(|a| a == "install"), "{flat:?}");

    let inv = last_invocation(&argv_file(&case));
    assert_eq!(inv.first().map(String::as_str), Some("bun"));
    // forwarded bun arg before -e
    assert!(inv.iter().any(|a| a == "--silent"), "{inv:?}");
    assert!(inv.iter().any(|a| a == "-e"), "{inv:?}");
}

#[test]
fn run_bun_subcommand_check_passthrough() {
    let mut case = Case::new("run-bun-check");
    case.install_bun();
    case.env("NTSX_ARGV_FILE", argv_file(&case));
    case.env("NTSX_BUN_STDOUT", "check-ok");
    let script = case.write_work_file("app.ts", "const x: number = 1;");
    let out = case.run(&[
        "run",
        "--er",
        "bun",
        "--bun-args",
        "check",
        script.to_str().unwrap(),
    ]);
    assert_success(&out);
    assert_stdout_contains(&out, "check-ok");
    let inv = last_invocation(&argv_file(&case));
    assert_eq!(inv.first().map(String::as_str), Some("bun"));
    assert_eq!(inv.get(1).map(String::as_str), Some("check"));
    assert!(inv.iter().any(|a| a.ends_with("app.ts")), "{inv:?}");
}

#[test]
fn lock_with_bun_records_bun_runtime() {
    let mut case = Case::new("lock-bun");
    case.install_bun();
    case.npm_packages(&["chalk"]); // fake install uses this
    case.env("NTSX_BUN_VERSION", "1.3.0");
    let script = case.write_work_file("app.ts", "console.log('x')");
    let out = case.run(&[
        "lock",
        "--er",
        "bun",
        "--with",
        "chalk",
        script.to_str().unwrap(),
    ]);
    assert_success(&out);
    let lock_path = format!("{}.lock", script.display());
    let content = fs::read_to_string(&lock_path).unwrap();
    assert!(content.contains("\"name\": \"bun\""), "{content}");
    assert!(content.contains("\"version\": \"1.3.0\""), "{content}");
    assert!(content.contains("\"chalk\""), "{content}");
}
