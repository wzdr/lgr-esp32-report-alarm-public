#!/usr/bin/env bash
set -euo pipefail

WORKSPACE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LOG_FILE="$WORKSPACE_DIR/.vscode/qemu.log"
LINES="${1:-200}"

usage() {
  cat <<'EOF'
Usage:
  scripts/qemu_tail_log.sh [lines]

Description:
  Tails the workspace QEMU runtime log file.

Examples:
  scripts/qemu_tail_log.sh
  scripts/qemu_tail_log.sh 400
EOF
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  usage
  exit 0
fi

if [[ ! "$LINES" =~ ^[0-9]+$ ]]; then
  echo "Invalid line count: $LINES"
  usage
  exit 2
fi

if [[ ! -f "$LOG_FILE" ]]; then
  echo "QEMU log file not found yet: $LOG_FILE"
  echo "Start QEMU first, then run this command again."
  exit 1
fi

exec tail -n "$LINES" -F "$LOG_FILE"
