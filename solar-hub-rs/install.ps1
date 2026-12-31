# Solar Hub easy installer for Windows (no Administrator required).
#
#   powershell -ExecutionPolicy Bypass -File .\install.ps1
#   .\install.ps1 -Binary .\target\release\solarhub.exe -Setup
#
# Installs to %LOCALAPPDATA%\solarhub, sets up user PATH + SOLARHUB_CONFIG,
# a Startup-folder auto-start entry, a wrapper in WindowsApps and starts the hub.
param(
    [string]$Binary = "",
    [string]$Config = "",
    [string]$SourceConfig = "",
    [switch]$NoStart,
    [switch]$NoAutostart,
    [switch]$NoPath,
    [switch]$Setup
)
$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
function Resolve-HubBinary {
    if ($Binary) {
        if (-not (Test-Path $Binary)) { throw "binary not found: $Binary" }
        return (Resolve-Path $Binary).Path
    }
    if ($env:SOLARHUB_BINARY -and (Test-Path $env:SOLARHUB_BINARY)) {
        return (Resolve-Path $env:SOLARHUB_BINARY).Path
    }
    $bundled = Join-Path $ScriptDir "solarhub.exe"
    if (Test-Path $bundled) { return $bundled }
    $local = Join-Path $ScriptDir "target\release\solarhub.exe"
    if (Test-Path $local) { return $local }
    if ((Get-Command cargo -ErrorAction SilentlyContinue) -and (Test-Path (Join-Path $ScriptDir "Cargo.toml"))) {
        Write-Host "==> Building release binary with cargo (first build can take a few minutes)..."
        Push-Location $ScriptDir
        try { cargo build --release } finally { Pop-Location }
        if (Test-Path $local) { return $local }
    }
    if ($env:SOLARHUB_DOWNLOAD_URL) {
        $tmp = Join-Path $env:TEMP "solarhub-download.exe"
        Write-Host "==> Downloading $env:SOLARHUB_DOWNLOAD_URL"
        Invoke-WebRequest -Uri $env:SOLARHUB_DOWNLOAD_URL -OutFile $tmp
        return $tmp
    }
    throw "solarhub.exe not found. Build with 'cargo build --release', pass -Binary <path>, or set SOLARHUB_DOWNLOAD_URL."
}

$binSrc = Resolve-HubBinary
$installDir = Join-Path $env:LOCALAPPDATA "solarhub"
New-Item -ItemType Directory -Force -Path $installDir | Out-Null
$installedExe = Join-Path $installDir "solarhub.exe"
# Stop the tray supervisor and hub first so files can be replaced and the
# supervisor does not restart the hub while we are updating it.
$trayPidFile = Join-Path $installDir "tray.pid"
if (Test-Path $trayPidFile) {
    $oldPid = (Get-Content -Path $trayPidFile -Raw -ErrorAction SilentlyContinue)
    if ($oldPid) { try { Stop-Process -Id ([int]$oldPid.Trim()) -Force -ErrorAction SilentlyContinue } catch { } }
}
try {
    Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -and $_.CommandLine -like "*solarhub-tray.ps1*" } |
        ForEach-Object { try { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue } catch { } }
} catch { }
Get-Process -Name "solarhub" -ErrorAction SilentlyContinue | ForEach-Object {
    try { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue } catch { }
}
Start-Sleep -Milliseconds 800
Copy-Item -Path $binSrc -Destination $installedExe -Force
Write-Host "==> Installed binary: $installedExe"

if (-not $Config) {
    $Config = Join-Path $env:APPDATA "solarhub\config.toml"
}
$configDir = Split-Path -Parent $Config
New-Item -ItemType Directory -Force -Path $configDir | Out-Null
if (-not (Test-Path $Config)) {
    $seed = $SourceConfig
    if (-not $seed -and (Test-Path (Join-Path $ScriptDir "config.toml"))) {
        $seed = Join-Path $ScriptDir "config.toml"
    }
    if ($seed -and (Test-Path $seed)) {
        Copy-Item -Path $seed -Destination $Config -Force
        $seedEnv = Join-Path (Split-Path -Parent $seed) ".env"
        if (Test-Path $seedEnv) {
            Copy-Item -Path $seedEnv -Destination (Join-Path $configDir ".env") -Force
            Write-Host "==> Copied existing config and .env to $configDir"
        } else {
            Write-Host "==> Copied existing config to $Config"
        }
    } else {
        & $installedExe --config $Config init | Out-Null
        Write-Host "==> Created example config: $Config"
    }
} else {
    Write-Host "==> Keeping existing config: $Config"
}

$outLog = Join-Path $installDir "solarhub.out.log"
$errLog = Join-Path $installDir "solarhub.err.log"
$trayPs1 = Join-Path $installDir "solarhub-tray.ps1"
$traySources = @(
    (Join-Path $ScriptDir "solarhub-tray.ps1"),
    (Join-Path $ScriptDir "deploy\windows\solarhub-tray.ps1")
)
$traySrc = $traySources | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $traySrc) { throw "solarhub-tray.ps1 not found next to install.ps1 or in deploy\windows" }
Copy-Item -Path $traySrc -Destination $trayPs1 -Force
Set-Content -Path (Join-Path $installDir "config.path") -Value $Config -Encoding ASCII

$startVbs = Join-Path $installDir "solarhub-start.vbs"
$vbsLines = 'Set sh = CreateObject("WScript.Shell")' + "`r`n" +
    'sh.Run "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File ""' + $trayPs1 + '""", 0, False' + "`r`n"
