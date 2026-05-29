#!/usr/bin/env pwsh
# Windows/cross-platform runner for ESP32-S3 (mirrors espflash_s3_runner.sh)
param(
    [Parameter(Mandatory, Position = 0)]
    [string]$ElfPath
)

$ErrorActionPreference = 'Stop'

if ($env:ESPFLASH_PORT) {
    $port = $env:ESPFLASH_PORT
} elseif ($IsWindows) {
    # Try to find the first USB CDC/ACM COM port; fall back to COM3
    $port = Get-CimInstance Win32_PnPEntity -Filter "Name LIKE '%(COM%'" -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match 'USB|Serial|CDC' } |
        ForEach-Object { ($_.Name -replace '.*\((.+)\).*', '$1') } |
        Select-Object -First 1
    if (-not $port) { $port = 'COM3' }
} else {
    # macOS / Linux: mirror the shell script's auto-detection
    $port = Get-Item /dev/cu.usbmodem* 2>$null | Select-Object -First 1 -ExpandProperty Name
    if (-not $port) { $port = '/dev/cu.usbserial-510' }
}

Write-Host "Using port: $port"

& espflash flash `
    --before usb-reset `
    -p $port `
    -c esp32s3 `
    --monitor `
    $ElfPath

exit $LASTEXITCODE
