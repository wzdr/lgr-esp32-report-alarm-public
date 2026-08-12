#!/usr/bin/env bash
set -euo pipefail

PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEFAULT_QEMU_BIN="/Users/macwz/MyDocuments/RUST_Development/ESPRESSIF_QEMU/qemu/build/qemu-system-xtensa-unsigned"
QEMU_BIN="${QEMU_BIN:-$DEFAULT_QEMU_BIN}"
BIN_NAME="$(sed -n 's/^name = "\([^"]*\)"$/\1/p' "$PROJECT_ROOT/Cargo.toml" | head -n1)"
ELF_PATH="$PROJECT_ROOT/target/xtensa-esp32s3-espidf/debug/$BIN_NAME"
FLASH_IMAGE="$PROJECT_ROOT/flash_image_s3.bin"
CARGO_FEATURES="${CARGO_FEATURES:-}"
QEMU_SDKCONFIG_DEFAULTS="${QEMU_SDKCONFIG_DEFAULTS:-sdkconfig.qemu.defaults}"
MANAGED_IDF_ROOT="$PROJECT_ROOT/.embuild/espressif/esp-idf"
MANAGED_IDF_PATH="$PROJECT_ROOT/.embuild/espressif/esp-idf/v5.2.3"

if [[ -z "$BIN_NAME" ]]; then
  echo "Could not determine binary name from Cargo.toml"
  exit 2
fi

if [[ ! -x "$QEMU_BIN" ]]; then
  echo "QEMU binary not found or not executable: $QEMU_BIN"
  echo "Set QEMU_BIN to the correct path and retry."
  exit 2
fi

if ! command -v espflash >/dev/null 2>&1; then
  echo "espflash not found in PATH"
  exit 2
fi

cd "$PROJECT_ROOT"

if [[ -d "$MANAGED_IDF_PATH" ]]; then
  echo "[0/3] Validating managed ESP-IDF checkout"

  if ! git -C "$MANAGED_IDF_PATH" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    echo "Managed ESP-IDF git metadata is broken. Removing managed ESP-IDF for a clean re-fetch..."
    rm -rf "$MANAGED_IDF_ROOT"
  else
    echo "[0/3] Ensuring managed ESP-IDF submodules are initialized"
    if ! git -C "$MANAGED_IDF_PATH" submodule update --init --recursive; then
      echo "Managed ESP-IDF submodule state is inconsistent. Removing managed ESP-IDF for a clean re-fetch..."
      rm -rf "$MANAGED_IDF_ROOT"
    fi
  fi
fi

echo "[1/3] Building sanity app for ESP32-S3"
build_cmd=(cargo build --target xtensa-esp32s3-espidf)

if [[ -f "$PROJECT_ROOT/$QEMU_SDKCONFIG_DEFAULTS" ]]; then
  build_cmd+=(--config "env.ESP_IDF_SDKCONFIG_DEFAULTS=\"$QEMU_SDKCONFIG_DEFAULTS\"")
  echo "Using QEMU sdkconfig defaults: $QEMU_SDKCONFIG_DEFAULTS"
fi

if [[ -n "$CARGO_FEATURES" ]]; then
  echo "Using Cargo features: $CARGO_FEATURES"
  build_cmd+=(--features "$CARGO_FEATURES")
fi

"${build_cmd[@]}"

if [[ ! -f "$ELF_PATH" ]]; then
  echo "Expected ELF not found: $ELF_PATH"
  exit 2
fi

echo "[2/3] Creating merged flash image"
espflash save-image \
  --chip esp32s3 \
  --merge \
  --flash-size 8mb \
  "$ELF_PATH" \
  "$FLASH_IMAGE"

echo "Flash image size:"
ls -lh "$FLASH_IMAGE"

echo "[3/3] Launching ESP32-S3 QEMU"
echo "Quit with Ctrl+A, then X (QEMU console escape sequence in -nographic mode)."
"$QEMU_BIN" \
  -nographic \
  -machine esp32s3 \
  -drive file="$FLASH_IMAGE",if=mtd,format=raw
