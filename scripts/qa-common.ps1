$QaWrangler = 'wrangler@4.173.1'
$QaBucket = 'roalt-qa'
$QaKeyPath = "$env:APPDATA\RoALT-QA\qa-update-key.dpapi"
$QaVersionPattern = '^(\d{1,9}\.\d{1,9}\.\d{1,9})-qa\.(\d{1,9})$'

function Get-QaOrder([string]$Version) {
    if ($Version -notmatch $QaVersionPattern) { return $null }
    [pscustomobject]@{ Base = [version]$Matches[1]; N = [int]$Matches[2] }
}

function Test-QaNewer([string]$Candidate, [string]$Than) {
    $a = Get-QaOrder $Candidate
    $b = Get-QaOrder $Than
    $a.Base -gt $b.Base -or ($a.Base -eq $b.Base -and $a.N -gt $b.N)
}

function Invoke-QaWrangler([string]$Root, [string[]]$Arguments) {
    # cmd folds wrangler's stderr into the text: PowerShell 5.1 turns native stderr into errors.
    $line = (@('npx', '--yes', $QaWrangler) + $Arguments | ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }) -join ' '
    Push-Location "$Root\server\qa-gate"
    try {
        $text = (cmd /c "set WRANGLER_HIDE_BANNER=true&& set FORCE_COLOR=0&& $line 2>&1") -join "`n"
        [pscustomobject]@{ Code = $LASTEXITCODE; Text = $text }
    } finally {
        Pop-Location
    }
}

function Get-QaLatest([string]$Root) {
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "roalt-qa-latest-$PID.json"
    Remove-Item $tmp -ErrorAction SilentlyContinue
    try {
        $r = Invoke-QaWrangler $Root @('r2', 'object', 'get', "$QaBucket/qa/latest.json", '--remote', '--file', $tmp)
        if ($r.Code -ne 0) {
            if ($r.Text -match 'The specified key does not exist|NoSuchKey') { return $null }
            throw "wrangler could not read qa/latest.json from R2:`n$($r.Text)"
        }
        Get-Content -Raw $tmp | ConvertFrom-Json
    } finally {
        Remove-Item $tmp -ErrorAction SilentlyContinue
    }
}

function Read-QaKey([string]$Path) {
    Add-Type -AssemblyName System.Security
    [Text.Encoding]::UTF8.GetString([Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($Path), $null, 'CurrentUser'))
}

function Get-QaPublicKey([string]$Root) {
    $m = [regex]::Match((Get-Content -Raw "$Root\src-tauri\src\self_update.rs"), 'const QA_PUBLIC_KEY: &str = "([0-9a-f]{128})"')
    if ($m.Success) { return $m.Groups[1].Value }
    if (Test-Path "$QaKeyPath.pub") {
        Write-Host 'QA_PUBLIC_KEY is not in src-tauri\src\self_update.rs yet: signing against the key file only' -ForegroundColor Yellow
        return (Get-Content -Raw "$QaKeyPath.pub").Trim()
    }
    $null
}
