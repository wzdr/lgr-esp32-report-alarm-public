#!/bin/sh

set -eu

WORKSPACE_DIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PID_FILE="$WORKSPACE_DIR/.vscode/qemu.pid"

if [ -f "$PID_FILE" ]; then
  QEMU_PID=$(cat "$PID_FILE" 2>/dev/null || true)
  if [ -n "${QEMU_PID:-}" ] && kill -0 "$QEMU_PID" 2>/dev/null; then
    # Verify the PID is our expected qemu binary before killing it.
    # Use ps to get the command name; on macOS `ps -p <pid> -o comm=` returns the executable name/path.
    QEMU_CMD_NAME=$(ps -p "$QEMU_PID" -o comm= 2>/dev/null | tr -d '\n' || true)
    if [ -n "$QEMU_CMD_NAME" ] && echo "$QEMU_CMD_NAME" | grep -q "qemu-system-xtensa-unsigned"; then
      kill "$QEMU_PID" 2>/dev/null || true
    else
      echo "PID $QEMU_PID does not appear to be qemu-system-xtensa-unsigned; skipping kill." >&2
    fi
  fi
  rm -f "$PID_FILE"
fi
## Do NOT use pkill or blanket port kills here; killing unrelated QEMU instances
## or services listening on the GDB port can interrupt other workflows.
## If manual cleanup is required, inspect processes with `ps`/`lsof` and remove as needed.
