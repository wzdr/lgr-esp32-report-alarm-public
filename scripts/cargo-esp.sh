#!/usr/bin/env bash
set -euo pipefail

# Change this single default when you want a different chip by default.
DEFAULT_CHIP="esp32c6"

chip="${DEFAULT_CHIP}"
if [[ "${1:-}" == "esp32c6" || "${1:-}" == "esp32s3" ]]; then
  chip="$1"
  shift
fi

case "$chip" in
  esp32c6)
    target="riscv32imac-esp-espidf"
    mcu="esp32c6"
    ;;
  esp32s3)
    target="xtensa-esp32s3-espidf"
    mcu="esp32s3"
    ;;
  *)
    echo "Unsupported chip: $chip"
    echo "Use esp32c6 or esp32s3"
    exit 2
    ;;
esac

if [[ $# -eq 0 ]]; then
  set -- build
fi

echo "chip=$chip target=$target mcu=$mcu"
exec env MCU="$mcu" CARGO_BUILD_TARGET="$target" cargo "$@"
