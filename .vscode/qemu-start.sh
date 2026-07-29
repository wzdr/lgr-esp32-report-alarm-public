#!/bin/sh

set -eu

WORKSPACE_DIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PID_FILE="$WORKSPACE_DIR/.vscode/qemu.pid"
LOG_FILE="$WORKSPACE_DIR/.vscode/qemu.log"
FIRMWARE_ELF="$WORKSPACE_DIR/.vscode/firmware.elf"
RESULT_BIN="$WORKSPACE_DIR/.vscode/result.bin"
IDF_PYTHON="${IDF_PYTHON:-$(command -v python3 || true)}"
GDB_PORT="${QEMU_GDB_PORT:-3334}"
MCU="${QEMU_MCU:-esp32s3}"

BIN_NAME="$(sed -n 's/^name = "\([^"]*\)"$/\1/p' "$WORKSPACE_DIR/Cargo.toml" | head -n1)"

case "$MCU" in
  esp32s3)
    CARGO_TARGET="xtensa-esp32s3-espidf"
    ESPFLASH_CHIP="esp32s3"
    QEMU_MACHINE="esp32s3"
    QEMU_BIN_NAMES="qemu-system-xtensa-unsigned qemu-system-xtensa"
    QEMU_FEATURES="${QEMU_CARGO_FEATURES:-}"
    ;;
  esp32c6)
    CARGO_TARGET="riscv32imac-esp-espidf"
    ESPFLASH_CHIP="esp32c6"
    QEMU_MACHINE="esp32c6"
    QEMU_BIN_NAMES="qemu-system-riscv32-unsigned qemu-system-riscv32"
    QEMU_FEATURES="${QEMU_CARGO_FEATURES:-}"
    ;;
  *)
    echo "Unsupported MCU '$MCU'. Use esp32s3 or esp32c6." >&2
    exit 2
    ;;
esac

ELF_PATH="$WORKSPACE_DIR/target/$CARGO_TARGET/debug/$BIN_NAME"

find_qemu_bin() {
  for root in \
    "${QEMU_TOOL_DIR_HINT:-}" \
    "$HOME/.espressif/tools/qemu-xtensa" \
    "$HOME/.espressif/tools/qemu-riscv32" \
    "${IDF_TOOLS_PATH:-}/tools/qemu-xtensa" \
    "${IDF_TOOLS_PATH:-}/tools/qemu-riscv32"
  do
    [ -n "$root" ] || continue
    [ -d "$root" ] || continue
    for name in $QEMU_BIN_NAMES; do
      candidate=$(find "$root" -type f -name "$name" 2>/dev/null | sort | tail -n1 || true)
      [ -n "$candidate" ] || continue
      if [ -x "$candidate" ]; then
        echo "$candidate"
        return 0
      fi
    done
  done

  for name in $QEMU_BIN_NAMES; do
    candidate=$(command -v "$name" 2>/dev/null || true)
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
      echo "$candidate"
      return 0
    fi
  done

  return 1
}

QEMU_BIN="${QEMU_BIN:-$(find_qemu_bin || true)}"
if [ -z "$QEMU_BIN" ] || [ ! -x "$QEMU_BIN" ]; then
  echo "QEMU binary not found for MCU '$MCU'." >&2
  exit 127
fi

if [ -z "$IDF_PYTHON" ]; then
  echo "python3 not found in PATH." >&2
  exit 127
fi

if [ -f "$HOME/export-esp.sh" ]; then
  # shellcheck disable=SC1090
  . "$HOME/export-esp.sh"
fi

# Keep ESP-IDF paths stable across runs.
ESP_IDF_TOOLS_INSTALL_DIR="${ESP_IDF_TOOLS_INSTALL_DIR:-global}"
export ESP_IDF_TOOLS_INSTALL_DIR

if [ -z "${IDF_TOOLS_PATH:-}" ]; then
  IDF_TOOLS_PATH="$HOME/.espressif"
fi
export IDF_TOOLS_PATH

if [ -z "${IDF_PATH:-}" ] || [ ! -d "${IDF_PATH:-}/components" ]; then
  if [ -d "$HOME/.espressif/esp-idf/v5.2.3/components" ]; then
    IDF_PATH="$HOME/.espressif/esp-idf/v5.2.3"
    export IDF_PATH
  fi
fi

if [ -z "${QEMU_ROM_DIR:-}" ]; then
  if [ -d "$(dirname "$QEMU_BIN")/../share/qemu" ]; then
    QEMU_ROM_DIR="$(CDPATH= cd -- "$(dirname "$QEMU_BIN")/../share/qemu" && pwd)"
  elif [ -d "/usr/share/qemu" ]; then
    QEMU_ROM_DIR="/usr/share/qemu"
  else
    QEMU_ROM_DIR=""
  fi
