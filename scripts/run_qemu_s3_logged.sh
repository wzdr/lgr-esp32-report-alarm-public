#!/usr/bin/env bash
set -euo pipefail

PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BASE_RUNNER="$PROJECT_ROOT/scripts/run_qemu_s3.sh"
LOG_DIR="$PROJECT_ROOT/.vscode/qemu-runs"
TIMESTAMP="$(date -u +%Y%m%dT%H%M%SZ)"
LOG_FILE="$LOG_DIR/qemu-s3-$TIMESTAMP.log"

usage() {
  cat <<'EOF'
Usage:
  scripts/run_qemu_s3_logged.sh [gpio-script-file]

Description:
  Runs ESP32-S3 QEMU and writes a timestamped run log to:
    .vscode/qemu-runs/qemu-s3-<UTC timestamp>.log

If gpio-script-file is provided, qemu_gpio_compat is enabled and
QEMU_GPIO_SCRIPT_FILE is exported before launching QEMU.
EOF
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  usage
  exit 0
fi

if [[ $# -gt 1 ]]; then
  usage
  exit 2
fi

if [[ ! -x "$BASE_RUNNER" ]]; then
  echo "Base runner missing or not executable: $BASE_RUNNER"
  exit 2
fi

if [[ $# -eq 1 ]]; then
  SCRIPT_FILE="$1"
  if [[ ! -f "$SCRIPT_FILE" ]]; then
    echo "GPIO script file not found: $SCRIPT_FILE"
    exit 2
  fi

  if [[ -z "${CARGO_FEATURES:-}" ]]; then
    export CARGO_FEATURES="qemu_gpio_compat"
  elif [[ " ${CARGO_FEATURES} " != *" qemu_gpio_compat "* ]]; then
    export CARGO_FEATURES="${CARGO_FEATURES} qemu_gpio_compat"
  fi

  unset QEMU_GPIO_SCRIPT || true
  export QEMU_GPIO_SCRIPT_FILE="$SCRIPT_FILE"
  echo "Using GPIO script file: $QEMU_GPIO_SCRIPT_FILE"
  echo "Using CARGO_FEATURES: $CARGO_FEATURES"
fi

mkdir -p "$LOG_DIR"

echo "QEMU run log: $LOG_FILE"

echo "--- QEMU run started at $(date -u +%Y-%m-%dT%H:%M:%SZ) ---" | tee "$LOG_FILE"

set +e
"$BASE_RUNNER" 2>&1 | tee -a "$LOG_FILE"
run_exit=${PIPESTATUS[0]}
set -e

echo "--- QEMU run finished at $(date -u +%Y-%m-%dT%H:%M:%SZ) (exit=$run_exit) ---" | tee -a "$LOG_FILE"
echo "Saved QEMU log: $LOG_FILE"

exit "$run_exit"
