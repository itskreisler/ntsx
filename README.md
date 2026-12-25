<div align="center">

# ⚡ ntsx

[![CI](https://github.com/itskreisler/ntsx/actions/workflows/ci.yml/badge.svg)](https://github.com/itskreisler/ntsx/actions)
[![Release](https://img.shields.io/github/v/release/itskreisler/ntsx)](https://github.com/itskreisler/ntsx/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](/LICENSE)

**Run any Node/TS script with ephemeral dependencies — no `npm install`, no project pollution.**

```bash
ntsx run --with chalk -e "import c from 'chalk'; console.log(c.green('hello world'))"
```

**Plant, run, restore. Your `node_modules` stays exactly as it was.**
*`uv --with`, but for Node.js.*

> 🌐 [Español](/README-es.md)

---

<p>
  <b>npm run</b> ·
  <b>tsx</b> ·
  <b>npx</b> ·
  <b>uv --with</b> ·
  <b>Node ≥ 26</b>
</p>

</div>

---

## What is this?

`ntsx` runs a script (`.js`, `.cjs`, `.mjs`, `.ts`, or inline code with `-e`) with **ephemeral
dependencies**: it installs them on the fly into an isolated cache (`~/.cache/ntsx`), links them
through a temporary `node_modules`, and **restores your real `node_modules` when done**.

A snippet, a scraper, a throwaway API, a QR in your terminal... **without ever touching the
`package.json`** of your project. Like `uv --with`, but for Node.

```bash
# a script that needs deps you DON'T have installed
ntsx run --with axios --with jsdom examples/scrape.ts

# inline code, without creating a single file
ntsx run --with qrcode -e "import QR from 'qrcode'; QR.toString('https://npmjs.com/package/@kreisler/ntsx', {type:'terminal', small:true}).then(console.log)"

# pinned versions
ntsx run --with chalk@^4 script.js arg1

# pin Node version
ntsx run --node 26.15.0 script.ts

# generate lockfile
ntsx lock script.ts

# run ephemeral tool
ntsx tool prettier --write script.ts

# pass args to the script
ntsx run --with axios diario.ts --fecha hoy
```

## Why ntsx over <del>npx/tsx/npm</del>?

| What you want to do | npx | tsx | ntsx |
|---|---|---|---|
| Run TS without installing anything | ❌ no transpile | ✅ | ✅ |
| Use a dep you don't have installed | ⚠️ `npx -p chalk` (ugly) | ❌ needs `npm i` | ✅ `--with chalk` |
| Repeatable, pinned versions | ⚠️ | ❌ | ✅ `--with @scope/pkg@^2` |
| Never touch your `package.json` | ✅ | ❌ | ✅ |
| Never break your `node_modules` | ❌ often leaves a mess | ⚠️ | ✅ (restored) |
| Cache reused across runs | ⚠️ | ❌ | ✅ `~/.cache/ntsx` |

**Flag order**: everything **before** the script is for the runner, everything **after** goes to the
script (same as tsx):

```bash
ntsx run --tsx-args "--tsconfig=tsconfig.custom.json" src/main.ts --verbose
#                       ↑ runner flags                    ↑ script flags
```

**Eval args with `-e`**: inline code uses the classic `node -e` / `tsx -e` convention — script
arguments go **after** a `--` separator (flags like `-h` or `--name=x` are otherwise claimed by the
CLI or by node itself):

```bash
ntsx run --with argv2object -e "import a from 'argv2object'; console.log(a())" -- -h --name=Kreisler --is-admin
#                                                                          ↑ script args
```

## Real examples

```bash
# 🕷️ Scraper with axios + jsdom
ntsx run --with axios --with jsdom examples/scrape.ts https://example.com
# title:  Example Domain
# h1:     Example Domain
# links:  1

# 📟 Scanable QR straight in your terminal
ntsx run --with qrcode examples/qr.ts "https://npmjs.com/package/@kreisler/ntsx"

# 🚀 Express API
ntsx run --with express examples/express-api.ts

# ⚡ Hono API (+ native node server)
ntsx run --with @hono/node-server --with hono examples/hono-api.ts

# 🛠️ Complex stacks (Express + Axios + CORS + Multer + Zod)
ntsx run --with express --with axios --with cors --with multer --with zod examples/21-express-stack.ts

# 🔐 Hono + JOSE JWT authentication
ntsx run --with hono --with @hono/node-server --with jose examples/22-hono-jwt.ts

# 🔑 TOTP + QR Code generator (Axios + OTPAuth + QRCode)
ntsx run --with axios --with otpauth --with qrcode examples/23-otpauth-qr.ts

# 🎯 Script argument pass-through
ntsx run --with argv2object examples/24-argv.ts --name=Kreisler archivo.txt --debug

# 🎯 Inline eval + script args (use -- to separate)
ntsx run --with argv2object -e "import a from 'argv2object'; console.log(a(true))" -- -h --help --name=Kreisler --is-admin
```

### Long-running servers: `ntsx` + pm2

`ntsx` runs the runner in an async `spawn` and **restores `node_modules` even when killed** by
`SIGINT`/`SIGTERM` (Ctrl+C or `pm2 stop`). So your server lives 24/7 and your project stays clean:

```bash
pm2 start ntsx --name api -- run --with express examples/express-api.ts
pm2 list
curl http://localhost:3000/
pm2 stop api       # → the original node_modules comes back
```

## How it works


```mermaid
flowchart TD
    A(["⚡ ntsx run --with chalk -e ..."])

    A --> B["1. Hash workspace + dependencies"]
    B --> C[("📦 ~/.cache/ntsx/workspaceHash/depsHash")]
    C --> D{"2. Dependencies installed?"}

    D -->|Yes| E["Skip npm install"]
    D -->|No| F["Generate package.json"]
    F --> G["npm install - isolated"]

    E --> H
    G --> H

    subgraph ENV["3. Temporary environment"]
        H["Stash node_modules (.bak)"]
        H --> I["Symlink ephemeral node_modules"]
    end

    I --> J{"4. Select runtime"}

    subgraph RUNTIME["Execution"]
        J -->|.ts| K["tsx"]
        J -->|.js| L["node"]
        J -->|eval| M["tsx"]
        J -->|--eval-runtime node| N["node"]
    end

    K --> O["Execute script"]
    L --> O
    M --> O
    N --> O

    O --> P["5. ALWAYS restore original node_modules"]
    P --> Q(["✅ Done"])

    classDef start fill:#2563eb,stroke:#60a5fa,color:#fff
    classDef process fill:#172554,stroke:#3b82f6,color:#dbeafe
    classDef decision fill:#713f12,stroke:#eab308,color:#fef3c7
    classDef cache fill:#064e3b,stroke:#10b981,color:#d1fae5
    classDef runtime fill:#312e81,stroke:#818cf8,color:#e0e7ff
    classDef restore fill:#14532d,stroke:#22c55e,color:#dcfce7
    classDef finish fill:#166534,stroke:#4ade80,color:#fff

    class A start
    class B,F,G,H,I process
    class D,J decision
    class C cache
    class E,K,L,M,N,O runtime
    class P restore
    class Q finish

    style ENV fill:#0f172a,stroke:#64748b,color:#e2e8f0
    style RUNTIME fill:#0f172a,stroke:#818cf8,color:#e2e8f0
```


**Guaranteed integrity**: your real `node_modules` is stashed as `.ntsx-<ts>.bak`, the cache is
symlinked in, and when the run ends (signals included) it is restored. It is never destroyed.
**Orphaned symlinks from a crash self-heal** on the next run.

> From the second run on it's **instant** (the cache already has the deps).

## Cache management

```bash
ntsx cache stats            # workspaces + size
ntsx cache dir              # print absolute cache path
ntsx cache clean            # asks for confirmation
ntsx cache clean --force    # nukes it mercilessly
ntsx cache prune            # clean up orphaned cache items
```

```
~/.cache/ntsx/                # on Windows: %USERPROFILE%\.cache\ntsx
  node/<version>/             # downloaded Node runtimes
  bun/<version>/              # downloaded Bun runtimes (latest or pinned)
  <workspaceHash>/            # isolated per project (never mixes projects)
    <depsHash>/               # isolated per dep set
      node_modules/
```

## Commands and flags

Use `ntsx --help` to list commands, `ntsx <command> --help` for command options, and
`ntsx --version` (or `ntsx -V`) to print the installed version.

### `ntsx run`

Run a script or inline code. TypeScript files use `tsx`; JavaScript files use Node.

| Flag | Description |
|------|-------------|
| `-w, --with <pkg>` | Add an ephemeral dependency; repeat to add more |
| `-e, --eval <code>` | Run inline code instead of a file |
| `--eval-runtime <tsx\|node\|bun>`, `--er` | Runtime for inline code / script execution; defaults to `tsx` |
| `--bun [version]` | Use Bun runtime (implies `--er bun`). Optionally pin/download a version (`--bun`, `--bun 1.2.3`, `--bun latest`) |
| `--bun-args <flags>` | Forward flags/subcommands to Bun (install/run/check/lint/fmt/...). Repeatable |
| `--tsx-args <flags>` | Forward flags to `tsx`; repeatable |
| `--node-args <flags>` | Forward flags to Node; repeatable |
| `--npm-args <flags>` | Forward flags to `npm install`; repeatable |
| `-d, --debug` | Print internal execution details |
| `--node <version>` | Select Node: an exact version, major version, or `system`, `latest`, or `lts` |
| `<script> [args...]` | Run a script and pass it arguments |
| `-- [args...]` | Separate inline-eval arguments from runner options |

Node downloads show real `curl` or `wget` transfer progress, and dependency installs retain npm's own progress output.

```bash
# Add multiple dependencies and run inline TypeScript
ntsx run --with chalk -w zod -e "import c from 'chalk'; console.log(c.green('hello'))"

# Use the long eval option and explicitly select tsx
ntsx run --eval "console.log('hello')" --eval-runtime tsx

# Use Bun runtime (native TS/JS). --er is an alias for --eval-runtime
ntsx run --er bun -e "console.log(Bun.version)"
ntsx run --bun -e "console.log('bun runtime')"
ntsx run --bun 1.2.3 -e "console.log(Bun.version)"   # downloads/pins Bun version

# If you already downloaded a Bun version before, `--er bun` reuses the latest cached Bun download
ntsx run --er bun app.ts

# With --with on Bun, ntsx uses Bun's own dependency installer (bun install)
ntsx run --er bun --with zod -e "import {z} from 'zod'; console.log(z.string().parse('ok'))"

# Use Bun native subcommands (check/lint/fmt/test/...)
ntsx run --er bun --bun-args "check" app.ts
ntsx run --er bun --bun-args "lint" .
ntsx run --er bun --bun-args "fmt" .

# Choose native Node for inline JavaScript and forward Node flags
ntsx run --eval-runtime node --node-args "--trace-warnings" -e "console.log(process.version)"

# Print the runner's internal steps while running
ntsx run --debug -e "console.log('debug enabled')"

# Forward flags to tsx
ntsx run --tsx-args "--tsconfig=tsconfig.custom.json --env-file=.env" \
  --with chalk app.ts

# Forward npm install options when adding dependencies
ntsx run --with chalk --npm-args "--no-fund --no-audit" -e "console.log('ready')"

# Pin a Node version, select a major or alias, or use the system Node
ntsx run --node 26.15.0 app.js
ntsx run --node 26 app.js
ntsx run --node latest app.js
ntsx run --node lts app.js
ntsx run --node system --eval-runtime node -e "console.log(process.version)"

# Script arguments follow the script; inline-eval arguments follow `--`
ntsx run app.ts --name=Kreisler -h
ntsx run -e "console.log(process.argv)" -- --name=Kreisler -h
```

### `ntsx lock`

Generate `<script>.lock` beside the script. `--with`/`-w` can be repeated to record
dependencies; `--node` selects the Node version recorded in the lockfile, and `--bun` / `--er bun`
selects Bun for install+runtime metadata.

```bash
ntsx lock --node 26.15.0 --with chalk -w zod app.js
ntsx lock --er bun --with zod app.ts
# Lockfile generated at app.js.lock
```

Script metadata can provide dependencies, a Node version, and an inline runtime in a JSDoc block
marked with `@ntsx`. A command-line runtime/version flag overrides metadata values.

### `ntsx tool`

Run an npm package's executable without adding it to your project. Both forms are supported;
arguments after the tool name (including flags such as `-h`) are passed to that executable.
Use `--node <version>` either after `tool` or after `tool run`.

```bash
ntsx tool run prettier --write src/index.ts
ntsx tool --node 26.15.0 prettier --write src/index.ts
ntsx tool run --node 26.15.0 prettier --write src/index.ts
```

### `ntsx cache`

| Command | Description |
|---------|-------------|
| `ntsx cache dir` | Print the absolute cache directory |
| `ntsx cache stats` | Show cached workspace count and size |
| `ntsx cache clean` | Ask for confirmation, then remove the cache |
| `ntsx cache clean --force` or `-f` | Remove the cache without confirmation |
| `ntsx cache prune` | Remove incomplete and empty cached workspaces |

```bash
ntsx cache dir
ntsx cache stats
ntsx cache clean
ntsx cache clean --force
ntsx cache clean -f
ntsx cache prune
```

## Script Metadata

Scripts can declare dependencies, a Node version, and a runtime in a JSDoc header marked with
`@ntsx`:

```typescript
/**
 * @ntsx
 * @with chalk
 * @node {26.15.0}
 * @runtime {tsx}
 */

import chalk from 'chalk';
import axios from 'axios'
```

Now run simply: `ntsx run script.ts`

## When NOT to use ntsx

`ntsx` shines for **à-la-carte utilities**, not for build frameworks with their own scaffolding
(Astro, Vite, Angular, Next, Nuxt...). Use their official toolkit (`npm create <x>`) for those.

> ✨ ntsx = zero friction for the **99% of scripts**: paste it in snippets, ship it in production.

## Install

Linux (detects x86_64/aarch64 and glibc/musl, then verifies the release `SHA256SUMS`):

```bash
curl -fsSL https://raw.githubusercontent.com/itskreisler/ntsx/master/install.sh | sh
```

The installer uses `/usr/bin` when it is writable and otherwise falls back to `~/.local/bin`. To force the per-user location (and let the installer add it to your shell profile):

```bash
curl -fsSL https://raw.githubusercontent.com/itskreisler/ntsx/master/install.sh | sh -s -- --local-bin
```

Windows 10/11 (PowerShell; installs to `%USERPROFILE%\.local\bin` and adds it to the user PATH):

```powershell
irm https://raw.githubusercontent.com/itskreisler/ntsx/master/install.ps1 | iex
```

Both installers download the matching asset from the latest GitHub Release and verify it against the published `SHA256SUMS`. Pushing a tag that matches `rust/Cargo.toml` (for example `v0.1.10`) triggers the release workflow, which builds Linux glibc (x86_64/aarch64), Linux musl (x86_64/aarch64) and Windows (x86_64/aarch64) binaries.

[![skills.sh](https://skills.sh/b/itskreisler/ntsx)](https://skills.sh/itskreisler/ntsx)

**Requirements:** Linux (x86_64/aarch64) or Windows 10 version 1809+ (x86_64/aarch64). Rust/Cargo is only required to build from source and run the test suite.

## Stack

- Rust is the source of truth for the CLI and its tests
- `install.sh` (Linux) and `install.ps1` (Windows) download and verify the matching release binary
- Rust test suite: `cargo test --manifest-path rust/Cargo.toml`

### Tests

Run the Rust suite from the repository root with `cargo test --manifest-path rust/Cargo.toml`.

---

<div align="center">

MIT · made with ❤️ for people in a hurry

</div>
