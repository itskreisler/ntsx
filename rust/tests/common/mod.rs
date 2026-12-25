//! Shared harness for the ntsx CLI integration tests.
//!
//! Every test gets its own HOME, cache and working directory. Node, npm, npx and
//! tsx are tiny fake executables that record their argv, so the tests can assert
//! exactly what ntsx forwards without downloading Node or touching npm.
//!
//! The sanitised PATH removes any directory that contains a real `node`, so the
//! tests are hermetic even on a developer machine with nvm/fnm/system Node.

#![allow(dead_code)]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const MANAGER_ENV: &[&str] = &[
    "NVM_DIR",
    "NVM_HOME",
    "NVM_SYMLINK",
    "FNM_DIR",
    "FNM_MULTISHELL_PATH",
    "N_PREFIX",
    "VOLTA_HOME",
    "NTSX_DEFAULT_NODE",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "ChocolateyInstall",
    "PROGRAMFILES",
    "ProgramW6432",
];

pub fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ntsx")
}

pub struct Scratch {
    pub path: PathBuf,
}

impl Scratch {
    pub fn new(prefix: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "ntsx-test-{prefix}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Scratch { path }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if std::env::var_os("NTSX_TEST_KEEP").is_none() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

fn dir_has_node(dir: &Path) -> bool {
    dir.join("node").is_file() || dir.join("node.exe").is_file() || dir.join("node.cmd").is_file()
}

pub fn path_without_node() -> OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|dir| !dir_has_node(dir))
        .collect();
    std::env::join_paths(dirs).unwrap_or_default()
}

pub struct Case {
    pub dir: Scratch,
    pub home: PathBuf,
    pub cache: PathBuf,
    pub work: PathBuf,
    pub fake_bin: PathBuf,
    pub overrides: Vec<(String, OsString)>,
    /// Keep the real PATH, for opt-in end-to-end tests.
    pub real_path: bool,
}

impl Case {
    pub fn new(name: &str) -> Self {
        let dir = Scratch::new(name);
        let home = dir.path.join("home");
        let cache = dir.path.join("cache");
        let work = dir.path.join("work");
        let fake_bin = dir.path.join("fake-bin");
        for path in [&home, &cache, &work, &fake_bin] {
            fs::create_dir_all(path).unwrap();
        }
        Case {
            dir,
            home,
            cache,
            work,
            fake_bin,
            overrides: Vec::new(),
            real_path: false,
        }
    }

    pub fn env(&mut self, key: &str, value: impl Into<OsString>) -> &mut Self {
        self.overrides.push((key.to_string(), value.into()));
        self
    }

    pub fn remove_env(&mut self, key: &str) -> &mut Self {
        self.overrides.push((key.to_string(), OsString::new()));
        self
    }

    fn path(&self) -> OsString {
        let mut dirs = vec![self.fake_bin.clone()];
        if self.real_path {
            let inherited = std::env::var_os("PATH").unwrap_or_default();
            dirs.extend(std::env::split_paths(&inherited));
        } else {
            dirs.extend(std::env::split_paths(&path_without_node()));
        }
        if let Some((_, value)) = self.overrides.iter().rev().find(|(key, _)| key == "PATH") {
            return value.clone();
        }
        std::env::join_paths(dirs).unwrap_or_default()
    }

    pub fn command_in(&self, dir: &Path, args: &[&str]) -> Command {
        let mut cmd = Command::new(bin());
        cmd.current_dir(dir);
        cmd.env("HOME", &self.home);
        cmd.env("USERPROFILE", &self.home);
        cmd.env("NTSX_CACHE_DIR", &self.cache);
        cmd.env("NTSX_NODE_OFFLINE", "1");
        for key in MANAGER_ENV {
            cmd.env_remove(key);
        }
        cmd.env_remove("NTSX_NODE_MIRROR");
        cmd.env("PATH", self.path());
        for (key, value) in &self.overrides {
            if value.is_empty() {
                cmd.env_remove(key);
            } else {
                cmd.env(key, value);
            }
        }
        cmd.args(args);
        cmd
    }

