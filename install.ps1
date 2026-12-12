<#
.SYNOPSIS
  Installs the standalone ntsx binary on Windows 10/11 from GitHub Releases.

.DESCRIPTION
  Downloads ntsx-windows-x86_64.exe or ntsx-windows-aarch64.exe depending on
  the OS architecture, verifies it against the release SHA256SUMS file, and
  installs it to %USERPROFILE%\.local\bin.

  If that directory is missing from both the system and the user PATH, the
  installer adds it to the user PATH (no administrator rights required).

.EXAMPLE
  irm https://raw.githubusercontent.com/itskreisler/ntsx/master/install.ps1 | iex

.EXAMPLE
  .\install.ps1 -Version v0.1.10

.EXAMPLE
  .\install.ps1 -NoModifyPath
#>
param(
    [string]$Version = 'latest',
    [string]$Repo = 'itskreisler/ntsx',
    [switch]$NoModifyPath
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Write-Info {
    param([string]$Message)
    Write-Host "install.ps1: $Message"
}

function Get-WindowsArch {
    $arch = $null

    # The registry value describes the OS, not the current process, so it still
    # returns ARM64 when an x64 PowerShell runs under emulation on ARM64 Windows.
    try {
        $key = Get-Item -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment' -ErrorAction Stop
        $arch = [string]$key.GetValue('PROCESSOR_ARCHITECTURE', '', 'DoNotExpandEnvironmentNames')
    }
    catch {
        # Fall through to the environment variables below.
    }

    if ([string]::IsNullOrWhiteSpace($arch)) { $arch = $env:PROCESSOR_ARCHITEW6432 }
    if ([string]::IsNullOrWhiteSpace($arch)) { $arch = $env:PROCESSOR_ARCHITECTURE }
    if ([string]::IsNullOrWhiteSpace($arch)) {
        try {
            $assembly = [System.Reflection.Assembly]::LoadWithPartialName('System.Runtime.InteropServices.RuntimeInformation')
            $type = $assembly.GetType('System.Runtime.InteropServices.RuntimeInformation')
            $property = $type.GetProperty('OSArchitecture')
            $arch = [string]$property.GetValue($null)
        }
        catch {
            # Keep $arch empty; the error below explains what is missing.
        }
    }

    if ([string]::IsNullOrWhiteSpace($arch)) {
        throw 'Could not determine the Windows architecture.'
    }

    switch ($arch.ToUpperInvariant()) {
        'AMD64' { return 'x86_64' }
        'X64' { return 'x86_64' }
        'ARM64' { return 'aarch64' }
        default {
            throw "Unsupported architecture: '$arch' (supported: x86_64, aarch64)."
        }
    }
}

function Save-Download {
    param(
        [string]$Uri,
        [string]$OutFile
    )

    $lastError = $null
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        try {
            Invoke-WebRequest -Uri $Uri -OutFile $OutFile -UseBasicParsing -TimeoutSec 60 -ErrorAction Stop
            return
        }
        catch {
            $lastError = $_
            if ($attempt -lt 3) { Start-Sleep -Seconds 2 }
        }
    }

    # Some Windows PowerShell 5.1 / .NET combinations fail inside
    # Invoke-WebRequest even though the .NET WebClient works with the same proxy.
    if (Test-Path -LiteralPath $OutFile) {
        Remove-Item -LiteralPath $OutFile -Force -ErrorAction SilentlyContinue
    }
    try {
        $client = New-Object System.Net.WebClient
        try {
            $client.DownloadFile($Uri, $OutFile)
        }
        finally {
            $client.Dispose()
        }
        return
    }
    catch {
        $message = if ($null -ne $lastError) {
            $lastError.Exception.GetBaseException().Message
        }
        else {
            $_.Exception.GetBaseException().Message
        }
        throw "Failed to download $Uri : $message"
    }
}

function Get-ExpectedHash {
    param(
        [string]$SumsPath,
        [string]$Asset
    )

    foreach ($line in Get-Content -LiteralPath $SumsPath -ErrorAction Stop) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(\S+)\s*$') {
            if ($matches[2] -ieq $Asset) {
                return $matches[1].ToLowerInvariant()
            }
        }
    }
    throw "$Asset is not listed in SHA256SUMS."
}

