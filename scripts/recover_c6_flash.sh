#!/usr/bin/env bash
set -euo pipefail

PORT="${1:-/dev/cu.usbserial-510}"

# Resolve cert bundle to avoid TLS issues during cargo/esp-idf tool steps.
export SSL_CERT_FILE="$(python3 -c 'import certifi; print(certifi.where())')"
export ESPFLASH_PORT="$PORT"

echo "Using port: $PORT"

echo "Building C6 firmware..."
cargo c6b

echo "Erasing flash..."
espflash erase-flash -p "$PORT"

echo "Flashing Cargo C6 app and opening monitor..."
cargo c6r
