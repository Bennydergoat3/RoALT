<#
.SYNOPSIS
  Builds the next QA version and publishes it: testers on the QA channel are offered it at their
  next update check. Runs at low priority so the PC stays usable.

.PARAMETER Notes
  What testers should try in this build; shown with the update.

.PARAMETER Full
  Compile it exactly like a release. Slow; for speed comparisons and the last QA round.
#>
param([Parameter(Mandatory)][string]$Notes, [switch]$Full)

$ErrorActionPreference = 'Stop'
if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = '4' }
$self = Get-Process -Id $PID
$priority = $self.PriorityClass
$self.PriorityClass = 'BelowNormal'
try {
    & "$PSScriptRoot\build-installer.ps1" -Qa -Full:$Full
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    & "$PSScriptRoot\publish-qa.ps1" -Notes $Notes
    exit $LASTEXITCODE
} finally {
    $self.PriorityClass = $priority
}
