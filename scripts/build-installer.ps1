<#
.SYNOPSIS
  Builds the Windows installer: dist-installer\RoALT-Setup-<version>.exe.

.PARAMETER Dev
  Also copies it to Downloads as RoALT-Setup-<version>-dev-<yyyyMMdd-HHmm>.exe, symbols in
  installers\. Never offers a RoALT update.

.PARAMETER Onboarding
  As -Dev, named -onboarding-, and the first-run setup replays on every start. Never published.
  (This was -Qa before the QA channel.)

.PARAMETER Qa
  A build for the QA channel: version <Base>-qa.<N>, signed with the QA key (scripts\qa-key.ps1) as
  dist-installer\RoALT-Setup-<Base>-qa.<N>.exe and .exe.sig, symbols in installers\. N follows the
  QA build on the server. Compiled with the quick "qa" Cargo profile. Publish it with
  scripts\publish-qa.ps1, or build and publish in one go with scripts\push-qa.ps1. Refused in CI.

.PARAMETER Full
  With -Qa: compile it exactly like a release. Slow; for speed comparisons and the last QA round.

.PARAMETER Base
  With -Qa: the version the QA build leads up to. Default: the minor after src-tauri\tauri.conf.json's.
#>
param([switch]$Dev, [switch]$Onboarding, [switch]$Qa, [switch]$Full, [string]$Base)
$indev = $Dev -or $Onboarding

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. "$PSScriptRoot\qa-common.ps1"

function Stop-Build([string]$What, [string]$Fix) {
    Write-Host "build-installer: $What" -ForegroundColor Red
    Write-Host "fix: $Fix"
    exit 1
}

function Invoke-Native([string]$Exe, [string[]]$Arguments, [string]$Fix) {
    $ErrorActionPreference = 'Continue'
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) {
        Stop-Build "$Exe $($Arguments -join ' ') failed (exit $LASTEXITCODE)" $Fix
    }
}

if (@($Dev, $Onboarding, $Qa | Where-Object { $_ }).Count -gt 1) { Stop-Build '-Dev, -Onboarding and -Qa are separate builds' 'pass one of them' }
if ($Base -and -not $Qa) { Stop-Build '-Base only goes with -Qa' 'add -Qa, or drop -Base' }
if ($Full -and -not $Qa) { Stop-Build '-Full only goes with -Qa' 'add -Qa: every other build is already full' }
if ($Qa -and $env:CI) { Stop-Build 'QA builds are never made in CI: the repo is public and QA code must not leave this PC' 'run it locally' }

$version = (Get-Content -Raw "$root\src-tauri\tauri.conf.json" | ConvertFrom-Json).version
$npmVersion = (Get-Content -Raw "$root\package.json" | ConvertFrom-Json).version
$cargoVersion = [regex]::Match((Get-Content -Raw "$root\src-tauri\Cargo.toml"), '(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"').Groups[1].Value
if (-not $version) { Stop-Build 'src-tauri\tauri.conf.json has no version' 'add "version": "x.y.z" to it' }
if ($npmVersion -ne $version -or $cargoVersion -ne $version) {
    Stop-Build "versions differ: src-tauri\tauri.conf.json $version, package.json $npmVersion, src-tauri\Cargo.toml $cargoVersion" 'set all three to the same version'
}

if ($Qa) {
    if (-not (Test-Path $QaKeyPath)) { Stop-Build "the QA key is missing ($QaKeyPath)" 'run scripts\qa-key.ps1 once on this PC' }
    $qaPublic = Get-QaPublicKey $root
    if (-not $qaPublic) { Stop-Build 'no QA public key: QA_PUBLIC_KEY is not in src-tauri\src\self_update.rs and the .pub file is gone' 'put the key scripts\qa-key.ps1 printed into QA_PUBLIC_KEY' }
    if (-not $Base) {
        $repo = [version]$version
        $Base = "$($repo.Major).$($repo.Minor + 1).0"
    }
    if ($Base -notmatch '^\d{1,9}\.\d{1,9}\.\d{1,9}$') { Stop-Build "-Base $Base is not x.y.z" 'pass -Base like 1.8.0' }
    try {
        $stable = (gh api repos/inspectsoftware/RoALT/releases/latest --jq .tag_name) -replace '^v', ''
        if ($LASTEXITCODE -ne 0) { throw "gh failed (exit $LASTEXITCODE)" }
    } catch {
        Stop-Build "the latest stable release couldn't be read from GitHub: $($_.Exception.Message)" 'check the connection and gh auth status, then run this again'
    }
    if ([version]$Base -le [version]$stable) { Stop-Build "QA base $Base is not ahead of stable ${stable}: testers would never be offered it" "pass -Base above $stable" }
    try {
        $published = (Get-QaLatest $root).version
    } catch {
        Stop-Build $_.Exception.Message "cd server\qa-gate; npx $QaWrangler login (and create the roalt-qa bucket, see its README)"
    }
    $n = if ((Get-QaOrder $published) -and (Get-QaOrder $published).Base -eq [version]$Base) { (Get-QaOrder $published).N + 1 } else { 1 }
    $version = "$Base-qa.$n"
    if ($published -and -not (Test-QaNewer $version $published)) { Stop-Build "$version would not be newer than the published QA build $published" "pass -Base above $((Get-QaOrder $published).Base)" }
}

$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { Stop-Build 'Inno Setup 6.6 or newer (ISCC.exe) was not found' 'install it from https://jrsoftware.org/isdl.php (or: winget install JRSoftware.InnoSetup), then run this again' }

