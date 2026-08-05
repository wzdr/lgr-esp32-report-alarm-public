#!/usr/bin/env bash
set -euo pipefail

PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BASE_RUNNER="$PROJECT_ROOT/scripts/run_qemu_s3_logged.sh"

usage() {
  cat <<'EOF'
Usage:
  scripts/run_qemu_s3_with_gpio_script.sh <script-file>

Description:
  Runs ESP32-S3 QEMU in qemu_gpio_compat mode and injects GPIO events
  from the provided script file via QEMU_GPIO_SCRIPT_FILE.
  This wrapper uses the logged runner and writes a timestamped log file
  under .vscode/qemu-runs/.

Script format (one per line and/or comma-separated):
  <time> <unit> Gpio(<pin>) <HIGH|LOW>

Example:
  scripts/run_qemu_s3_with_gpio_script.sh /tmp/qemu_gpio_events.txt
EOF
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  usage
  exit 0
fi

if [[ $# -ne 1 ]]; then
  usage
  exit 2
fi

SCRIPT_FILE="$1"

if [[ ! -f "$SCRIPT_FILE" ]]; then
  echo "GPIO script file not found: $SCRIPT_FILE"
  exit 2
fi

if [[ ! -x "$BASE_RUNNER" ]]; then
  echo "Base runner missing or not executable: $BASE_RUNNER"
  exit 2
fi

exec "$BASE_RUNNER" "$SCRIPT_FILE"
