<#
.SYNOPSIS
  Makes the key that signs RoALT QA installers, once per PC.

  The private key is stored encrypted for this Windows user (DPAPI) at -Path; its public half goes
  next to it as <Path>.pub and is printed: put it in QA_PUBLIC_KEY in src-tauri\src\self_update.rs.
  A lost key means a new QA_PUBLIC_KEY and a stable release before testers can update again.
#>
param([string]$Path = "$env:APPDATA\RoALT-QA\qa-update-key.dpapi")

$ErrorActionPreference = 'Stop'
if (Test-Path $Path) {
    Write-Host "qa-key: $Path already exists; delete it first only if you really mean to replace the QA key" -ForegroundColor Red
    exit 1
}

# Windows PowerShell 5.1 mangles double quotes in native arguments: the script uses single quotes only.
$made = & node -e 'const c=require(''crypto'');const k=c.generateKeyPairSync(''ec'',{namedCurve:''prime256v1''});const j=k.publicKey.export({format:''jwk''});process.stdout.write(JSON.stringify({pem:k.privateKey.export({type:''pkcs8'',format:''pem''}),hex:Buffer.concat([Buffer.from(j.x,''base64url''),Buffer.from(j.y,''base64url'')]).toString(''hex'')}))'
if ($LASTEXITCODE -ne 0) { Write-Host 'qa-key: node failed to make a key' -ForegroundColor Red; exit 1 }
$key = $made | ConvertFrom-Json

Add-Type -AssemblyName System.Security
$sealed = [Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes($key.pem), $null, 'CurrentUser')
New-Item -ItemType Directory -Force (Split-Path -Parent $Path) | Out-Null
[IO.File]::WriteAllBytes($Path, $sealed)
[IO.File]::WriteAllText("$Path.pub", $key.hex)

Write-Host "QA key saved (encrypted for $env:USERNAME): $Path" -ForegroundColor Green
Write-Host "QA_PUBLIC_KEY: $($key.hex)"
