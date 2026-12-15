<#
.SYNOPSIS
    Run the selection-toolbox verification harness on Windows PowerShell 5.1+.
.EXAMPLE
    .\scripts\harness-check.ps1
    .\scripts\harness-check.ps1 -Mode full
    .\scripts\harness-check.ps1 -Mode fast -Strict
#>
param(
    [ValidateSet("fast", "full")]
    [string]$Mode = "fast",
    [switch]$Strict,
    [switch]$AllowSkillDrift,
    [switch]$SkipRust,
    [switch]$SkipFrontend
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$HarnessArgs = @((Join-Path $RepoRoot "scripts\harness.mjs"), $Mode)

if ($Strict) { $HarnessArgs += "--strict" }
if ($AllowSkillDrift) { $HarnessArgs += "--allow-skill-drift" }
if ($SkipRust) { $HarnessArgs += "--skip-rust" }
if ($SkipFrontend) { $HarnessArgs += "--skip-frontend" }

& node @HarnessArgs
exit $LASTEXITCODE
