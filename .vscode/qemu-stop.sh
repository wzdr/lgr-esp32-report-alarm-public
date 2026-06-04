#!/bin/sh

set -eu

WORKSPACE_DIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PID_FILE="$WORKSPACE_DIR/.vscode/qemu.pid"

if [ -f "$PID_FILE" ]; then
  QEMU_PID=$(cat "$PID_FILE" 2>/dev/null || true)
  if [ -n "${QEMU_PID:-}" ] && kill -0 "$QEMU_PID" 2>/dev/null; then
    kill "$QEMU_PID" 2>/dev/null || true
  fi
  rm -f "$PID_FILE"
fi

pkill -x qemu-system-xtensa-unsigned >/dev/null 2>&1 || true

# Also clear any stale listener on the QEMU gdbstub port.
for pid in $(lsof -nP -t -iTCP:1234 -sTCP:LISTEN 2>/dev/null || true); do
  kill "$pid" 2>/dev/null || true
done
