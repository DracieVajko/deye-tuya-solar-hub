# Install Solar Hub as a Windows service using NSSM (https://nssm.cc/).
# Usage (Administrator PowerShell):
#   .\install-service.ps1 -Binary C:\solarhub\solarhub.exe -Config C:\solarhub\config.toml
param(
    [string]$Binary = (Join-Path $PSScriptRoot "solarhub.exe"),
    [string]$Config = (Join-Path $env:APPDATA "solarhub\config.toml"),
    [string]$ServiceName = "SolarHub",
    [string]$Nssm = "nssm.exe"
)
$ErrorActionPreference = "Stop"
if (-not (Test-Path $Binary)) { throw "binary not found: $Binary" }
& $Nssm install $ServiceName $Binary serve
& $Nssm set $ServiceName AppEnvironmentExtra "SOLARHUB_CONFIG=$Config" "RUST_LOG=info"
& $Nssm set $ServiceName AppDirectory (Split-Path $Binary)
& $Nssm set $ServiceName Start SERVICE_AUTO_START
& $Nssm set $ServiceName AppStdout (Join-Path (Split-Path $Binary) "solarhub.out.log")
& $Nssm set $ServiceName AppStderr (Join-Path (Split-Path $Binary) "solarhub.err.log")
& $Nssm start $ServiceName
Write-Host "Service $ServiceName installed and started."
