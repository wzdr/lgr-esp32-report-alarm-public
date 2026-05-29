# Sensor Activity Regression Checklist

Purpose:

- Validate sensor activity bitmask behavior across board variants after GPIO or timing changes.

## Build Modes

- Normal build (diagnostics off):
  - `cargo build`
- Diagnostics build (extra timer/counter logs enabled):
  - `cargo build --features activity_diagnostics`

## Preconditions

- Board flashed with current firmware.
- Alarm input and sensor inputs wired as expected.
- For noise-focused checks, leave sensor inputs open exactly as used in production tests.

## Test A: No Sensor Trigger -> Indicator Must Stay 0x00

1. Restart firmware.
2. Do not trigger any sensor input.
3. Trigger alarm input HIGH, then LOW.
4. Verify log contains `Sensor activity indicator: 0x00`.

Expected:

- Indicator remains `0x00`.
- No sensor bit is set.

## Test B: Sensor6 Trigger -> Bit7 Set, Then Clears

1. Trigger GPIO6 HIGH then LOW.
2. Trigger alarm input and verify `Sensor activity indicator: 0x80`.
3. Wait at least 70 seconds with no further sensor trigger.
4. Trigger alarm input again.

Expected:

- First alarm log shows `0x80`.
- Later alarm log shows `0x00` after timeout window expires.

## Test C: Startup Transient Filtering

1. Restart firmware.
2. Observe logs for the first 500 ms.

Expected:

- Any startup edges are logged as ignored during startup window.
- No sensor activity bit should be set from ignored edges.

## Optional Diagnostic Checks (feature enabled)

When built with `activity_diagnostics`:

- Confirm `Activity diagnostics: sensor6_counter=..., timer_ticks=...` appears on alarm activation.
- Confirm `timer_ticks` increases roughly 1 per second.
- Confirm `sensor6_counter` decays to 0 without retriggers.

## Pass Criteria

- Tests A, B, and C pass on all supported board variants:
  - XiaoEsp32S3
  - WaveshareEsp32S3Zero
  - Esp32C6DevkitC1
