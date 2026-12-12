---
name: ntsx
description: Run Node/TS scripts with ephemeral dependencies (--with) and isolated cache. Zero project pollution, automatic node_modules restoration. Like uv --with, but for Node.
---

# ntsx Skill

## What it does

`ntsx` runs Node.js/TypeScript scripts with **ephemeral dependencies**: it installs them on the fly into an isolated cache (`~/.cache/ntsx`), links them through a temporary `node_modules`, and **restores your real `node_modules` when done**.

**Like `uv --with`, but for Node.js.**

A snippet, a scraper, a throwaway API, a QR in your terminal... **without ever touching the `package.json`** of your project.

## When to use it

✅ You need a dependency you don't have installed  
✅ You want pinned, repeatable versions without modifying your `package.json`  
✅ You need to avoid breaking your project's `node_modules`  
✅ You want cache reuse across runs (dependencies cached in `~/.cache/ntsx`)  
✅ You're running throwaway scripts, scrapers, APIs, or CLI tools  
✅ You want to run TypeScript without transpilation setup  
✅ You need to quickly test something without project setup  

❌ You're using build frameworks with their own scaffolding (Astro, Vite, Angular, Next.js, Nuxt...) — use their official toolkit (`npm create <x>`) for those  

## NOT for

- Build frameworks with their own scaffolding (Astro, Vite, Angular, Next.js, Nuxt...)  
- Use their official toolkit (`npm create <x>`) for those instead  

## Installation

Install the standalone binary first.

Linux (detects x86_64/aarch64 and glibc/musl):

```bash
curl -fsSL https://raw.githubusercontent.com/itskreisler/ntsx/master/install.sh | sh
# without root:
curl -fsSL https://raw.githubusercontent.com/itskreisler/ntsx/master/install.sh | sh -s -- --local-bin
```

Windows 10/11 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/itskreisler/ntsx/master/install.ps1 | iex
```

Then install the skill (one-time):

```bash
npx skills add itskreisler/ntsx --skill ntsx

# Or globally
npx skills add itskreisler/ntsx --global --skill ntsx
```

After installation, the skill is available in: `.\.agents\skills\ntsx`
(Windows) or `~/.agents/skills/ntsx` (Linux/macOS)
Available to: OpenCode, Claude Code, Codex, Cline, Cursor, and 15+ other agents.

## Basic Usage

### Run a script with ephemeral dependencies

```bash
ntsx run --with chalk -e "import c from 'chalk'; console.log(c.green('hello world'))"
```

### With multiple dependencies

```bash
ntsx run --with axios --with jsdom examples/scrape.ts https://example.com
```

### Inline code, without creating a file

```bash
ntsx run --with qrcode -e "import QR from 'qrcode'; QR.toString('https://npmjs.com/package/@kreisler/ntsx')"
```

### Pin Node version

```bash
ntsx run --node 26.15.0 script.ts
```

### Generate lockfile

```bash
ntsx lock --with chalk -w zod app.js
```

### Run an ephemeral tool

```bash
ntsx tool run prettier --write script.ts
```

## Flags & Options Reference

| Flag | Short | Description | Example |
|------|-------|-------------|---------|
| `-w, --with` | `--with <pkg>` | Add an ephemeral dependency; repeat to add more | `--with chalk` |
| `-e, --eval` | `--eval <code>` | Run inline code instead of a file | `-e "console.log('hi')"` |
| `--eval-runtime` | — | Runtime for inline code; defaults to `tsx` | `--eval-runtime node` |
| `--tsx-args` | — | Forward flags to `tsx`; repeatable | `--tsx-args "--tsconfig=tsconfig.json"` |
| `--node-args` | — | Forward flags to Node; repeatable | `--node-args "--trace-warnings"` |
| `--npm-args` | — | Forward flags to `npm install`; repeatable | `--npm-args "--no-fund --no-audit"` |
| `-d, --debug` | — | Print internal execution details | `--debug` |
| `--node` | — | Select Node: exact version, major version, or `system`, `latest`, or `lts` | `--node 26.15.0` |
| `<script>` | — | Run a script and pass it arguments | `app.ts` |
| `-- [args...]` | — | Separate inline-eval arguments from runner options | `-- -h --name=X` |

## Cache Management

```bash
ntsx cache stats          # Show workspaces + size
ntsx cache dir            # Print absolute cache path
ntsx cache clean          # Ask for confirmation, then remove
ntsx cache clean --force  # Nukes it mercilessly
ntsx cache prune          # Clean up orphaned cache items
```

Cache location:
- **Windows**: `%USERPROFILE%\.cache\ntsx`
- **Linux/macOS**: `~/.cache/ntsx`

From the second run on it's **instant** (the cache already has the deps).

## Script Metadata (JSDoc @ntsx)

Scripts can declare dependencies, a Node version, and a runtime in a JSDoc header marked with `@ntsx`:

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

## 🌍 Windows & Linux/macOS Examples

### Windows PowerShell: Run with environment variables

```powershell
$env:NAME="paco"
ntsx run -e "console.log(process.env?.NAME)"
```

### Linux/macOS: Run with environment variables

```bash
export NAME=paco
ntsx run -e "console.log(process.env?.NAME)"
```

### Windows: Full example with axios

```powershell
ntsx run --with axios -e "const axios = require('axios'); axios.get('https://api.github.com').then(r => console.log(r.data.status))"
```

### Linux/macOS: Full example with axios

```bash
ntsx run --with axios -e "const axios = require('axios'); axios.get('https://api.github.com').then(r => console.log(r.data.status))"
```

## How it works (internal)

```
ntsx run --with chalk -e "..."
        │
        ▼
