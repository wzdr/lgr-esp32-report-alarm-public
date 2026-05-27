#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: $0 <elf-path>"
  exit 2
fi

ELF_PATH="$1"
PORT="${ESPFLASH_PORT:-/dev/cu.usbserial-510}"

echo "Using port: $PORT"
echo "Using ELF: $ELF_PATH"

exec espflash flash \
  -p "$PORT" \
  -c esp32c6 \
  --format esp-idf \
  --flash-mode dio \
  --flash-freq 80mhz \
  --flash-size 8mb \
  --no-skip \
  --monitor \
  "$ELF_PATH"
