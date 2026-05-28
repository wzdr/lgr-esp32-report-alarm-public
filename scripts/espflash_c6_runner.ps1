#!/usr/bin/env pwsh
# Windows/cross-platform runner for ESP32-C6 (mirrors espflash_c6_runner.sh)
param(
    [Parameter(Mandatory, Position = 0)]
    [string]$ElfPath
)

$ErrorActionPreference = 'Stop'

$port = if ($env:ESPFLASH_PORT) {
    $env:ESPFLASH_PORT
} elseif ($IsWindows) {
    'COM3'
} else {
    '/dev/cu.usbserial-510'
}

Write-Host "Using port: $port"
Write-Host "Using ELF:  $ElfPath"

& espflash flash `
    -p $port `
    -c esp32c6 `
    --format esp-idf `
    --flash-mode dio `
    --flash-freq 80mhz `
    --flash-size 8mb `
    --no-skip `
    --monitor `
    $ElfPath

exit $LASTEXITCODE
