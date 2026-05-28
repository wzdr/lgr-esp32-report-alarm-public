#!/usr/bin/env pwsh
# Windows/cross-platform equivalent of cargo-esp.sh
# Usage: pwsh -File scripts/cargo-esp.ps1 [esp32c6|esp32s3] [cargo-subcommand...]
param(
    [Parameter(Position = 0)]
    [string]$Chip = 'esp32c6',

    [Parameter(Position = 1, ValueFromRemainingArguments)]
    [string[]]$CargoArgs
)

$ErrorActionPreference = 'Stop'

# Allow chip to be overridden as the first positional arg even without -Chip
if ($Chip -notin @('esp32c6', 'esp32s3')) {
    Write-Error "Unsupported chip: $Chip`nUse esp32c6 or esp32s3"
    exit 2
}

switch ($Chip) {
    'esp32c6' { $target = 'riscv32imac-esp-espidf'; $mcu = 'esp32c6' }
    'esp32s3' { $target = 'xtensa-esp32s3-espidf';  $mcu = 'esp32s3' }
}

if (-not $CargoArgs) { $CargoArgs = @('build') }

Write-Host "chip=$Chip target=$target mcu=$mcu"

$env:MCU = $mcu
$env:CARGO_BUILD_TARGET = $target

& cargo @CargoArgs
exit $LASTEXITCODE