    pub fn command(&self, args: &[&str]) -> Command {
        self.command_in(&self.work, args)
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    pub fn run_in(&self, dir: &Path, args: &[&str]) -> Output {
        self.command_in(dir, args).output().unwrap()
    }

    pub fn run_with_stdin(&self, args: &[&str], input: &str) -> Output {
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        {
            use std::io::Write;
            child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
        }
        child.wait_with_output().unwrap()
    }

    pub fn spawn(&self, args: &[&str]) -> Child {
        self.command(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    pub fn write_work_file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.work.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, contents).unwrap();
        path
    }

    fn write_exe(&self, dir: &Path, name: &str, unix: &str, windows: &str) -> PathBuf {
        write_exe(dir, name, unix, windows)
    }

    /// Install fake `node`, `npx`, `tsx` and `npm` into the fake bin directory.
    pub fn toolchain(&mut self) -> &mut Self {
        self.install_node();
        self.install_tsx();
        self.install_npm();
        self
    }

    pub fn install_bun(&mut self) -> PathBuf {
        let (unix, windows) = bun_script("1.3.0");
        self.write_exe(&self.fake_bin, "bun", &unix, &windows)
    }

    pub fn install_node(&mut self) -> PathBuf {
        let (unix, windows) = node_script("system");
        let node = self.write_exe(&self.fake_bin, "node", &unix, &windows);
        let (npx_unix, npx_windows) = tsx_script("npx");
        self.write_exe(&self.fake_bin, "npx", &npx_unix, &npx_windows);
        node
    }

    pub fn install_tsx(&mut self) -> PathBuf {
        let (unix, windows) = tsx_script("tsx");
        self.write_exe(&self.fake_bin, "tsx", &unix, &windows)
    }

    pub fn install_npm(&mut self) -> PathBuf {
        let (unix, windows) = npm_script();
        self.write_exe(&self.fake_bin, "npm", &unix, &windows)
    }

    pub fn npm_packages(&mut self, packages: &[&str]) -> &mut Self {
        self.env("NTSX_FAKE_PACKAGES", packages.join(" "));
        self
    }

    pub fn npm_tools(&mut self, tools: &[&str]) -> &mut Self {
        self.env("NTSX_FAKE_TOOLS", tools.join(" "));
        self
    }

    /// Install a fake Node in `~/.cache/ntsx/node/<version>` (the `--node` cache).
    pub fn install_cached_node(&mut self, version: &str) -> PathBuf {
        let (unix, windows) = node_script(&format!("v{version}"));
        let dir = if cfg!(windows) {
            self.cache.join("node").join(version)
        } else {
            self.cache.join("node").join(version).join("bin")
        };
        fs::create_dir_all(&dir).unwrap();
        self.write_exe(&dir, "node", &unix, &windows);
        let (npx_unix, npx_windows) = tsx_script("npx");
        self.write_exe(&dir, "npx", &npx_unix, &npx_windows);
        dir
    }

    /// Install a fake Node the way a version manager would.
    ///
    /// `kind` is `nvm`, `fnm` or `n`. Returns the directory that contains the
    /// node executable.
    pub fn install_manager_node(&mut self, kind: &str, version: &str) -> PathBuf {
        let (unix, windows) = node_script(&format!("v{version}"));
        let dir = match kind {
            "nvm" => {
                self.env("NVM_DIR", self.home.join(".nvm"));
                if cfg!(windows) {
                    self.home.join(".nvm").join(format!("v{version}"))
                } else {
                    self.home
                        .join(".nvm")
                        .join("versions/node")
                        .join(format!("v{version}/bin"))
                }
            }
            "fnm" => {
                let root = self.dir.path.join("fnm");
                self.env("FNM_DIR", &root);
                if cfg!(windows) {
                    root.join("node-versions")
                        .join(format!("v{version}/installation"))
                } else {
                    root.join("node-versions")
                        .join(format!("v{version}/installation/bin"))
                }
            }
            "n" => {
                let root = self.home.join("n");
                self.env("N_PREFIX", &root);
                if cfg!(windows) {
                    root
                } else {
                    root.join("bin")
                }
            }
            other => panic!("unknown manager {other}"),
        };
        fs::create_dir_all(&dir).unwrap();
        self.write_exe(&dir, "node", &unix, &windows);
        let (npx_unix, npx_windows) = tsx_script("npx");
        self.write_exe(&dir, "npx", &npx_unix, &npx_windows);
        dir
    }

    /// Install a fake Node in `%USERPROFILE%\.local\bin` (`uv tool`-style).
    pub fn install_local_bin_node(&mut self, version: &str) -> PathBuf {
        let (unix, windows) = node_script(&format!("v{version}"));
        let dir = self.home.join(".local/bin");
        fs::create_dir_all(&dir).unwrap();
        self.write_exe(&dir, "node", &unix, &windows);
        dir
    }

    /// Install a fake Node where a manager would on Windows, using the
    /// `%APPDATA%` / `%LOCALAPPDATA%` roots rather than manager env vars.
    pub fn install_appdata_manager_node(&mut self, kind: &str, version: &str) -> PathBuf {
        let (unix, windows) = node_script(&format!("v{version}"));
        let appdata = self.dir.path.join("AppData/Roaming");
        let local_appdata = self.dir.path.join("AppData/Local");
        let dir = match kind {
            "nvm" => {
                self.env("APPDATA", &appdata);
                if cfg!(windows) {
                    appdata.join("nvm").join(format!("v{version}"))
                } else {
                    appdata.join("nvm").join(format!("v{version}/bin"))
                }
            }
            "fnm" => {
                self.env("LOCALAPPDATA", &local_appdata);
                if cfg!(windows) {
                    local_appdata
                        .join("fnm/node-versions")
                        .join(format!("v{version}/installation"))
                } else {
                    local_appdata
                        .join("fnm/node-versions")
                        .join(format!("v{version}/installation/bin"))
                }
            }
            "volta" => {
                self.env("LOCALAPPDATA", &local_appdata);
                local_appdata.join("Volta/bin")
            }
            other => panic!("unknown appdata manager {other}"),
        };
        fs::create_dir_all(&dir).unwrap();
        self.write_exe(&dir, "node", &unix, &windows);
        dir
    }

    /// nvm-windows v2 (winget/manual): program root under
    /// `%LOCALAPPDATA%\Author Software\nvm`, versions under `installs/`.
    pub fn install_nvm_v2_node(&mut self, version: &str) -> PathBuf {
        let (unix, windows) = node_script(&format!("v{version}"));
        let local_appdata = self.dir.path.join("AppData/Local");
        self.env("LOCALAPPDATA", &local_appdata);
        let root = local_appdata.join("Author Software/nvm");
        let dir = if cfg!(windows) {
            root.join("installs").join(format!("v{version}"))
        } else {
            root.join("installs").join(format!("v{version}/bin"))
        };
        fs::create_dir_all(&dir).unwrap();
        self.write_exe(&dir, "node", &unix, &windows);
        dir
    }

    /// Chocolatey's all-user nvm-windows package: `%PROGRAMDATA%\nvm`.
    pub fn install_chocolatey_nvm_node(&mut self, version: &str) -> PathBuf {
        let (unix, windows) = node_script(&format!("v{version}"));
        let programdata = self.dir.path.join("ProgramData");
        self.env("PROGRAMDATA", &programdata);
        self.env("ChocolateyInstall", programdata.join("chocolatey"));
        let root = programdata.join("nvm");
        let dir = if cfg!(windows) {
            root.join(format!("v{version}"))
        } else {
            root.join(format!("v{version}/bin"))
        };
        fs::create_dir_all(&dir).unwrap();
        self.write_exe(&dir, "node", &unix, &windows);

        // Also a shim directory, as Chocolatey would add to PATH.
        let shim = programdata.join("chocolatey/bin");
        fs::create_dir_all(&shim).unwrap();
        dir
    }

    /// fnm's active default alias (`%APPDATA%\fnm\aliases\default`).
    pub fn install_fnm_alias_node(&mut self, version: &str) -> PathBuf {
        let (unix, windows) = node_script(&format!("v{version}"));
        let appdata = self.dir.path.join("AppData/Roaming");
        self.env("APPDATA", &appdata);
        let dir = appdata.join("fnm/aliases/default");
        fs::create_dir_all(&dir).unwrap();
        self.write_exe(&dir, "node", &unix, &windows);
        dir
    }

    /// A portable package link directory created by WinGet.
    pub fn install_winget_link_node(&mut self, version: &str) -> PathBuf {
        let (unix, windows) = node_script(&format!("v{version}"));
        let local_appdata = self.dir.path.join("AppData/Local");
        self.env("LOCALAPPDATA", &local_appdata);
        let dir = local_appdata.join("Microsoft/WinGet/Links");
        fs::create_dir_all(&dir).unwrap();
        self.write_exe(&dir, "node", &unix, &windows);
        dir
    }

    /// Unix-only helper for the auto-download test: a fake `curl` and `tar`.
    #[cfg(unix)]
    pub fn install_fake_download(&mut self, version: &str) {
        let archive_dir = format!("node-v{}-{}-{}", version, node_platform(), node_arch());
        let node_source = self.dir.path.join("download-node");
        let npx_source = self.dir.path.join("download-npx");
        let (node_unix, _) = node_script(&format!("v{version}"));
        let (npx_unix, _) = tsx_script("npx");
        write_exe(&self.dir.path, "download-node", &node_unix, "");
        write_exe(&self.dir.path, "download-npx", &npx_unix, "");

        let curl = "out=\"\"\nprev=\"\"\nif [ -n \"$NTSX_CURL_ARGV_FILE\" ]; then printf '%s\\n' \"$@\" > \"$NTSX_CURL_ARGV_FILE\"; fi\nfor a in \"$@\"; do\n  if [ \"$prev\" = \"-o\" ]; then out=\"$a\"; fi\n  prev=\"$a\"\ndone\n[ -n \"$out\" ] && printf 'fake archive\\n' > \"$out\"\nexit 0\n";
        let tar = format!(
            "dest=\"\"\nprev=\"\"\nfor a in \"$@\"; do\n  if [ \"$prev\" = \"-C\" ]; then dest=\"$a\"; fi\n  prev=\"$a\"\ndone\nmkdir -p \"$dest/{archive_dir}/bin\"\ncp \"{}\" \"$dest/{archive_dir}/bin/node\"\ncp \"{}\" \"$dest/{archive_dir}/bin/npx\"\nchmod +x \"$dest/{archive_dir}/bin/node\" \"$dest/{archive_dir}/bin/npx\"\nexit 0\n",
            node_source.display(),
            npx_source.display()
        );
        write_exe(&self.fake_bin, "curl", curl, "");
        write_exe(&self.fake_bin, "tar", &tar, "");
    }
}

pub fn write_exe(dir: &Path, name: &str, _unix: &str, _windows: &str) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{_unix}")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
    #[cfg(windows)]
    {
        let path = dir.join(format!("{name}.cmd"));
        fs::write(&path, format!("@echo off\r\n{_windows}\r\n")).unwrap();
        path
    }
}

