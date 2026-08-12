#!/usr/bin/env bash
set -euo pipefail

WORKSPACE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
STOP_SCRIPT="$WORKSPACE_DIR/.vscode/qemu-stop.sh"
CHECK_ONLY=0

usage() {
  cat <<'EOF'
Usage:
  scripts/qemu_ensure_stopped.sh [--check-only]

Description:
  Ensures ESP32-S3 QEMU processes from this workspace are not running.
  It first invokes .vscode/qemu-stop.sh, then scans for any leftover
  qemu-system process tied to this workspace's flash image paths and
  terminates them safely.

Options:
  --check-only   Only report matching processes, do not terminate.
EOF
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  usage
  exit 0
fi

if [[ "${1:-}" == "--check-only" ]]; then
  CHECK_ONLY=1
elif [[ $# -gt 0 ]]; then
  usage
  exit 2
fi

if [[ $CHECK_ONLY -eq 0 && -x "$STOP_SCRIPT" ]]; then
  "$STOP_SCRIPT" || true
fi

collect_qemu_pids() {
  local ps_out pid cmd
  ps_out=$(ps ax -o pid= -o args=)
  while IFS= read -r line; do
    pid="${line%% *}"
    cmd="${line#* }"

    case "$cmd" in
      *qemu-system-xtensa*|*qemu-system-xtensa-unsigned*) ;;
      *)
        continue
        ;;
    esac

    case "$cmd" in
      *"-machine esp32s3"*) ;;
      *)
        continue
        ;;
    esac

    case "$cmd" in
      *"$WORKSPACE_DIR/flash_image_s3.bin"*|*"$WORKSPACE_DIR/.vscode/result.bin"*)
        printf '%s\n' "$pid"
        ;;
    esac
  done <<<"$ps_out"
}

join_pids_csv() {
  tr '\n' ',' | sed 's/,$//'
}

join_pids_space() {
  tr '\n' ' ' | sed 's/  */ /g; s/^ //; s/ $//'
}

qemu_pids="$(collect_qemu_pids || true)"

if [[ -z "$qemu_pids" ]]; then
  echo "No workspace ESP32-S3 QEMU processes are active."
  exit 0
fi

if [[ $CHECK_ONLY -eq 1 ]]; then
  qemu_pids_space="$(printf '%s\n' "$qemu_pids" | join_pids_space)"
  qemu_pids_csv="$(printf '%s\n' "$qemu_pids" | join_pids_csv)"
  echo "Found active workspace ESP32-S3 QEMU process(es): $qemu_pids_space"
  ps -p "$qemu_pids_csv" -o pid=,etime=,args=
  exit 1
fi

qemu_pids_space="$(printf '%s\n' "$qemu_pids" | join_pids_space)"
echo "Stopping workspace ESP32-S3 QEMU process(es): $qemu_pids_space"
while IFS= read -r pid; do
  [[ -n "$pid" ]] || continue
  kill "$pid" 2>/dev/null || true
done <<<"$qemu_pids"

sleep 1

still_running="$(collect_qemu_pids || true)"
if [[ -n "$still_running" ]]; then
  still_running_space="$(printf '%s\n' "$still_running" | join_pids_space)"
  echo "Force-stopping stubborn process(es): $still_running_space"
  while IFS= read -r pid; do
    [[ -n "$pid" ]] || continue
    kill -9 "$pid" 2>/dev/null || true
  done <<<"$still_running"
fi

remaining="$(collect_qemu_pids || true)"
if [[ -n "$remaining" ]]; then
  remaining_space="$(printf '%s\n' "$remaining" | join_pids_space)"
  remaining_csv="$(printf '%s\n' "$remaining" | join_pids_csv)"
  echo "Some workspace QEMU process(es) are still active: $remaining_space" >&2
  ps -p "$remaining_csv" -o pid=,etime=,args= || true
  exit 1
fi

echo "QEMU cleanup complete. No workspace ESP32-S3 QEMU processes remain."
