#!/usr/bin/env pwsh
# Windows/cross-platform equivalent of recover_c6_flash.sh
# Usage: pwsh -File scripts/recover_c6_flash.ps1 [COM3]
param(
    [Parameter(Position = 0)]
    [string]$Port = $(if ($IsWindows) { 'COM3' } else { '/dev/cu.usbserial-510' })
)

$ErrorActionPreference = 'Stop'

$env:ESPFLASH_PORT = $Port
Write-Host "Using port: $Port"

Write-Host "Building C6 firmware..."
cargo c6b

Write-Host "Erasing flash..."
& espflash erase-flash -p $Port

Write-Host "Flashing Cargo C6 app and opening monitor..."
cargo c6r
