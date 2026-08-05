#!/usr/bin/env bash
set -euo pipefail

WORKSPACE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
QEMU_START_SCRIPT="$WORKSPACE_DIR/.vscode/qemu-start.sh"
SAMPLE_SCRIPT="$WORKSPACE_DIR/sample_qemu_gpio_events.txt"

choice="${1:-}"

if [[ -z "$choice" ]]; then
  echo "Missing GPIO script choice argument."
  exit 2
fi

case "$choice" in
  __sample__)
    script_path="$SAMPLE_SCRIPT"
    ;;
  __prompt__)
    read -r -p "Enter GPIO script file path: " script_path
    ;;
  *)
    script_path="$choice"
    ;;
esac

# Accept paths pasted with surrounding quotes and/or extra whitespace.
script_path="$(printf '%s' "$script_path" | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')"
case "$script_path" in
  \"*\")
    script_path="${script_path#\"}"
    script_path="${script_path%\"}"
    ;;
  \'*\')
    script_path="${script_path#\'}"
    script_path="${script_path%\'}"
    ;;
esac

if [[ "$script_path" == "~/"* ]]; then
  script_path="$HOME/${script_path#~/}"
fi

if [[ -z "${script_path:-}" ]]; then
  echo "No GPIO script path provided."
  exit 2
fi

if [[ ! -f "$script_path" ]]; then
  echo "GPIO script file not found: $script_path"
  exit 2
fi

if [[ ! -x "$QEMU_START_SCRIPT" ]]; then
  echo "QEMU start script not found or not executable: $QEMU_START_SCRIPT"
  exit 2
fi

export QEMU_CARGO_FEATURES="qemu_gpio_compat"
export QEMU_GPIO_SCRIPT_FILE="$script_path"

echo "Using GPIO script file: $QEMU_GPIO_SCRIPT_FILE"

a="$QEMU_START_SCRIPT"
exec "$a"
