# Solar Hub - removes what install.ps1 set up for this user.
# Keeps your settings and history unless -RemoveData is given: the config folder
# %APPDATA%\solarhub (config.toml, .env) and the data files in
# %LOCALAPPDATA%\solarhub (database, logs). The Inno Setup uninstaller calls this script.
#   powershell -ExecutionPolicy Bypass -File .\uninstall.ps1 [-RemoveData]
param(
    [switch]$RemoveData,
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "solarhub")
)
$ErrorActionPreference = "Continue"

# 1. Stop the tray supervisor first so it does not restart the hub.
$trayPidFile = Join-Path $InstallDir "tray.pid"
if (Test-Path $trayPidFile) {
    $oldPid = (Get-Content -Path $trayPidFile -Raw -ErrorAction SilentlyContinue)
    if ($oldPid) { try { Stop-Process -Id ([int]$oldPid.Trim()) -Force -ErrorAction SilentlyContinue } catch { } }
}
try {
    Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -and $_.CommandLine -like "*solarhub-tray.ps1*" } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
} catch { }

# 2. Stop hub processes that run from this install folder only.
$exe = Join-Path $InstallDir "solarhub.exe"
try {
    Get-CimInstance Win32_Process -Filter "Name='solarhub.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.ExecutablePath -and ($_.ExecutablePath -ieq $exe) } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
} catch { }
Start-Sleep -Milliseconds 800

# 3. Shortcuts, autostart, CLI wrapper.
$startupDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Startup"
foreach ($f in @(
    (Join-Path $startupDir "SolarHub.vbs"),
    (Join-Path $startupDir "SolarHub.cmd"),
    (Join-Path ([Environment]::GetFolderPath("Programs")) "Solar Hub.lnk"),
    (Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps\solarhub.cmd")
)) {
    if (Test-Path $f) { Remove-Item -Path $f -Force -ErrorAction SilentlyContinue }
}
try {
    Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder" -Name "SolarHub.vbs" -ErrorAction SilentlyContinue
} catch { }

# 4. User PATH entry and SOLARHUB_CONFIG.
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($userPath) {
    $parts = $userPath -split ";" | Where-Object { $_ -and ($_.TrimEnd("\") -ine $InstallDir.TrimEnd("\")) }
    [Environment]::SetEnvironmentVariable("Path", ($parts -join ";"), "User")
}
$cfgDir = Join-Path $env:APPDATA "solarhub"
$cfgEnv = [Environment]::GetEnvironmentVariable("SOLARHUB_CONFIG", "User")
if ($cfgEnv) {
    [Environment]::SetEnvironmentVariable("SOLARHUB_CONFIG", $null, "User")
}

# 5. Program files written by install.ps1. Data files stay unless -RemoveData.
foreach ($name in @("solarhub.exe", "solarhub-start.vbs", "solarhub-open.vbs", "solarhub-tray.ps1", "solarhub.ico", "config.path", "tray.pid")) {
    $p = Join-Path $InstallDir $name
    if (Test-Path $p) { Remove-Item -Path $p -Force -ErrorAction SilentlyContinue }
}

if ($RemoveData) {
    if (Test-Path $cfgDir) { Remove-Item -Path $cfgDir -Recurse -Force -ErrorAction SilentlyContinue }
    # Everything left in the install folder is data and logs; the uninstaller
    # program itself (unins*.exe/dat) is removed by Windows afterwards.
    Get-ChildItem -Path $InstallDir -Force -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -notlike "unins*" } |
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Removed settings and data: $cfgDir , $InstallDir"
} else {
    Write-Host "Kept settings and data: $cfgDir (config.toml, .env) , $InstallDir (database, logs)"
}
Write-Host "Solar Hub was removed for this user."
