#!/bin/sh

set -eu

WORKSPACE_DIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PID_FILE="$WORKSPACE_DIR/.vscode/qemu.pid"
LOG_FILE="$WORKSPACE_DIR/.vscode/qemu.log"
QEMU_BIN="/Users/macwz/MyDocuments/RUST_Development/ESPRESSIF_QEMU/qemu/build/qemu-system-xtensa-unsigned"
QEMU_ROM_DIR="/Users/macwz/MyDocuments/RUST_Development/ESPRESSIF_QEMU/qemu/build/qemu-bundle/opt/homebrew/share/qemu"
RESULT_BIN="$WORKSPACE_DIR/result.bin"
BIN_NAME="$(sed -n 's/^name = "\([^"]*\)"$/\1/p' "$WORKSPACE_DIR/Cargo.toml" | head -n1)"
ELF_PATH="$WORKSPACE_DIR/target/xtensa-esp32s3-espidf/debug/$BIN_NAME"

cd "$WORKSPACE_DIR"

rm -f "$LOG_FILE"

BUILD_STAMP_TIME=$(date -u +"%Y-%m-%dT%H:%M:%SZ")
BUILD_STAMP_SHA=$(git -C "$WORKSPACE_DIR" rev-parse --short HEAD 2>/dev/null || echo "nogit")

# Build Rust firmware for ESP32-S3.
# --config env.MCU="esp32s3" overrides the default MCU=esp32c6 in .cargo/config.toml.
# --config env.ESP_IDF_SDKCONFIG_DEFAULTS selects QEMU-friendly startup defaults.
cargo build \
  --target xtensa-esp32s3-espidf \
  --config 'env.MCU="esp32s3"' \
  --config 'env.ESP_IDF_SDKCONFIG_DEFAULTS="sdkconfig.qemu.defaults"'

# Generate merged flash image (bootloader + partition table + app).
espflash save-image \
  --chip esp32s3 \
  --merge \
  --flash-size 8mb \
  "$ELF_PATH" \
  "$RESULT_BIN"

RESULT_BIN_SIZE=$(wc -c < "$RESULT_BIN" | tr -d ' ')

{
  echo "=== QEMU START GUARD ==="
  echo "build_time_utc=$BUILD_STAMP_TIME"
  echo "git_sha_short=$BUILD_STAMP_SHA"
  echo "result_bin_size_bytes=$RESULT_BIN_SIZE"
  echo "elf_path=$ELF_PATH"
  echo "========================"
} >> "$LOG_FILE"

"$WORKSPACE_DIR/.vscode/qemu-stop.sh" >/dev/null 2>&1 || true

i=0
while [ "$i" -lt 30 ]; do
  if ! lsof -nP -t -iTCP:1234 -sTCP:LISTEN >/dev/null 2>&1; then
    break
  fi
  i=$((i + 1))
  sleep 0.1
done

if lsof -nP -t -iTCP:1234 -sTCP:LISTEN >/dev/null 2>&1; then
  echo "Port 1234 is still in use before QEMU start." >&2
  exit 1
fi

# Start QEMU detached with GDB stub:
#   -s  open GDB stub on localhost:1234
#   -S  halt CPU at reset, wait for debugger to continue
/usr/bin/python3 - <<PY
import subprocess

cmd = [
  r"$QEMU_BIN",
  "-s", "-S", "-nographic",
  "-machine", "esp32s3",
  "-drive", r"file=$RESULT_BIN,if=mtd,format=raw",
  "-L", r"$QEMU_ROM_DIR",
]

with open(r"$LOG_FILE", "ab") as logf, open("/dev/null", "rb") as devnull:
  proc = subprocess.Popen(
    cmd,
    stdin=devnull,
    stdout=logf,
    stderr=subprocess.STDOUT,
    start_new_session=True,
    close_fds=True,
  )

with open(r"$PID_FILE", "w", encoding="ascii") as pidf:
  pidf.write(str(proc.pid))
PY

QEMU_PID=$(cat "$PID_FILE")

i=0
while [ "$i" -lt 50 ]; do
  if ! kill -0 "$QEMU_PID" 2>/dev/null; then
    cat "$LOG_FILE" >&2 || true
    exit 1
  fi

  LISTENER_PID=$(lsof -nP -t -iTCP:1234 -sTCP:LISTEN 2>/dev/null | head -n 1 || true)
  if [ -n "$LISTENER_PID" ] && [ "$LISTENER_PID" = "$QEMU_PID" ]; then
    echo "QEMU started (PID $QEMU_PID). Runtime output is written to: $LOG_FILE"
    exit 0
  fi

  i=$((i + 1))
  sleep 0.1
done

cat "$LOG_FILE" >&2 || true
echo "QEMU GDB stub on port 1234 did not become ready in time." >&2
exit 1
