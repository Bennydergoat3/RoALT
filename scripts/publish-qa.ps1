<#
.SYNOPSIS
  Publishes a QA build made by build-installer.ps1 -Qa: uploads the installer and its .sig to the
  private R2 bucket, then points qa/latest.json at it. Testers on the QA channel are offered it at
  their next update check. Refused in CI.

.PARAMETER Version
  The QA version, like 1.8.0-qa.2. Default: the newest RoALT-Setup-*-qa.*.exe in dist-installer\.

.PARAMETER Notes
  What testers should try in this build; shown with the update.
#>
param([string]$Version, [string]$Notes = '')

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. "$PSScriptRoot\qa-common.ps1"

function Stop-Publish([string]$What, [string]$Fix) {
    Write-Host "publish-qa: $What" -ForegroundColor Red
    Write-Host "fix: $Fix"
    exit 1
}

if ($env:CI) { Stop-Publish 'QA builds are never published from CI' 'run it locally' }
if ($Notes.Length -gt 4000) { Stop-Publish "notes are $($Notes.Length) characters; the app shows at most 4000" 'shorten -Notes' }

$dist = "$root\dist-installer"
if (-not $Version) {
    $Version = Get-ChildItem "$dist\RoALT-Setup-*-qa.*.exe" -ErrorAction SilentlyContinue |
        ForEach-Object { $_.Name -replace '^RoALT-Setup-(.+)\.exe$', '$1' } |
        Where-Object { Get-QaOrder $_ } |
        Sort-Object { (Get-QaOrder $_).Base }, { (Get-QaOrder $_).N } |
        Select-Object -Last 1
    if (-not $Version) { Stop-Publish "no QA installer in $dist" 'run scripts\build-installer.ps1 -Qa first' }
}
if (-not (Get-QaOrder $Version)) { Stop-Publish "$Version is not a QA version (x.y.z-qa.n)" 'pass -Version like 1.8.0-qa.2' }

$name = "RoALT-Setup-$Version.exe"
$exe = "$dist\$name"
$sig = "$exe.sig"
if (-not (Test-Path $exe)) { Stop-Publish "$exe is missing" "run scripts\build-installer.ps1 -Qa" }
if (-not (Test-Path $sig)) { Stop-Publish "$sig is missing: the installer was not signed" 'build it again with scripts\build-installer.ps1 -Qa' }
$qaPublic = Get-QaPublicKey $root
if (-not $qaPublic) { Stop-Publish 'no QA public key to check the signature against' 'put the key scripts\qa-key.ps1 printed into QA_PUBLIC_KEY' }
$ErrorActionPreference = 'Continue'
& node "$root\scripts\qa-sign.mjs" --check $exe $qaPublic
$checked = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
if ($checked -ne 0) { Stop-Publish "$name.sig does not check out against QA_PUBLIC_KEY: RoALT would refuse it" 'build it again with scripts\build-installer.ps1 -Qa' }

try {
    $published = (Get-QaLatest $root).version
} catch {
    Stop-Publish $_.Exception.Message "cd server\qa-gate; npx $QaWrangler login"
}
if ($published -and -not (Test-QaNewer $Version $published)) { Stop-Publish "$Version is not newer than the published ${published}: testers would not be offered it" 'build a newer one with scripts\build-installer.ps1 -Qa' }

$latest = [ordered]@{
    version = $Version
    notes   = $Notes
    size    = (Get-Item $exe).Length
    sha256  = (Get-FileHash -Algorithm SHA256 $exe).Hash.ToLower()
}
$manifest = Join-Path ([IO.Path]::GetTempPath()) "roalt-qa-latest-$PID.json"
[IO.File]::WriteAllText($manifest, ($latest | ConvertTo-Json -Compress))
try {
    foreach ($upload in @(
        @($exe, $name, 'application/octet-stream'),
        @($sig, "$name.sig", 'text/plain'),
        @($manifest, 'latest.json', 'application/json')
    )) {
        Write-Host "Uploading qa/$($upload[1])"
        $r = Invoke-QaWrangler $root @('r2', 'object', 'put', "$QaBucket/qa/$($upload[1])", '--file', $upload[0], '--content-type', $upload[2], '--remote')
        if ($r.Code -ne 0) { Stop-Publish "upload of qa/$($upload[1]) failed:`n$($r.Text)" 'run this again; latest.json still names the old build until its upload succeeds' }
    }
} finally {
    Remove-Item $manifest -ErrorAction SilentlyContinue
}

Write-Host ''
Write-Host "Published RoALT $Version to the QA channel ($($latest.size) bytes, sha256 $($latest.sha256))." -ForegroundColor Green