#[cfg(unix)]
pub fn node_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "win"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

#[cfg(unix)]
pub fn node_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "x86",
        other => other,
    }
}

fn bun_script(label: &str) -> (String, String) {
    let unix = format!(
        "if [ -n \"$NTSX_ARGV_FILE\" ]; then {{ printf 'bun'; for a in \"$@\"; do printf '\\t%s' \"$a\"; done; printf '\\n'; }} >> \"$NTSX_ARGV_FILE\"; fi\n\
if [ \"${{1:-}}\" = \"--version\" ]; then printf 'v{label}\\n'; exit 0; fi\n\
if [ \"${{1:-}}\" = \"install\" ]; then\n\
  if [ -n \"$NTSX_BUN_INSTALL_ARGS_FILE\" ]; then {{ printf 'bun'; for a in \"$@\"; do printf '\\t%s' \"$a\"; done; printf '\\n'; }} >> \"$NTSX_BUN_INSTALL_ARGS_FILE\"; fi\n\
  mkdir -p node_modules/.bin\n\
  for pkg in $NTSX_FAKE_PACKAGES; do mkdir -p \"node_modules/$pkg\"; printf '{{\"name\":\"%s\",\"version\":\"0.0.0\"}}' \"$pkg\" > \"node_modules/$pkg/package.json\"; done\n\
  exit \"${{NTSX_BUN_INSTALL_EXIT:-0}}\";\n\
fi\n\
if [ -n \"$NTSX_BUN_STDOUT\" ]; then printf '%s\\n' \"$NTSX_BUN_STDOUT\"; fi\n\
if [ -n \"$NTSX_BUN_STDERR\" ]; then printf '%s\\n' \"$NTSX_BUN_STDERR\" >&2; fi\n\
exit \"${{NTSX_BUN_EXIT:-0}}\"\n"
    );
    let windows = format!(
        "if defined NTSX_ARGV_FILE echo bun %*>>\"%NTSX_ARGV_FILE%\"\r\n\
if \"%~1\"==\"--version\" (echo v{label} & exit /b 0)\r\n\
if \"%~1\"==\"install\" (\r\n\
  if defined NTSX_BUN_INSTALL_ARGS_FILE echo bun %*>>\"%NTSX_BUN_INSTALL_ARGS_FILE%\"\r\n\
  if not exist node_modules\\.bin mkdir node_modules\\.bin\r\n\
  for %%P in (%NTSX_FAKE_PACKAGES%) do (\r\n\
    if not exist node_modules\\%%P mkdir node_modules\\%%P\r\n\
    > node_modules\\%%P\\package.json echo {{\"name\":\"%%P\",\"version\":\"0.0.0\"}}\r\n\
  )\r\n\
  if defined NTSX_BUN_INSTALL_EXIT exit /b %NTSX_BUN_INSTALL_EXIT%\r\n\
  exit /b 0\r\n\
)\r\n\
if defined NTSX_BUN_STDOUT echo %NTSX_BUN_STDOUT%\r\n\
if defined NTSX_BUN_STDERR echo %NTSX_BUN_STDERR% 1>&2\r\n\
if defined NTSX_BUN_EXIT exit /b %NTSX_BUN_EXIT%\r\n\
exit /b 0"
    );
    (unix, windows)
}