fi

if [ -z "$QEMU_ROM_DIR" ] || [ ! -d "$QEMU_ROM_DIR" ]; then
  echo "QEMU ROM directory not found. Set QEMU_ROM_DIR." >&2
  exit 127
fi

cd "$WORKSPACE_DIR"
rm -f "$LOG_FILE"

BUILD_STAMP_TIME=$(date -u +"%Y-%m-%dT%H:%M:%SZ")
BUILD_STAMP_SHA=$(git -C "$WORKSPACE_DIR" rev-parse --short HEAD 2>/dev/null || echo "nogit")
BUILD_ERR_LOG="$WORKSPACE_DIR/.vscode/qemu-build.err.log"
BUILD_OUT_LOG="$WORKSPACE_DIR/.vscode/qemu-build.out.log"

clean_stale_esp_idf_sys_cache() {
  current_idf_root="${IDF_PATH:-}"
  current_bootloader_src=""
  if [ -n "$current_idf_root" ]; then
    current_bootloader_src="$current_idf_root/components/bootloader/subproject"
  fi

  for build_root in "$WORKSPACE_DIR"/target/"$CARGO_TARGET"/debug/build/esp-idf-sys-*; do
    [ -d "$build_root" ] || continue

    cache_main="$build_root/out/build/CMakeCache.txt"
    cache_boot="$build_root/out/build/bootloader/CMakeCache.txt"

    stale=0

    if [ -n "$current_idf_root" ]; then
      cached_idf_main=""
      cached_idf_boot=""
      cached_bootloader_src=""

      if [ -f "$cache_main" ]; then
        cached_idf_main=$(sed -n 's/^IDF_PATH:PATH=//p' "$cache_main" | head -n1)
      fi
      if [ -f "$cache_boot" ]; then
        cached_idf_boot=$(sed -n 's/^IDF_PATH:PATH=//p' "$cache_boot" | head -n1)
        cached_bootloader_src=$(sed -n 's/^CMAKE_HOME_DIRECTORY:INTERNAL=//p' "$cache_boot" | head -n1)
      fi

      if [ -n "$cached_idf_main" ] && [ "$cached_idf_main" != "$current_idf_root" ]; then
        stale=1
      fi
      if [ -n "$cached_idf_boot" ] && [ "$cached_idf_boot" != "$current_idf_root" ]; then
        stale=1
      fi
      if [ -n "$cached_bootloader_src" ] && [ -n "$current_bootloader_src" ] && [ "$cached_bootloader_src" != "$current_bootloader_src" ]; then
        stale=1
      fi
    fi

    # Extra guard for older cache formats.
    if [ "$stale" -eq 0 ]; then
      if [ -f "$cache_main" ] && grep -q '/.embuild/espressif/esp-idf/' "$cache_main" 2>/dev/null && [ -n "$current_idf_root" ] && ! echo "$current_idf_root" | grep -q '/.embuild/espressif/esp-idf/'; then
        stale=1
      fi
      if [ -f "$cache_main" ] && grep -q '/\.espressif/esp-idf/' "$cache_main" 2>/dev/null && [ -n "$current_idf_root" ] && ! echo "$current_idf_root" | grep -q '/\.espressif/esp-idf/'; then
        stale=1
      fi
    fi

    if [ "$stale" -eq 1 ]; then
      echo "Removing stale esp-idf-sys cache: $build_root" >&2
      rm -rf "$build_root"
    fi
  done
}

build_with_retry() {
  build_cmd="$1"

  clean_stale_esp_idf_sys_cache

  if eval "$build_cmd"; then
    return 0
  fi

  echo "Cargo build failed. Capturing verbose diagnostics..." >&2
  rm -f "$BUILD_OUT_LOG" "$BUILD_ERR_LOG"
  if ! eval "$build_cmd -vv" >"$BUILD_OUT_LOG" 2>"$BUILD_ERR_LOG"; then
    # Retry once after a stale esp-idf-sys cache failure.
    if grep -qiE 'cmake|esp-idf-sys|build script failed' "$BUILD_ERR_LOG"; then
      echo "Detected CMake/esp-idf-sys failure; cleaning esp-idf-sys build cache and retrying once..." >&2
      find "$WORKSPACE_DIR/target/$CARGO_TARGET/debug/build" -maxdepth 1 -type d -name 'esp-idf-sys-*' -exec rm -rf {} + 2>/dev/null || true
      if eval "$build_cmd"; then
        return 0
      fi
    fi

    echo "--- qemu-build.err.log (last 160 lines) ---" >&2
    tail -n 160 "$BUILD_ERR_LOG" >&2 || true
    echo "Full logs: $BUILD_OUT_LOG and $BUILD_ERR_LOG" >&2
    return 1
  fi

  return 0
}

