#!/usr/bin/env bash
set -euo pipefail

PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LOGGED_RUNNER="$PROJECT_ROOT/scripts/run_qemu_s3_logged.sh"
SAMPLE_GPIO_SCRIPT="$PROJECT_ROOT/sample_qemu_gpio_events.txt"

usage() {
  cat <<'EOF'
Usage:
  scripts/run_qemu_s3_logged_prompt.sh

Description:
  Interactive prompt for logged ESP32-S3 QEMU runs.
  Options:
    1) Use sample gpio event file
    2) Enter custom gpio script path
    3) Run without gpio script
    4) Cancel
EOF
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  usage
  exit 0
fi

if [[ $# -ne 0 ]]; then
  usage
  exit 2
fi

if [[ ! -x "$LOGGED_RUNNER" ]]; then
  echo "Missing or non-executable runner: $LOGGED_RUNNER"
  exit 2
fi

echo "Select GPIO script option:"
echo "  1) Use sample gpio event file"
echo "  2) Enter custom gpio script path"
echo "  3) Run without gpio script"
echo "  4) Cancel"
read -r -p "Choice [1-4]: " choice

case "$choice" in
  1)
    if [[ ! -f "$SAMPLE_GPIO_SCRIPT" ]]; then
      echo "Sample script not found: $SAMPLE_GPIO_SCRIPT"
      exit 2
    fi
    echo "Using sample gpio event file: $SAMPLE_GPIO_SCRIPT"
    exec "$LOGGED_RUNNER" "$SAMPLE_GPIO_SCRIPT"
    ;;
  2)
    read -r -p "Enter gpio script file path: " custom_path
    if [[ -z "$custom_path" ]]; then
      echo "No path entered. Aborting."
      exit 2
    fi
    if [[ ! -f "$custom_path" ]]; then
      echo "GPIO script file not found: $custom_path"
      exit 2
    fi
    exec "$LOGGED_RUNNER" "$custom_path"
    ;;
  3)
    exec "$LOGGED_RUNNER"
    ;;
  4)
    echo "Canceled."
    exit 0
    ;;
  *)
    echo "Invalid choice: $choice"
    exit 2
    ;;
esac
