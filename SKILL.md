# ntsx contributor guide

Rust is the source of truth for the `ntsx` CLI. The npm package is only a TypeScript installer; it detects the host platform and architecture, downloads the matching binary from the corresponding GitHub Release, and configures its install path.

## Install the native CLI

```bash
npx -y @kreisler/ntsx --install
npx -y @kreisler/ntsx --install --local-bin
```

`--local-bin` forces `~/.local/bin` on Linux. Windows always installs to `%USERPROFILE%\\.local\\bin`; Linux otherwise prefers `/usr/bin` when writable and falls back to the user-local directory.

## Source and verification

- Native CLI implementation: `rust/src/`
- Rust unit/integration tests: `rust/tests/`
- Release binaries are built and published only after the reusable CI workflow passes, including Rust tests, Node-manager smoke tests (`n`, nvm, fnm), and the no-Node container test.
- Run Rust tests with `cargo test --manifest-path rust/Cargo.toml`.
- Build the TypeScript installer with `npm run build`; it does not implement CLI behavior.
