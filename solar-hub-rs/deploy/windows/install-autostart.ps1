# Start Solar Hub automatically at Windows boot via Task Scheduler (no extra tools).
# Run as Administrator:
#   .\install-autostart.ps1 -Binary C:\solarhub\solarhub.exe -Config C:\solarhub\config.toml
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [string]$Config = (Join-Path $env:APPDATA "solarhub\config.toml"),
    [string]$TaskName = "SolarHub"
)
$ErrorActionPreference = "Stop"
if (-not (Test-Path $Binary)) { throw "binary not found: $Binary" }
if (-not (Test-Path $Config)) { throw "config not found: $Config (run 'solarhub init' or 'solarhub setup')" }

$workDir = Split-Path (Resolve-Path $Binary)
$startCmd = Join-Path $workDir "solarhub-start.cmd"
$outLog = Join-Path $workDir "solarhub.out.log"
$errLog = Join-Path $workDir "solarhub.err.log"
$cmd = @(
    "@echo off",
    "set SOLARHUB_CONFIG=$Config",
    "cd /d `"$workDir`"",
    "`"$Binary`" serve >> `"$outLog`" 2>> `"$errLog`""
) -join "`r`n"
Set-Content -Path $startCmd -Value $cmd -Encoding ASCII

$action = New-ScheduledTaskAction -Execute "cmd.exe" -Argument "/c `"$startCmd`"" -WorkingDirectory $workDir
$trigger = New-ScheduledTaskTrigger -AtStartup
$principal = New-ScheduledTaskPrincipal -UserId "SYSTEM" -LogonType ServiceAccount -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -RestartCount 5 -RestartInterval (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
Start-ScheduledTask -TaskName $TaskName
Write-Host "Task '$TaskName' registered (starts at boot) and started."
Write-Host "  Logs: $outLog , $errLog"
Write-Host "  Config edits / .env changes are hot-reloaded (watch_config = true)."