function Test-PathEntry {
    param(
        [string]$PathValue,
        [string]$Entry
    )

    if ([string]::IsNullOrWhiteSpace($PathValue)) { return $false }
    $wanted = [Environment]::ExpandEnvironmentVariables($Entry).TrimEnd('\')
    foreach ($raw in $PathValue.Split([char]';')) {
        if ([string]::IsNullOrWhiteSpace($raw)) { continue }
        $expanded = [Environment]::ExpandEnvironmentVariables($raw.Trim()).TrimEnd('\')
        if ($expanded -ieq $wanted) { return $true }
    }
    return $false
}

# Windows 10/11 ship PowerShell 5.1. PowerShell 7 also works.
$psVersion = $PSVersionTable.PSVersion
if ($psVersion.Major -lt 5 -or ($psVersion.Major -eq 5 -and $psVersion.Minor -lt 1)) {
    throw "PowerShell 5.1 or newer is required (detected $psVersion)."
}

if ($env:OS -ne 'Windows_NT') {
    throw 'This installer only supports Windows 10 and Windows 11; use install.sh on Linux.'
}

# Build 17763 is Windows 10 version 1809, the oldest currently supported release.
$windowsBuild = [Environment]::OSVersion.Version.Build
if ($windowsBuild -lt 17763) {
    throw "Windows 10 version 1809 (build 17763) or newer is required (detected build $windowsBuild)."
}

# Only enforce the execution policy when the script is run from a file. The
# documented `irm ... | iex` flow is not affected by the execution policy.
if ($PSCommandPath) {
    $allowedPolicies = @('Unrestricted', 'RemoteSigned', 'Bypass')
    $policy = (Get-ExecutionPolicy).ToString()
    if ($allowedPolicies -notcontains $policy) {
        throw "PowerShell execution policy '$policy' blocks this installer. Run: Set-ExecutionPolicy RemoteSigned -Scope CurrentUser"
    }
}

try {
    $protocol = [Net.ServicePointManager]::SecurityProtocol
    [Net.ServicePointManager]::SecurityProtocol = $protocol -bor [Net.SecurityProtocolType]::Tls12
}
catch {
    throw 'TLS 1.2 support is required. Install .NET Framework 4.5 or newer and retry.'
}

if ([string]::IsNullOrWhiteSpace($Repo) -or $Repo -notmatch '^[^/]+/[^/]+$') {
    throw "Repo must look like owner/repo: $Repo"
}

if ([string]::IsNullOrWhiteSpace($Version) -or $Version -eq 'latest' -or $Version -eq 'dev') {
    if (-not [string]::IsNullOrWhiteSpace($env:NTSX_VERSION)) {
        $Version = $env:NTSX_VERSION
    }
}

$arch = Get-WindowsArch
$asset = "ntsx-windows-$arch.exe"

if ([string]::IsNullOrWhiteSpace($Version) -or $Version -eq 'latest' -or $Version -eq 'dev') {
    $baseUrl = "https://github.com/$Repo/releases/latest/download"
}
else {
    $tag = if ($Version.StartsWith('v')) { $Version } else { "v$Version" }
    $baseUrl = "https://github.com/$Repo/releases/download/$tag"
}

$homeDir = if (-not [string]::IsNullOrWhiteSpace($env:USERPROFILE)) {
    $env:USERPROFILE
}
else {
    $HOME
}
if ([string]::IsNullOrWhiteSpace($homeDir)) {
    throw 'USERPROFILE is not set; cannot determine where to install ntsx.'
}

$installDir = Join-Path $homeDir '.local\bin'
$installPath = Join-Path $installDir 'ntsx.exe'
$tempDir = Join-Path ([IO.Path]::GetTempPath()) ('ntsx-install-' + [Guid]::NewGuid().ToString('N'))

try {
    New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
    $sumsPath = Join-Path $tempDir 'SHA256SUMS'
    $binaryPath = Join-Path $tempDir 'ntsx.exe'

    Write-Info "downloading $baseUrl/SHA256SUMS"
    Save-Download -Uri "$baseUrl/SHA256SUMS" -OutFile $sumsPath

    Write-Info "downloading $baseUrl/$asset"
    Save-Download -Uri "$baseUrl/$asset" -OutFile $binaryPath

    if (-not (Test-Path -LiteralPath $binaryPath) -or (Get-Item -LiteralPath $binaryPath).Length -eq 0) {
        throw "Downloaded file is empty: $asset"
    }

    $expected = Get-ExpectedHash -SumsPath $sumsPath -Asset $asset
    $actual = (Get-FileHash -LiteralPath $binaryPath -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "SHA256 mismatch for $asset (expected $expected, got $actual)."
    }
    Write-Info "verified SHA256 for $asset"

    New-Item -ItemType Directory -Path $installDir -Force | Out-Null

    try {
        Move-Item -LiteralPath $binaryPath -Destination $installPath -Force -ErrorAction Stop
    }
    catch {
        throw "Could not write $installPath (close any running ntsx.exe and retry): $($_.Exception.GetBaseException().Message)"
    }

    try {
        Unblock-File -LiteralPath $installPath -ErrorAction Stop
    }
    catch {
        # Not fatal: the downloaded file is still executable.
    }

    $userKeyPath = 'registry::HKEY_CURRENT_USER\Environment'
    $userPath = ''
    try {
        $userKey = Get-Item -LiteralPath $userKeyPath -ErrorAction Stop
        $userPath = [string]$userKey.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    }
    catch {
        $userPath = [string][Environment]::GetEnvironmentVariable('Path', 'User')
    }
    $machinePath = [string][Environment]::GetEnvironmentVariable('Path', 'Machine')

    $inMachinePath = Test-PathEntry -PathValue $machinePath -Entry $installDir
    $inUserPath = Test-PathEntry -PathValue $userPath -Entry $installDir

    if ($inMachinePath) {
        Write-Info "$installDir is already in the system PATH"
    }
    elseif ($inUserPath) {
        Write-Info "$installDir is already in the user PATH"
    }
    elseif ($NoModifyPath) {
        Write-Info "skipping PATH update; add $installDir to PATH manually"
    }
    else {
        if (-not (Test-Path -LiteralPath $userKeyPath)) {
            New-Item -Path $userKeyPath -Force | Out-Null
        }

        $entries = @()
        if (-not [string]::IsNullOrWhiteSpace($userPath)) {
            $entries = @($userPath.Split([char]';') | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
        }
        $newUserPath = (@($installDir) + $entries) -join ';'

        # ExpandString preserves REG_EXPAND_SZ entries such as %USERPROFILE%.
        Set-ItemProperty -LiteralPath $userKeyPath -Name 'Path' -Value $newUserPath -Type ExpandString -ErrorAction Stop

        # Ask Explorer and new processes to reload the environment. These dummy
        # variables are created and removed immediately; the user PATH is kept.
        $dummy = 'ntsx-installer-' + [Guid]::NewGuid().ToString('N')
        [Environment]::SetEnvironmentVariable($dummy, '1', 'User')
        [Environment]::SetEnvironmentVariable($dummy, $null, 'User')

        Write-Info "added $installDir to the user PATH"
        Write-Info 'open a new terminal (or restart your editor) to use ntsx'
    }

    if (-not (Test-PathEntry -PathValue $env:Path -Entry $installDir)) {
        $env:Path = $installDir + ';' + $env:Path
    }

    if ($env:GITHUB_PATH) {
        Add-Content -LiteralPath $env:GITHUB_PATH -Value $installDir -ErrorAction SilentlyContinue
    }

    $installedVersion = & $installPath --version
    if ($LASTEXITCODE -ne 0) {
        throw "The installed binary did not respond to --version (exit code $LASTEXITCODE)."
    }

    Write-Info "installed $installedVersion -> $installPath (windows-$arch)"
}
catch {
    Write-Host "install.ps1: error: $($_.Exception.GetBaseException().Message)" -ForegroundColor Red
    # Prefer `throw` over `exit` so `irm ... | iex` does not close the caller's shell.
    throw
}
finally {
    if (Test-Path -LiteralPath $tempDir) {
        Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