fn node_script(label: &str) -> (String, String) {
    let unix = format!(
        "if [ -n \"$NTSX_ARGV_FILE\" ]; then {{ printf 'node'; for a in \"$@\"; do printf '\\t%s' \"$a\"; done; printf '\\n'; }} >> \"$NTSX_ARGV_FILE\"; fi\n\
for a in \"$@\"; do\n\
  if [ \"$a\" = \"--version\" ]; then\n\
    if [ -n \"$NTSX_NODE_VERSION\" ]; then printf 'v%s\\n' \"$NTSX_NODE_VERSION\"; else printf 'v{label}\\n'; fi\n\
    exit 0\n\
  fi\n\
done\n\
if [ -n \"$NTSX_NODE_SLEEP\" ]; then exec sleep \"$NTSX_NODE_SLEEP\"; fi\n\
if [ -n \"$NTSX_NODE_STDOUT\" ]; then printf '%s\\n' \"$NTSX_NODE_STDOUT\"; else printf 'fake-node:{label}\\n'; fi\n\
exit \"${{NTSX_NODE_EXIT:-0}}\"\n"
    );
    let windows = format!(
        "if defined NTSX_ARGV_FILE echo node %*>>\"%NTSX_ARGV_FILE%\"\r\n\
echo %* | findstr /C:\"--version\" >nul\r\n\
if not errorlevel 1 (\r\n\
  if defined NTSX_NODE_VERSION (echo v%NTSX_NODE_VERSION%) else (echo v{label})\r\n\
  exit /b 0\r\n\
)\r\n\
if defined NTSX_NODE_SLEEP powershell -NoProfile -Command \"Start-Sleep -Seconds %NTSX_NODE_SLEEP%\"\r\n\
if defined NTSX_NODE_STDOUT (echo %NTSX_NODE_STDOUT%) else (echo fake-node:{label})\r\n\
if defined NTSX_NODE_EXIT exit /b %NTSX_NODE_EXIT%\r\n\
exit /b 0"
    );
    (unix, windows)
}

