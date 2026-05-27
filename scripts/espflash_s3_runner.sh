#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: $0 <elf-path>"
  exit 2
fi

ELF_PATH="$1"

if [[ -n "${ESPFLASH_PORT:-}" ]]; then
  PORT="$ESPFLASH_PORT"
else
  PORT="$(ls /dev/cu.usbmodem* 2>/dev/null | head -n 1 || true)"
  if [[ -z "$PORT" ]]; then
    PORT="/dev/cu.usbserial-510"
  fi
fi

echo "Using port: $PORT"

exec espflash flash \
  --before usb-reset \
  -p "$PORT" \
  -c esp32s3 \
  --monitor \
  "$ELF_PATH"
