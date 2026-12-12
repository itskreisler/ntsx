# AGENTS.md - ntsx Project

## Project Overview
ntsx is an ephemeral Node/TypeScript runner with `--with` deps, `--node` version
pinning, and caching at `~/.cache/ntsx`. The CLI is a standalone Rust binary;
the only supported installation methods are `install.sh` (Linux) and
`install.ps1` (Windows), which download a prebuilt binary from GitHub Releases.

There is no npm/TypeScript installer anymore. Do not add `package.json`,
`tsconfig.json`, `src/*.ts` or any Node-based packaging step.

## Development Environment

> **⚠️ IMPORTANT**: The following environment details are specific to **this machine only** (Kreisler's Windows PC). Do NOT assume these paths or versions exist on other machines. Always verify the environment before building or testing.

### Rust Toolchain
- **Rust**: 1.98.1 via rustup (stable-x86_64-pc-windows-gnu)
- **Installation**: `C:\Users\Kreisler\.cargo\bin` and `C:\Users\Kreisler\.rustup\toolchains\stable-x86_64-pc-windows-gnu`
- **Target**: GNU (not MSVC) - uses rustup's self-contained MinGW

### MinGW
- **Working**: rustup's self-contained MinGW at `C:\Users\Kreisler\.rustup\toolchains\stable-x86_64-pc-windows-gnu\bin` (has `libgcc_eh.a` in `lib/rustlib/x86_64-pc-windows-gnu/lib/self-contained/`)
- **Conflicting (avoid)**: w64devkit at `D:\LIBS\w64devkit\bin` (missing `libgcc_eh.a` - causes build failures)

### Node.js Version Manager
- **nvm**: `C:\Users\Kreisler\AppData\Local\Author Software\nvm` (paths with spaces - causes runtime issues with `.cmd` files)
- **nvm node**: `C:\Users\Kreisler\AppData\Local\Author Software\nvm\.nodejs` (contains `node.exe`, `npx.exe`, `tsx.exe`)

Note: Node/npm here is only needed to run the scripts that ntsx executes. The
ntsx installer itself no longer uses npm.

### Chocolatey
- **Location**: `C:\ProgramData\chocolatey`
- **Installed packages**: ripgrep only

### Build Commands
```bash
# From the repository root; builds the native binary plus every cross target
# that has a linker available (glibc, musl, Windows).
bash rust/build.sh

# Or manually with proper PATH (prioritize rustup's MinGW):
$env:PATH = "C:\Users\Kreisler\.rustup\toolchains\stable-x86_64-pc-windows-gnu\bin;" + ($env:PATH -replace "D:\\LIBS\\w64devkit\\bin;?", "")
cargo build --release --manifest-path rust/Cargo.toml
```

### Testing
```bash
# Rust unit + integration tests
cargo test --manifest-path rust/Cargo.toml

# Test with --node flag (downloads and uses specific Node version)
ntsx run --with chalk --node 26.15.0 -e "import c from 'chalk'; console.log(c.green('hello world'))"

# Test without --node flag (uses system node)
ntsx run --with chalk -e "import c from 'chalk'; console.log(c.blue('hello without node flag'))"

# Debug logging
ntsx run --with chalk --node 26.15.0 -e "..." --debug
```

## Environment Verification (Run Before Building)
```bash
# Verify Rust toolchain
rustc --version
cargo --version

# Verify MinGW (should be rustup's, not w64devkit)
gcc --version
# Should show: gcc.exe (GCC) 13.2.0 or similar from rustup

# Verify PATH priority (rustup MinGW should be first)
$env:PATH -split ';' | Select-Object -First 5

# Verify Node/nvm (if testing scripts)
node --version
npx --version
```

## Installers

| File | Platform | Destination |
|:---|:---|:---|
| `install.sh` | Linux x86_64/aarch64, glibc o musl | `/usr/bin` por defecto; `--local-bin` usa `~/.local/bin` |
| `install.ps1` | Windows x86_64/aarch64 | `%USERPROFILE%\.local\bin` (siempre) |

`install.sh` detects musl with `ldd --version` (falling back to
`/lib/ld-musl-*.so.1` when `ldd` cannot report a libc), then downloads
`ntsx-linux-<arch>-musl` instead of the glibc asset. When installing with
`--local-bin`, it checks `~/.profile`, `~/.bashrc`, `~/.bash_profile`,
`~/.bash_login`, `~/.zshrc`, `~/.zshenv`, `$ZDOTDIR`, the fish config and
`~/.config/fish/conf.d/*.fish` before appending a PATH line, so repeated
installs do not duplicate it.

`install.ps1` checks both the user and machine PATH before appending
`%USERPROFILE%\.local\bin` to the user PATH (never the machine PATH, so no
admin rights are required).

## Release Process

1. Bump `version` in `rust/Cargo.toml` (the release workflow reads its version
   from there; the tag must be `v<version>`).
2. Run the tests and rebuild the binaries with `bash rust/build.sh`.
3. Commit, push `master`, then push the tag:
   ```bash
   git tag v0.1.10
   git push origin v0.1.10
   ```
4. `.github/workflows/release.yml` builds and publishes:
   - `ntsx-linux-x86_64` and `ntsx-linux-aarch64` (glibc)
   - `ntsx-linux-x86_64-musl` and `ntsx-linux-aarch64-musl` (static, Alpine)
   - `ntsx-windows-x86_64.exe` and `ntsx-windows-aarch64.exe`
   - `SHA256SUMS` (generated from the uploaded assets; both installers verify it)

## Key Implementation Details

### Fixed Issues
1. **--node flag not properly managed**: Fixed by using `npx -y tsx` from the custom Node's directory when `--node` is specified
2. **System Node path with spaces breaks execution**: Fixed by preferring `.exe` over `.cmd` on Windows and using npx from the same directory as node binary
3. **nvm path issues**: Avoided by not relying on PATH for npx/tsx when using custom Node
4. **npm install false error**: `prepare_cache` re-emits npm's output and diagnoses missing shared libraries (for example `libatomic.so.1`) and 404s instead of always reporting `Invalid package spec`
5. **Node download errors**: `node_version.rs` distinguishes a missing `curl`/`wget` from a failed download and suggests installing `curl ca-certificates` or using `--node system`
6. **Alpine portability**: releases now include static musl builds, selected automatically by `install.sh`

### Debug Logging
Use `--debug` flag to see detailed execution information:
- Resolved node binary path
- Custom node directory
- Modified PATH
- npx path being used
- Full command being executed

## Project Structure
```
.
├── install.sh                 # Linux installer (glibc/musl, x86_64/aarch64)
├── install.ps1                # Windows installer (x86_64/aarch64)
├── .github/workflows/
│   ├── ci.yml                 # Rust tests + real Node smoke tests
│   └── release.yml            # Builds glibc/musl/Windows assets on tag push
└── rust/
    ├── build.sh               # Cross-compilation script
    ├── setup-cross.sh         # Installs targets and cross toolchains
    ├── Cargo.toml             # Source of truth for the version
    ├── bin/                   # Committed release binaries
    │   ├── linux-aarch64/
    │   ├── linux-aarch64-musl/
    │   ├── linux-x86_64/
    │   ├── linux-x86_64-musl/
    │   ├── windows-aarch64/
    │   └── windows-x86_64/
    └── src/
        ├── cache.rs           # Cache management + npm failure diagnostics
        ├── cli.rs             # CLI definitions (clap)
        ├── config.rs          # Config (cache root)
        ├── main.rs            # Entry point
        ├── node_version.rs    # Node.js download/resolution
        └── run.rs             # Main execution logic (with dev_log)
```

## Important Notes
- Always use `rust/build.sh` for building the release binaries
- On Windows, ensure rustup's MinGW is first in PATH
- The `--node` flag downloads Node.js to `~/.cache/ntsx/node/<version>/`
- Cache for `--with` packages at `~/.cache/ntsx/npm/`
- `rust/bin/` is committed for convenience, but the release workflow rebuilds
  every asset from source; never hand-edit those binaries