fn tsx_script(kind: &str) -> (String, String) {
    let unix = format!(
        "if [ -n \"$NTSX_ARGV_FILE\" ]; then {{ printf '{kind}'; for a in \"$@\"; do printf '\\t%s' \"$a\"; done; printf '\\n'; }} >> \"$NTSX_ARGV_FILE\"; fi\n\
if [ -n \"$NTSX_TSX_SLEEP\" ]; then sleep \"$NTSX_TSX_SLEEP\"; fi\n\
if [ -n \"$NTSX_TSX_STDOUT\" ]; then printf '%s\\n' \"$NTSX_TSX_STDOUT\"; elif [ -n \"$NTSX_NODE_STDOUT\" ]; then printf '%s\\n' \"$NTSX_NODE_STDOUT\"; else printf 'fake-{kind}\\n'; fi\n\
exit \"${{NTSX_TSX_EXIT:-0}}\"\n"
    );
    let upper = kind.to_ascii_uppercase();
    let windows = format!(
        "if defined NTSX_ARGV_FILE echo {kind} %*>>\"%NTSX_ARGV_FILE%\"\r\n\
if defined NTSX_TSX_SLEEP powershell -NoProfile -Command \"Start-Sleep -Seconds %NTSX_TSX_SLEEP%\"\r\n\
if defined NTSX_TSX_STDOUT (echo %NTSX_TSX_STDOUT%) else (if defined NTSX_NODE_STDOUT (echo %NTSX_NODE_STDOUT%) else (echo fake-{kind}))\r\n\
if defined NTSX_TSX_EXIT exit /b %NTSX_TSX_EXIT%\r\n\
if defined NTSX_{upper}_EXIT exit /b %NTSX_{upper}_EXIT%\r\n\
exit /b 0"
    );
    (unix, windows)
}

