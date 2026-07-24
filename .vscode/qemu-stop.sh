#!/bin/sh

set -eu

WORKSPACE_DIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PID_FILE="$WORKSPACE_DIR/.vscode/qemu.pid"
GDB_PORT="${QEMU_GDB_PORT:-3334}"

is_qemu_listener() {
  pid="$1"
  cmdline=$(ps -p "$pid" -o args= 2>/dev/null | tr -d '\n' || true)
  [ -n "$cmdline" ] || return 1

  case "$cmdline" in
    *qemu-system-xtensa*|*qemu-system-xtensa-unsigned*|*qemu-system-riscv32*|*qemu-system-riscv32-unsigned*)
      return 0
      ;;
  esac
  return 1
}

if [ -f "$PID_FILE" ]; then
  QEMU_PID=$(cat "$PID_FILE" 2>/dev/null || true)
  if [ -n "${QEMU_PID:-}" ] && kill -0 "$QEMU_PID" 2>/dev/null; then
    if is_qemu_listener "$QEMU_PID"; then
      kill "$QEMU_PID" 2>/dev/null || true
    else
      echo "PID $QEMU_PID does not appear to be an expected qemu-system process; skipping kill." >&2
    fi
  fi
  rm -f "$PID_FILE"
fi

if command -v lsof >/dev/null 2>&1; then
  PIDS=$(lsof -tiTCP:"$GDB_PORT" -sTCP:LISTEN 2>/dev/null || true)
  if [ -n "${PIDS:-}" ]; then
    for pid in $PIDS; do
      if is_qemu_listener "$pid"; then
        kill "$pid" 2>/dev/null || true
      fi
    done
  fi
fi
## Do NOT use pkill or blanket port kills here; killing unrelated QEMU instances
## or services listening on the GDB port can interrupt other workflows.
## If manual cleanup is required, inspect processes with `ps`/`lsof` and remove as needed.
