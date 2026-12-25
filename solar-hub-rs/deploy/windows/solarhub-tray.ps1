# Deye & Tuya Solar Hub - Windows tray supervisor.
# Runs hidden in the background, starts solarhub.exe without a console window,
# restarts it if it exits unexpectedly, and exposes a tray icon with controls.
param(
    [string]$Exe = "",
    [string]$Config = ""
)
$ErrorActionPreference = "Stop"
$InstallDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $Exe) { $Exe = Join-Path $InstallDir "solarhub.exe" }
if (-not $Config) {
    $cfgPathFile = Join-Path $InstallDir "config.path"
    if (Test-Path $cfgPathFile) {
        $Config = (Get-Content -Path $cfgPathFile -Raw).Trim()
    } else {
        $Config = Join-Path $env:APPDATA "solarhub\config.toml"
    }
}
$pidFile = Join-Path $InstallDir "tray.pid"
$outLog = Join-Path $InstallDir "solarhub.out.log"
$errLog = Join-Path $InstallDir "solarhub.err.log"
$trayLog = Join-Path $InstallDir "tray.log"
$startup = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Startup\SolarHub.vbs"
$trayScript = Join-Path $InstallDir "solarhub-tray.ps1"
$startVbs = Join-Path $InstallDir "solarhub-start.vbs"

# Single instance per user session.
$createdNew = $false
$mutex = New-Object System.Threading.Mutex($true, "Global\DeyeTuyaSolarHubTray", [ref]$createdNew)
if (-not $createdNew) { exit 0 }
try { Set-Content -Path $pidFile -Value $PID -Encoding ASCII } catch { }

function Log([string]$message) {
    try { Add-Content -Path $trayLog -Value ("{0} {1}" -f (Get-Date -Format s), $message) } catch { }
}

function Get-HubProcess {
    # Only the actual hub server (`solarhub ... serve`) counts; short-lived
    # `solarhub mcp` children spawned by AI clients must not look like a hub.
    Get-CimInstance Win32_Process -Filter "Name='solarhub.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -match '(^|\s)serve(\s|$)' } |
        Select-Object -First 1
}

function Get-StartupVbsContent {
    $line = 'Set sh = CreateObject("WScript.Shell")' + "`r`n" +
            'sh.Run "wscript.exe ""' + $startVbs + '""", 0, False' + "`r`n"
    return $line
}

function Write-StartVbs {
    $line = 'Set sh = CreateObject("WScript.Shell")' + "`r`n" +
            'sh.Run "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File ""' + $trayScript + '""", 0, False' + "`r`n"
    # Rewrite every time so stale launcher content is self-healed.
    Set-Content -Path $startVbs -Value $line -Encoding ASCII
}

function Clear-StartupDisabled {
    # Windows stores the Task Manager > Startup apps on/off switch here.
    # Removing the value restores the enabled default.
    try {
        Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder" -Name "SolarHub.vbs" -ErrorAction SilentlyContinue
    } catch { }
}