if [ "$MCU" = "esp32s3" ] && [ -f "$WORKSPACE_DIR/sdkconfig.qemu.defaults" ]; then
  if [ -n "$QEMU_FEATURES" ]; then
    build_cmd="cargo build --target \"$CARGO_TARGET\" --features \"$QEMU_FEATURES\" --config \"env.MCU=\\\"$MCU\\\"\" --config 'env.ESP_IDF_SDKCONFIG_DEFAULTS=\"sdkconfig.qemu.defaults\"'"
  else
    build_cmd="cargo build --target \"$CARGO_TARGET\" --config \"env.MCU=\\\"$MCU\\\"\" --config 'env.ESP_IDF_SDKCONFIG_DEFAULTS=\"sdkconfig.qemu.defaults\"'"
  fi
else
  if [ -n "$QEMU_FEATURES" ]; then
    build_cmd="cargo build --target \"$CARGO_TARGET\" --features \"$QEMU_FEATURES\" --config \"env.MCU=\\\"$MCU\\\"\""
  else
    build_cmd="cargo build --target \"$CARGO_TARGET\" --config \"env.MCU=\\\"$MCU\\\"\""
  fi
fi

if [ "$MCU" = "esp32s3" ]; then
  # Force esp-idf-sys rebuild so local IDF patches are picked up.
  find "$WORKSPACE_DIR/target/$CARGO_TARGET/debug/build" -maxdepth 1 -type d -name 'esp-idf-sys-*' -exec rm -rf {} + 2>/dev/null || true
fi

build_with_retry "$build_cmd"

if [ ! -f "$ELF_PATH" ]; then
  echo "Expected ELF not found: $ELF_PATH" >&2
  exit 1
fi

rm -f "$FIRMWARE_ELF"
cp "$ELF_PATH" "$FIRMWARE_ELF"

espflash save-image \
  --chip "$ESPFLASH_CHIP" \
  --merge \
  --flash-size 8mb \
  "$ELF_PATH" \
  "$RESULT_BIN"

RESULT_BIN_SIZE=$(wc -c < "$RESULT_BIN" | tr -d ' ')

{
  echo "=== QEMU START GUARD ==="
  echo "build_time_utc=$BUILD_STAMP_TIME"
  echo "git_sha_short=$BUILD_STAMP_SHA"
  echo "mcu=$MCU"
  echo "cargo_target=$CARGO_TARGET"
  echo "qemu_machine=$QEMU_MACHINE"
  echo "qemu_bin=$QEMU_BIN"
  echo "result_bin_size_bytes=$RESULT_BIN_SIZE"
  echo "elf_path=$ELF_PATH"
  echo "firmware_elf=$FIRMWARE_ELF"
  echo "========================"
} >> "$LOG_FILE"

"$WORKSPACE_DIR/.vscode/qemu-stop.sh" >/dev/null 2>&1 || true

i=0
while [ "$i" -lt 30 ]; do
  if ! lsof -nP -t -iTCP:"$GDB_PORT" -sTCP:LISTEN >/dev/null 2>&1; then
    break
  fi
  i=$((i + 1))
  sleep 0.1
done

if lsof -nP -t -iTCP:"$GDB_PORT" -sTCP:LISTEN >/dev/null 2>&1; then
  echo "Port $GDB_PORT is still in use before QEMU start." >&2
  exit 1
fi

"$IDF_PYTHON" - <<PY
import subprocess

cmd = [
  r"$QEMU_BIN",
  "-gdb", "tcp:127.0.0.1:$GDB_PORT", "-S", "-nographic",
  "-machine", "$QEMU_MACHINE",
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

  LISTENER_PID=$(lsof -nP -t -iTCP:"$GDB_PORT" -sTCP:LISTEN 2>/dev/null | head -n1 || true)
  if [ -n "$LISTENER_PID" ] && [ "$LISTENER_PID" = "$QEMU_PID" ]; then
    echo "QEMU started (PID $QEMU_PID) with GDB stub on port $GDB_PORT."
    echo "Runtime output is written to: \".vscode/qemu.log\"."
    echo "To monitor the log file in real-time, enter: 'tail -f .vscode/qemu.log' in another terminal.\n"
    exit 0
  fi

  i=$((i + 1))
  sleep 0.1
done

cat "$LOG_FILE" >&2 || true
echo "QEMU GDB stub on port $GDB_PORT did not become ready in time." >&2
exit 1