┌─ 1. hash the workspace + deps ────────────────┐
│   ~/.cache/ntsx/<workspaceHash>/<depsHash>/  │
├─ 2. already installed? ──► yes → skip npm i ─┤
│   no → package.json + npm install (isolated) │
├─ 3. stash YOUR node_modules (temporary `.bak`)│
│   and symlink the ephemeral deps in place   │
├─ 4. run: .ts→tsx · .js→node · eval→tsx ──────┤
│   (or `--eval-runtime node` for plain node) │
└─ 5. ALWAYS restore YOUR node_modules! ────────┘
```

**Guaranteed integrity**: your real `node_modules` is stashed as `.ntsx-<ts>.bak`, the cache is symlinked in, and when the run ends (signals included) it is restored. It is never destroyed.

> From the second run on it's **instant** (the cache already has the deps).

## 📁 Repository Structure

```
ntsx/
├── skills/
│   └── ntsx/
│       └── SKILL.md          ← This file
│           └── Minimal frontmatter + usage instructions
├── rust/
│   ├── src/                  ← Rust source code
│   │   └── main.rs           ← Entry point
│   └── Cargo.toml            ← Version source of truth (0.1.10)
├── install.sh                ← Linux installer (glibc/musl, x86_64/aarch64)
├── install.ps1               ← Windows installer (x86_64/aarch64)
└── README.md                 ← Full documentation
```

## 🤖 How Agents Use This Skill

When an agent sees `<skill>ntsx</skill>`, it knows to:

1. **Locate the binary** - Uses the `ntsx` binary installed by `install.sh`/`install.ps1` (Rust compiled, v0.1.10)
2. **Execute runner commands** - `ntsx run --with <deps>` or `ntsx run -e "<code>"`
3. **Handle platform differences** - Automatically detects Windows vs Linux/macOS
4. **Manage cache** - Uses `~/.cache/ntsx/` for dependency caching
5. **Restore environment** - Always restores original `node_modules` after execution
6. **Pass arguments** - Understands `--`, `-e`, `--with`, `--node` flags

### Agent invocation examples:

```xml
<skill>ntsx</skill>
run --with chalk -e "import c from 'chalk'; console.log(c.green('hello'))"
```

```xml
<skill>ntsx</skill>
run --with axios --with jsdom examples/scrape.ts https://example.com
```

```xml
<skill>ntsx</skill>
-e "console.log(process.version)" --eval-runtime node
```

## 📊 Skill Lifecycle

| Step | Action |
|------|--------|
| **Install** | `npx skills add itskreisler/ntsx --skill ntsx` |
| **Available** | Appears in all compatible agents (OpenCode, Claude, Codex, etc.) |
| **Invoke** | Agent uses `<skill>ntsx</skill>` + appropriate flags |
| **Execute** | Runs ntsx binary with deps isolated in cache |
| **Restore** | Original `node_modules` restored after completion |
| **Reuse** | Cache persists for instant subsequent runs |

## 📦 Version Information

- **Version**: `0.1.10` (defined in `rust/Cargo.toml`)
- **Binary**: Compiled Rust release, cross-platform (Linux glibc/musl x86_64/aarch64, Windows x86_64/aarch64)
- **Release workflow**: Pushed via Git tag `v0.1.10` → GitHub Actions builds and publishes
- **Installers**: `install.sh` (Linux) and `install.ps1` (Windows) download the matching binary from GitHub Releases and verify `SHA256SUMS`

## 🛠️ Development (if modifying skill)

To update this skill from the repository:

```bash
cargo test --manifest-path rust/Cargo.toml
bash rust/build.sh
```

Changes to `SKILL.md` are auto-detected by skills.sh CLI on next install.

---

*Generated for GitHub repository: itskreisler/ntsx*
*Skill installed via: `npx skills add itskreisler/ntsx --skill ntsx`*