Set-Content -Path $startVbs -Value $vbsLines -Encoding ASCII
$oldStartCmd = Join-Path $installDir "solarhub-start.cmd"
if (Test-Path $oldStartCmd) { Remove-Item -Path $oldStartCmd -Force -ErrorAction SilentlyContinue }
Write-Host "==> Installed background tray helper: $trayPs1"

# Icon for the tray and the Start menu. The hub works without it.
$iconPath = Join-Path $installDir "solarhub.ico"
$iconSrc = @(
    (Join-Path $ScriptDir "solarhub.ico"),
    (Join-Path $ScriptDir "deploy\windows\solarhub.ico")
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($iconSrc) { Copy-Item -Path $iconSrc -Destination $iconPath -Force }

# Opens the dashboard and starts the hub first when it is not running.
$openVbs = Join-Path $installDir "solarhub-open.vbs"
$openSrc = @(
    (Join-Path $ScriptDir "solarhub-open.vbs"),
    (Join-Path $ScriptDir "deploy\windows\solarhub-open.vbs")
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($openSrc) { Copy-Item -Path $openSrc -Destination $openVbs -Force }
$linkTarget = if (Test-Path $openVbs) { $openVbs } else { $startVbs }

# Start menu entry: opens the dashboard (and starts the hub after Exit in the tray menu).
$startMenuLink = Join-Path ([Environment]::GetFolderPath("Programs")) "Solar Hub.lnk"
try {
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($startMenuLink)
    $link.TargetPath = Join-Path $env:SystemRoot "System32\wscript.exe"
    $link.Arguments = "`"$linkTarget`""
    $link.WorkingDirectory = $installDir
    $link.Description = "Solar Hub"
    if (Test-Path $iconPath) { $link.IconLocation = "$iconPath,0" }
    $link.Save()
    Write-Host "==> Start menu entry: $startMenuLink"
} catch {
    Write-Warning "Start menu entry was not created: $($_.Exception.Message)"
}

if (-not $NoPath) {
    $winApps = Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps"
    New-Item -ItemType Directory -Force -Path $winApps | Out-Null
    $wrapper = Join-Path $winApps "solarhub.cmd"
    $wrapLines = @(
        "@echo off",
        "if not defined SOLARHUB_CONFIG set `"SOLARHUB_CONFIG=$Config`"",
        "`"$installedExe`" %*"
    ) -join "`r`n"
    Set-Content -Path $wrapper -Value $wrapLines -Encoding ASCII
    [Environment]::SetEnvironmentVariable("SOLARHUB_CONFIG", $Config, "User")
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not $userPath) { $userPath = "" }
    if (($userPath -split ";") -notcontains $installDir) {
        $userPath = ($userPath.TrimEnd(";") + ";" + $installDir).TrimStart(";")
        [Environment]::SetEnvironmentVariable("Path", $userPath, "User")
    }
    Write-Host "==> CLI ready: solarhub (works in new terminals)"
}

$startup = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Startup\SolarHub.vbs"
$legacyStartup = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Startup\SolarHub.cmd"
if (Test-Path $legacyStartup) { Remove-Item -Path $legacyStartup -Force -ErrorAction SilentlyContinue }
if (-not $NoAutostart) {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $startup) | Out-Null
    $startupVbs = 'Set sh = CreateObject("WScript.Shell")' + "`r`n" +
        'sh.Run "wscript.exe ""' + $startVbs + '""", 0, False' + "`r`n"
    Set-Content -Path $startup -Value $startupVbs -Encoding ASCII
    # Clear a previous "disabled" switch in Task Manager > Startup apps so the
    # entry actually runs at the next logon.
    try {
        Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder" -Name "SolarHub.vbs" -ErrorAction SilentlyContinue
    } catch { }
    Write-Host "==> Auto-start at logon enabled (hidden tray): $startup"
}

if (-not $NoStart) {
    Start-Process -FilePath "wscript.exe" -ArgumentList @("`"$startVbs`"") -WindowStyle Hidden
    Write-Host "==> Starting Solar Hub in background/tray (no console window; initial poll 10-40s)..."
    $ready = $false
    for ($i = 0; $i -lt 60; $i++) {
        try {
            $resp = Invoke-WebRequest -Uri "http://127.0.0.1:8787/api/v1/healthz" -TimeoutSec 2 -UseBasicParsing
            if ($resp.StatusCode -eq 200) { $ready = $true; break }
        } catch { }
        Start-Sleep -Seconds 1
    }
    if ($ready) { Write-Host "==> Hub is up at http://127.0.0.1:8787/" }
    else { Write-Host "==> Hub process started; it may still be doing its first poll. Check: solarhub service status" }
}

if ($Setup) {
    & $installedExe --config $Config setup
}

Write-Host ""
Write-Host "Solar Hub installed on Windows."
Write-Host "  binary : $installedExe"
Write-Host "  config : $Config"
Write-Host "  startup: $startup"
Write-Host "  tray   : $trayPs1 (tray icon: Open dashboard, Start/Stop/Restart hub, Auto-start, Exit)"
Write-Host "  logs   : $outLog , $errLog , $(Join-Path $installDir 'tray.log')"
Write-Host ""
Write-Host "Everyday commands (any terminal):"
Write-Host "  solarhub status"
Write-Host "  solarhub devices"
Write-Host "  solarhub ask `"Mam dobijat bateriu?`""
Write-Host "  solarhub service status|restart|toggle   # same controls from CLI (no window)"
Write-Host "  solarhub models / solarhub model <id>"
Write-Host "  solarhub integrate list   # Claude, Codex, OpenCode, Cindy, Hermes, Claw, ChatGPT"
Write-Host "Dashboard/OpenAI endpoint: http://127.0.0.1:8787/  and  http://127.0.0.1:8787/v1"
