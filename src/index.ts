#!/usr/bin/env node

import { spawnSync } from 'node:child_process'
import { constants } from 'node:fs'
import { access, chmod, mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { readFileSync } from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { Command } from 'commander'

const packageJson = JSON.parse(
  readFileSync(fileURLToPath(new URL('../package.json', import.meta.url)), 'utf8'),
) as { version: string }

export function releaseAsset(platform: string, arch: string): string {
  const platforms: Record<string, string> = {
    linux: 'linux',
    win32: 'windows',
  }
  const architectures: Record<string, string> = {
    x64: 'x86_64',
    arm64: 'aarch64',
  }
  const targetPlatform = platforms[platform]
  const targetArch = architectures[arch]

  if (!targetPlatform || !targetArch) {
    throw new Error(`Unsupported platform or architecture: ${platform}/${arch}. Supported: Linux and Windows x64/arm64.`)
  }

  return `ntsx-${targetPlatform}-${targetArch}${platform === 'win32' ? '.exe' : ''}`
}

function errorCode(error: unknown): string | undefined {
  if (typeof error !== 'object' || error === null || !('code' in error)) return undefined
  return typeof error.code === 'string' ? error.code : undefined
}

function userHome(): string {
  return process.platform === 'win32'
    ? process.env.USERPROFILE ?? os.homedir()
    : os.homedir()
}

function localBinDirectory(): string {
  return path.join(userHome(), '.local', 'bin')
}

async function configureLinuxPath(directory: string): Promise<void> {
  if ((process.env.PATH ?? '').split(path.delimiter).includes(directory)) return

  const profile = path.join(os.homedir(), '.profile')
  let contents = ''
  try {
    contents = await readFile(profile, 'utf8')
  } catch (error) {
    if (errorCode(error) !== 'ENOENT') throw error
  }

  if (!contents.includes('.local/bin')) {
    await writeFile(profile, `${contents}\n# Added by ntsx\nexport PATH="$HOME/.local/bin:$PATH"\n`)
  }
}

function configureWindowsPath(directory: string): void {
  const quote = (value: string): string => `'${value.replaceAll("'", "''")}'`
  const script = [
    `$bin = ${quote(directory)}`,
    "$current = [Environment]::GetEnvironmentVariable('Path', 'User')",
    "$parts = @($current -split ';' | Where-Object { $_ -ne '' })",
    "$found = $parts | Where-Object { [String]::Equals($_.TrimEnd('\\'), $bin.TrimEnd('\\'), [StringComparison]::OrdinalIgnoreCase) }",
    "if (-not $found) { [Environment]::SetEnvironmentVariable('Path', (@($parts) + $bin) -join ';', 'User') }",
  ].join('; ')
  const result = spawnSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], {
    stdio: 'inherit',
  })

  if (result.error || result.status !== 0) {
    throw new Error(`Could not add ${directory} to the Windows user PATH: ${result.error?.message ?? 'PowerShell failed'}`)
  }
}

async function installDirectory(localBin: boolean): Promise<string> {
  if (process.platform === 'win32') {
    const directory = localBinDirectory()
    await mkdir(directory, { recursive: true })
    configureWindowsPath(directory)
    return directory
  }

  if (process.platform !== 'linux') {
    throw new Error(`Unsupported operating system: ${process.platform}. Releases support Linux and Windows.`)
  }

  if (!localBin) {
    try {
      await access('/usr/bin', constants.W_OK)
      return '/usr/bin'
    } catch (error) {
      if (!['EACCES', 'EPERM', 'EROFS'].includes(errorCode(error) ?? '')) throw error
    }
  }

  const directory = localBinDirectory()
  await mkdir(directory, { recursive: true })
  await configureLinuxPath(directory)
  return directory
}

async function downloadBinary(asset: string): Promise<Buffer> {
  const tag = `v${packageJson.version}`
  const url = `https://github.com/itskreisler/ntsx/releases/download/${tag}/${asset}`
  const response = await fetch(url)
  if (!response.ok) {
    throw new Error(`Release download failed (${response.status} ${response.statusText}): ${url}`)
  }

  const contents = Buffer.from(await response.arrayBuffer())
  if (contents.length === 0) throw new Error(`Release asset was empty: ${url}`)
  return contents
}

async function replaceFile(source: string, destination: string): Promise<void> {
  try {
    await rename(source, destination)
  } catch (error) {
    if (process.platform !== 'win32' || !['EEXIST', 'EPERM'].includes(errorCode(error) ?? '')) throw error
    await rm(destination, { force: true })
    await rename(source, destination)
  }
}

async function installBinary(localBin: boolean): Promise<void> {
  const asset = releaseAsset(process.platform, process.arch)
  const contents = await downloadBinary(asset)
  const directory = await installDirectory(localBin)
  const executable = path.join(directory, process.platform === 'win32' ? 'ntsx.exe' : 'ntsx')
  const temporary = `${executable}.${process.pid}.tmp`

  await writeFile(temporary, contents, { mode: 0o755 })
  if (process.platform !== 'win32') await chmod(temporary, 0o755)
  await replaceFile(temporary, executable)

  console.log(`Installed ntsx ${packageJson.version} (${asset}) to ${executable}`)
  if (process.platform === 'win32') {
    console.log('Open a new terminal for the updated user PATH to take effect.')
  } else if (directory === localBinDirectory()) {
    console.log('Open a new terminal or reload ~/.profile to use ntsx.')
  }
}

const program = new Command()
program
  .name('ntsx')
  .description('Install the ntsx native binary validated by GitHub Actions')
  .version(packageJson.version)
  .option('--install', 'download and install the matching ntsx release binary')
  .option('--local-bin', 'install under ~/.local/bin on Linux; Windows always uses the user-local bin directory')
  .addHelpText(
    'after',
    `
Examples:
  npx -y @kreisler/ntsx --install
  npx -y @kreisler/ntsx --install --local-bin
`,
  )
  .parse(process.argv)

const options = program.opts<{ install?: boolean; localBin?: boolean }>()

if (options.localBin && !options.install) {
  program.error('--local-bin requires --install')
}

if (options.install) {
  try {
    await installBinary(options.localBin ?? false)
  } catch (error) {
    console.error(`ntsx installer: ${error instanceof Error ? error.message : String(error)}`)
    process.exitCode = 1
  }
} else if (process.argv.length <= 2) {
  program.help()
} else {
  program.error('Use --install to download and install the native ntsx binary.')
}