# SQLCipher builds OpenSSL from source, which needs a native Perl: Git's MSYS Perl fails for MSVC.
$pathPerl = Get-Command perl.exe -All -ErrorAction SilentlyContinue | Where-Object { $_.Source -match 'strawberry' } | Select-Object -First 1
$perl = @("C:\Strawberry\perl\bin", "$env:ProgramFiles\Strawberry\perl\bin", $(if ($pathPerl) { Split-Path $pathPerl.Source })) |
    Where-Object { $_ -and (Test-Path "$_\perl.exe") } | Select-Object -First 1
if (-not $perl) { Stop-Build 'Strawberry Perl was not found (OpenSSL, for the encrypted database, needs it to build)' 'winget install StrawberryPerl.StrawberryPerl, then run this again' }
$env:PATH = "$perl;$env:PATH"

$symbols = $indev -or $Qa
Write-Host "Building RoALT $version ($(if ($Qa -and -not $Full) { 'quick' } else { 'release' })$(if ($Onboarding) { ', onboarding replay' } elseif ($Qa) { ', QA' }))"
$env:ROALT_DEV = if ($indev) { '1' } else { $null }
$env:ROALT_QA = if ($Qa) { '1' } else { $null }
$env:VITE_ROALT_QA = if ($Qa) { '1' } else { $null }
$env:VITE_ROALT_ONBOARDING = if ($Onboarding) { '1' } else { $null }
# LTO internalizes functions: only debug info in the PDB names them in a watchdog stack.
$env:CARGO_PROFILE_RELEASE_STRIP = if ($symbols) { 'none' } else { $null }
$env:CARGO_PROFILE_RELEASE_DEBUG = if ($symbols) { 'line-tables-only' } else { $null }
$env:ROALT_QA_VERSION = if ($Qa) { $version } else { $null }
$cargoProfile = if ($Qa -and -not $Full) { 'qa' } else { 'release' }
$tauriArgs = @('run', 'tauri', 'build', '--', '--no-bundle')
$config = Join-Path ([IO.Path]::GetTempPath()) "roalt-qa-config-$PID.json"
Push-Location $root
try {
    if ($Qa) {
        [IO.File]::WriteAllText($config, (@{ version = $version } | ConvertTo-Json -Compress))
        $tauriArgs += @('--config', $config)
    }
    $cargoArgs = @('--', '--locked')
    if ($cargoProfile -ne 'release') { $cargoArgs += @('--profile', $cargoProfile) }
    if (-not (Test-Path node_modules)) {
        Invoke-Native npm.cmd @('ci') 'check your network connection; if npm says package-lock.json is out of sync, run npm install. Then run this again'
    }
    Invoke-Native npm.cmd ($tauriArgs + $cargoArgs) 'fix the build error above, then run this again'
} finally {
    Remove-Item $config -ErrorAction SilentlyContinue
    Pop-Location
}

$meta = & cargo metadata --no-deps --format-version 1 --manifest-path "$root\src-tauri\Cargo.toml" | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { Stop-Build 'cargo metadata failed' 'run it yourself to see why' }
$exe = Join-Path $meta.target_directory "$cargoProfile\roalt.exe"

Write-Host 'Compiling the installer'
$isccArgs = @('/Q', "/DAppVersion=$version", "/DAppNumVersion=$($version -replace '[-+].*$','')", "/DAppExe=$exe", "$root\installer\RoALT.iss")
# Antivirus scanning the fresh setup.exe can make ISCC's resource update fail once (error 110).
foreach ($try in 1..2) {
    $ErrorActionPreference = 'Continue'
    & $iscc @isccArgs
    $ErrorActionPreference = 'Stop'
    if ($LASTEXITCODE -eq 0) { break }
    Start-Sleep -Seconds 3
}
if ($LASTEXITCODE -ne 0) { Stop-Build "ISCC failed (exit $LASTEXITCODE)" 'fix the error ISCC names above, then run this again' }

$setup = Get-Item "$root\dist-installer\RoALT-Setup-$version.exe"
if ($Qa) {
    $env:ROALT_QA_KEY = Read-QaKey $QaKeyPath
    try {
        Invoke-Native node @("$root\scripts\qa-sign.mjs", $setup.FullName, $qaPublic) 'fix the error above, then run this again'
    } finally {
        Remove-Item Env:ROALT_QA_KEY -ErrorAction SilentlyContinue
    }
}
if ($symbols) {
    $name = if ($Qa) { "RoALT-Setup-$version" } else { "RoALT-Setup-$version-$(if ($Onboarding) { 'onboarding' } else { 'dev' })-$(Get-Date -Format 'yyyyMMdd-HHmm')" }
    if ($indev) {
        # shell:Downloads follows a moved Downloads folder.
        $downloads = (New-Object -ComObject Shell.Application).NameSpace('shell:Downloads').Self.Path
        $setup = Copy-Item $setup.FullName "$downloads\$name.exe" -PassThru
    }
    $syms = New-Item -ItemType Directory -Force "$root\installers\$name-symbols"
    Copy-Item $exe, ($exe -replace '\.exe$', '.pdb') $syms.FullName
}
Write-Host ''
Write-Host "Installer: $($setup.FullName)" -ForegroundColor Green
Write-Host "SHA-256:   $((Get-FileHash -Algorithm SHA256 $setup.FullName).Hash.ToLower())"
if ($Qa) { Write-Host "Publish:   scripts\publish-qa.ps1 -Version $version -Notes '<what to test>'" }
