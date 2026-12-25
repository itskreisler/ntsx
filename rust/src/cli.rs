use clap::{Args, Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "ntsx",
    about = "Run Node/TS scripts with ephemeral dependencies (uv-style --with)",
    version,
    after_help = "\
Examples:
  ntsx run --with axios --with jsdom app.ts
  ntsx run --with @kreisler/js-google-translate-free@^5 app.js -- --to=es --text=\"Hello World\"
  # .env file
  USER_ID=12345 
  ntsx run --tsx-args \"--env-file=.env\" -e \"import { loadEnvFile } from 'node:process';loadEnvFile();console.log(process.env.USER_ID);\"
  ntsx run --tsx-args \"--env-file=.env\" --tsx-args \"--tsconfig=./path/to/tsconfig.custom.json\" ./file.ts
  ntsx run --node-args \"--env-file=.env\" -e \"import { loadEnvFile } from 'node:process';loadEnvFile();console.log(process.env.USER_ID);\"
  # Bun runtime
  ntsx run --er bun -e \"console.log(Bun.version)\"
  ntsx run --bun 1.2.3 --with zod app.ts
  ntsx run --er bun --bun-args \"check\" app.ts

Dependencies are installed to ~/.cache/ntsx and linked via a node_modules symlink.
"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Run a script or inline code with ephemeral dependencies
    Run(RunArgs),

    /// Generate a <script>.lock lockfile for a script and its dependencies
    Lock(LockArgs),

    /// Run ephemeral developer tools
    Tool(ToolArgs),

    /// Manage the ntsx dependency cache
    Cache(CacheArgs),
}

#[derive(Args, Debug)]
pub struct LockArgs {
    /// Ephemeral dependency specifier.
    #[arg(short = 'w', long = "with")]
    pub with: Vec<String>,

    /// Pin Node version.
    #[arg(long)]
    pub node: Option<String>,

    /// Pin Bun version (downloads if missing). Implies Bun runtime for lock resolution.
    #[arg(long, num_args = 0..=1, default_missing_value = "latest", value_name = "VERSION")]
    pub bun: Option<String>,

    /// Runtime used to resolve/record lock metadata. Alias: --er
    #[arg(long = "eval-runtime", visible_alias = "er", value_parser = ["tsx", "node", "bun"], default_value = "tsx")]
    pub eval_runtime: String,

    /// Flags forwarded to bun install when --er bun/--bun is used.
    #[arg(long = "bun-args", allow_hyphen_values = true)]
    pub bun_args: Vec<String>,

    /// Flags forwarded to npm install when Node runtime is used.
    #[arg(long = "npm-args", allow_hyphen_values = true)]
    pub npm_args: Vec<String>,

    /// Script file path.
    pub script: String,
}

#[derive(Args, Debug)]
pub struct ToolArgs {
    #[command(subcommand)]
    pub command: Option<ToolCommand>,

    /// Pin Node version.
    #[arg(long)]
    pub node: Option<String>,

    /// Default tool name
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub tool_args: Vec<String>,
}

#[derive(Subcommand, Debug)]
pub enum ToolCommand {
    /// Run a developer tool ephemerally
    Run {
        /// Pin Node version.
        #[arg(long)]
        node: Option<String>,
        /// Tool package name
        tool: String,
        /// Arguments passed to tool
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

#[derive(Args, Debug)]
pub struct RunArgs {
    /// Ephemeral dependency.
    #[arg(short = 'w', long = "with")]
    pub with: Vec<String>,

    /// Evaluate inline code.
    #[arg(short = 'e', long = "eval")]
    pub eval: Option<String>,

    /// Runtime for inline eval / script execution. Alias: --er
    #[arg(
        long = "eval-runtime",
        visible_alias = "er",
        value_parser = ["tsx", "node", "bun"],
        default_value = "tsx"
    )]
    pub eval_runtime: String,

    /// Pin Bun version (downloads if missing). Implies Bun runtime.
    /// Examples: --bun, --bun 1.2.3, --bun=latest
    #[arg(long, num_args = 0..=1, default_missing_value = "latest", value_name = "VERSION")]
    pub bun: Option<String>,

    /// Flags forwarded to tsx.
    #[arg(long = "tsx-args", allow_hyphen_values = true)]
    pub tsx_args: Vec<String>,

    /// Flags forwarded to node.
    #[arg(long = "node-args", allow_hyphen_values = true)]
    pub node_args: Vec<String>,

    /// Flags forwarded to npm.
    #[arg(long = "npm-args", allow_hyphen_values = true)]
    pub npm_args: Vec<String>,

    /// Flags forwarded to bun (install/run). Repeatable.
    /// Also useful for Bun subcommands: --bun-args "check" / "lint" / "fmt"
    #[arg(long = "bun-args", allow_hyphen_values = true)]
    pub bun_args: Vec<String>,

    /// Show internal steps.
    #[arg(short = 'd', long)]
    pub debug: bool,

    /// Pin Node version.
    #[arg(long)]
    pub node: Option<String>,

    /// Script path.
    pub script: Option<String>,

    /// Arguments passed to the script.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub script_args: Vec<String>,
}

#[derive(Args, Debug)]
pub struct CacheArgs {
    #[command(subcommand)]
    pub command: CacheCommand,
}

#[derive(Subcommand, Debug)]
pub enum CacheCommand {
    /// Delete the entire ntsx cache.
    Clean {
        /// Skip confirmation prompt.
        #[arg(short = 'f', long)]
        force: bool,
    },

    /// Print the absolute path to the cache directory.
    Dir,

    /// Prune unused cache items.
    Prune,

    /// Show cache size and workspace count.
    Stats,
}