fn npm_script() -> (String, String) {
    let unix = r#"if [ -n "$NTSX_NPM_ARGV_FILE" ]; then { printf 'npm'; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$NTSX_NPM_ARGV_FILE"; fi
printf 'fake npm install\n'
ver="${NTSX_FAKE_VERSION:-1.2.3}"
if [ -n "$NTSX_FAKE_PACKAGES" ]; then
  for p in $NTSX_FAKE_PACKAGES; do
    mkdir -p "node_modules/$p"
    name="${p##*/}"
    printf '{"name":"%s","version":"%s","bin":{"%s":"bin.js"}}\n' "$p" "$ver" "$name" > "node_modules/$p/package.json"
  done
fi
if [ -n "$NTSX_FAKE_TOOLS" ]; then
  mkdir -p node_modules/.bin
  for t in $NTSX_FAKE_TOOLS; do
    cat > "node_modules/.bin/$t" <<'NTSX_TOOL'
#!/bin/sh
if [ -n "$NTSX_TOOL_ARGV_FILE" ]; then printf '%s\n' "$@" >> "$NTSX_TOOL_ARGV_FILE"; fi
printf 'tool:%s\n' "$*"
exit "${NTSX_TOOL_EXIT:-0}"
NTSX_TOOL
    chmod +x "node_modules/.bin/$t"
  done
fi
if [ -n "$NTSX_NPM_STDERR" ]; then printf '%s\n' "$NTSX_NPM_STDERR" >&2; fi
exit "${NTSX_NPM_EXIT:-0}"
"#
        .to_string();

    let windows = r#"if defined NTSX_NPM_ARGV_FILE echo npm %*>>"%NTSX_NPM_ARGV_FILE%"
echo fake npm install
if defined NTSX_FAKE_PACKAGES (
  for %%p in (%NTSX_FAKE_PACKAGES%) do (
    if not exist "node_modules\%%p" mkdir "node_modules\%%p"
    for %%n in (%%~npp) do (
      echo {"name":"%%p","version":"%NTSX_FAKE_VERSION%","bin":{"%%~np":"bin.js"}}> "node_modules\%%p\package.json"
    )
  )
)
if defined NTSX_FAKE_TOOLS (
  if not exist "node_modules\.bin" mkdir "node_modules\.bin"
  for %%t in (%NTSX_FAKE_TOOLS%) do (
    (
      echo @echo off
      echo if defined NTSX_TOOL_ARGV_FILE echo %%*^>^>"%%NTSX_TOOL_ARGV_FILE%%"
      echo echo tool:%%*
      echo exit /b %%NTSX_TOOL_EXIT%%
    ) > "node_modules\.bin\%%t.cmd"
    copy /Y "node_modules\.bin\%%t.cmd" "node_modules\.bin\%%t" >nul
  )
)
if defined NTSX_NPM_STDERR echo %NTSX_NPM_STDERR% 1>&2
if defined NTSX_NPM_EXIT exit /b %NTSX_NPM_EXIT%
exit /b 0"#
        .to_string();

    (unix, windows)
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

#[track_caller]
pub fn assert_success(output: &Output) -> &Output {
    assert!(
        output.status.success(),
        "expected success, got {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        stdout(output),
        stderr(output)
    );
    output
}

#[track_caller]
pub fn assert_failure(output: &Output) -> &Output {
    assert!(
        !output.status.success(),
        "expected failure, got success\nstdout:\n{}\nstderr:\n{}",
        stdout(output),
        stderr(output)
    );
    output
}

#[track_caller]
pub fn assert_stdout_contains(output: &Output, needle: &str) {
    let out = stdout(output);
    assert!(
        out.contains(needle),
        "stdout does not contain {needle:?}:\n{out}"
    );
}

#[track_caller]
pub fn assert_stderr_contains(output: &Output, needle: &str) {
    let err = stderr(output);
    assert!(
        err.contains(needle),
        "stderr does not contain {needle:?}:\n{err}"
    );
}

/// Every invocation recorded by a fake executable, split into argv tokens.
/// The first token is the executable kind (`node`, `tsx`, `npx`, `npm`).
pub fn invocations(path: &Path) -> Vec<Vec<String>> {
    let Ok(contents) = fs::read_to_string(path) else {
        return Vec::new();
    };
    contents
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            // Unix fakes write tab-separated tokens; batch output is a quoted
            // command line, so split it while preserving quoted arguments.
            if line.contains('\t') {
                line.split('\t')
                    .map(|token| token.to_string())
                    .collect::<Vec<_>>()
            } else {
                split_batch_args(line)
            }
        })
        .collect()
}

fn split_batch_args(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in line.chars() {
        match ch {
            '"' => quoted = !quoted,
            ch if ch.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            ch => current.push(ch),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

pub fn last_invocation(path: &Path) -> Vec<String> {
    invocations(path).pop().unwrap_or_default()
}

/// Flatten every recorded line. Used for fake tools, which record one argument
/// per line on Unix and a single whitespace-separated line on Windows.
pub fn all_recorded_tokens(path: &Path) -> Vec<String> {
    invocations(path).into_iter().flatten().collect()
}

pub fn wait_until(timeout: Duration, mut predicate: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if predicate() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

pub fn arg_file(case: &Case, name: &str) -> PathBuf {
    case.dir.path.join(name)
}
