param(
    [ValidateSet("fast", "full")]
    [string]$Mode = "fast",
    [switch]$Strict,
    [switch]$AllowSkillDrift
)

$argsList = @("xtask", "harness", $Mode)
if ($Strict) { $argsList += "--strict" }
if ($AllowSkillDrift) { $argsList += "--allow-skill-drift" }

& cargo @argsList
exit $LASTEXITCODE
