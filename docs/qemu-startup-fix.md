# QEMU Startup Fix for ESP32-S3

## Problem

ESP32-S3 QEMU used to stall during ESP-IDF startup before `app_main()` or Rust `main()`.

The hang was in the ADC self-calibration path:

- `do_global_ctors()`
- `adc_hw_calibration()`
- `adc_calc_hw_calibration_code()`
- `adc_hal_self_calibration()`
- `adc_oneshot_ll_get_event()`

In QEMU, that ADC event never completed.

## Fix

Two changes were required:

1. Skip ADC self-calibration during local QEMU startup.
2. Force `esp-idf-sys` to rebuild so the patch is included.

## Result

After the fix, QEMU startup reaches:

- `do_secondary_init()`
- `esp_startup_start_app()`
- `main_task()`
- `app_main()`
- the Rust `main()` function in `src/main.rs`

## Notes

- For local QEMU debugging on ESP32-S3 only.
- Reapply if the managed ESP-IDF tree is refreshed.