function Test-AutoStartEnabled {
    if (-not (Test-Path $startup)) { return $false }
    try {
        $val = (Get-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder" -Name "SolarHub.vbs" -ErrorAction SilentlyContinue)."SolarHub.vbs"
        if ($val -and $val.Length -gt 0 -and (($val[0] -band 1) -eq 1)) { return $false }
    } catch { }
    return $true
}

function Set-AutoStart([bool]$enabled) {
    if ($enabled) {
        Write-StartVbs
        $parent = Split-Path -Parent $startup
        if (-not (Test-Path $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
        Set-Content -Path $startup -Value (Get-StartupVbsContent) -Encoding ASCII
        Clear-StartupDisabled
    } elseif (Test-Path $startup) {
        Remove-Item -Path $startup -Force -ErrorAction SilentlyContinue
        Clear-StartupDisabled
    }
}

$script:hubProcess = $null
$script:manuallyStopped = $false
$script:exiting = $false
$script:timer = $null
$script:notifyIcon = $null
$script:menu = $null
$script:itemStatus = $null
$script:itemStart = $null
$script:itemStop = $null
$script:itemAuto = $null

function Update-Tray {
    if ($script:exiting) { return }
    $running = [bool](Get-HubProcess)
    if ($script:notifyIcon) {
        $state = if ($running) { "running" } else { "stopped" }
        $script:notifyIcon.Text = "Deye & Tuya Solar Hub - $state"
    }
    if ($script:itemStatus) {
        $script:itemStatus.Text = if ($running) { "Status: running (background)" } else { "Status: stopped" }
    }
    if ($script:itemStart) { $script:itemStart.Enabled = -not $running }
    if ($script:itemStop) { $script:itemStop.Enabled = $running }
    if ($script:itemAuto) { $script:itemAuto.Checked = Test-AutoStartEnabled }
}

function Start-Hub {
    if ($script:exiting) { return }
    if (Get-HubProcess) { return }
    if (-not (Test-Path $Exe)) { Log "missing executable: $Exe"; return }
    if (-not (Test-Path $Config)) { Log "missing config: $Config"; return }
    foreach ($log in @($outLog, $errLog, $trayLog)) {
        if (Test-Path $log) {
            try { Move-Item -Force -Path $log -Destination ($log + ".1") } catch { }
        }
    }
    try {
        $argLine = '--config "' + $Config + '" serve'
        $script:hubProcess = Start-Process -FilePath $Exe -ArgumentList $argLine -WorkingDirectory $InstallDir -WindowStyle Hidden -RedirectStandardOutput $outLog -RedirectStandardError $errLog -PassThru
        Log "started hub PID $($script:hubProcess.Id)"
    } catch {
        Log "failed to start hub: $_"
    }
    Update-Tray
}

function Stop-Hub {
    Get-HubProcess | ForEach-Object {
        try { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue } catch { }
    }
    Start-Sleep -Milliseconds 300
    Update-Tray
}

try {
    Write-StartVbs
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing

    $script:menu = New-Object System.Windows.Forms.ContextMenuStrip
    $openItem = $script:menu.Items.Add("Open dashboard")
    $openItem.Add_Click({ try { Start-Process "http://127.0.0.1:8787/" } catch { } })
    $script:itemStatus = $script:menu.Items.Add("Status: checking...")
    $script:itemStatus.Enabled = $false
    [void]$script:menu.Items.Add("-")
    $script:itemStart = $script:menu.Items.Add("Start hub")
    $script:itemStart.Add_Click({
        $script:manuallyStopped = $false
        Start-Hub
        Update-Tray
    })
    $script:itemStop = $script:menu.Items.Add("Stop hub")
    $script:itemStop.Add_Click({
        $script:manuallyStopped = $true
        Stop-Hub
        Update-Tray
    })
    $restartItem = $script:menu.Items.Add("Restart hub")
    $restartItem.Add_Click({
        $script:manuallyStopped = $false
        Stop-Hub
        Start-Sleep -Milliseconds 500
        Start-Hub
        Update-Tray
    })
    $updateItem = $script:menu.Items.Add("Update from GitHub")
    $updateItem.Add_Click({
        try {
            Start-Process -FilePath $Exe -ArgumentList @("update", "--yes") -WindowStyle Hidden
        } catch { Log "update launch failed: $_" }
    })
    [void]$script:menu.Items.Add("-")
    $script:itemAuto = $script:menu.Items.Add("Auto-start at login")
    $script:itemAuto.CheckOnClick = $true
    $script:itemAuto.Add_Click({
        Set-AutoStart ([bool]$script:itemAuto.Checked)
        Update-Tray
    })
    [void]$script:menu.Items.Add("-")
    $exitItem = $script:menu.Items.Add("Exit (stop hub)")
    $exitItem.Add_Click({
        $script:exiting = $true
        $script:manuallyStopped = $true
        try { if ($script:timer) { $script:timer.Stop() } } catch { }
        Stop-Hub
        try { $script:notifyIcon.Visible = $false; $script:notifyIcon.Dispose() } catch { }
        [System.Windows.Forms.Application]::Exit()
    })

    $script:notifyIcon = New-Object System.Windows.Forms.NotifyIcon
    $trayIconPath = Join-Path $InstallDir "solarhub.ico"
    if (Test-Path $trayIconPath) {
        try { $script:notifyIcon.Icon = New-Object System.Drawing.Icon($trayIconPath) }
        catch { $script:notifyIcon.Icon = [System.Drawing.SystemIcons]::Shield }
    } else {
        $script:notifyIcon.Icon = [System.Drawing.SystemIcons]::Shield
    }
    $script:notifyIcon.Text = "Deye & Tuya Solar Hub"
    $script:notifyIcon.ContextMenuStrip = $script:menu
    $script:notifyIcon.Visible = $true
    $script:notifyIcon.Add_DoubleClick({ try { Start-Process "http://127.0.0.1:8787/" } catch { } })

    $script:timer = New-Object System.Windows.Forms.Timer
    $script:timer.Interval = 3000
    $script:timer.Add_Tick({
        if ($script:exiting) { return }
        if (-not $script:manuallyStopped -and -not (Get-HubProcess)) {
            Start-Hub
        }
        Update-Tray
    })
    $script:timer.Start()

    if (-not (Get-HubProcess)) {
        Start-Hub
    } else {
        Log "hub already running; supervising"
    }
    Update-Tray
    Log "tray started (PID $PID)"
    [System.Windows.Forms.Application]::Run()
}
catch {
    # Headless/no-notification-area fallback: still supervise the hub hidden.
    Log "tray UI unavailable, running headless supervisor: $_"
    try {
        if (-not (Get-HubProcess)) { Start-Hub }
        while (-not $script:exiting) {
            Start-Sleep -Seconds 5
            if (-not $script:manuallyStopped -and -not (Get-HubProcess)) { Start-Hub }
        }
    } catch {
        Log "headless supervisor error: $_"
    }
}
finally {
    try { if ($script:timer) { $script:timer.Stop(); $script:timer.Dispose() } } catch { }
    try { if ($script:notifyIcon) { $script:notifyIcon.Visible = $false; $script:notifyIcon.Dispose() } } catch { }
    try { if (Test-Path $pidFile) { Remove-Item -Force $pidFile -ErrorAction SilentlyContinue } } catch { }
    try { $mutex.ReleaseMutex() | Out-Null } catch { }
    try { $mutex.Dispose() } catch { }
    Log "tray exiting"
}
