# Design

## Overview

This firmware monitors one alarm input and up to six sensor inputs, keeps a short-lived activity record for the sensors, and converts the resulting state into an LED blink pattern. The main loop owns the high-level orchestration, while the GPIO layer hides whether inputs come from real ESP-IDF hardware drivers or from a QEMU script-backed compatibility path.

```mermaid
flowchart TD
    AlarmPin[Alarm input GPIO] --> MainLoop[main loop]
    SensorPins[Async sensor GPIO threads] --> Activity[SensorActivityState]
    Activity --> MainLoop
    MainLoop --> LedState[BlinkLedState]
    LedState --> BlinkTask[LED blink task]
    QemuScript[Embedded or env-provided QEMU GPIO script] --> QemuInput[QEMU AlarmInput impl]
    QemuInput --> MainLoop
```

## High-Level Architecture

- Startup initializes logging, selects a board-specific LED driver, constructs the alarm input, seeds the shared app and LED state, starts the LED task, starts the sensor activity timer, and then starts the async GPIO monitor for sensor inputs: [src/main.rs#L125-L176](src/main.rs#L125-L176).
- The main loop has two responsibilities: consume sensor edge events and refresh the alarm state roughly every 10 ms: [src/main.rs#L180-L245](src/main.rs#L180-L245).
- Sensor edges are captured in per-pin worker threads created by `spawn_async_gpio_monitor`, then debounced and forwarded over a channel to the main loop: [src/async_gpio.rs#L28-L118](src/async_gpio.rs#L28-L118).
- LED output is split from application logic. The shared `BlinkLedState` selects a blink code, and `spawn_blink_task` turns that code into real GPIO or WS2812 output on hardware builds: [src/blink_led.rs#L85-L131](src/blink_led.rs#L85-L131), [src/blink_led.rs#L160-L270](src/blink_led.rs#L160-L270).

## Data Model

### App-level state

- `AppState` currently tracks the last alarm port state seen by the main loop so transitions can be detected cleanly: [src/main.rs#L86-L97](src/main.rs#L86-L97).
- `alarm_state_from_pin` converts a raw pin level into the application alarm state, honoring the `ALARM_ACTIVE_HIGH` constant: [src/main.rs#L107-L115](src/main.rs#L107-L115).
- `APP_START_INSTANT` stores the startup `Instant` so runtime-relative timestamps can be included in alarm notification messages: [src/main.rs#L27](src/main.rs#L27), [src/main.rs#L149](src/main.rs#L149).

### Sensor activity model

- `SensorActivityState` stores six per-sensor countdown values plus a packed indicator byte: [src/sensor_activities_detection.rs#L13-L23](src/sensor_activities_detection.rs#L13-L23).
- `DEFAULT_ACTIVITY_VALUE` is `60`, so each sensor stays marked active for 60 timer ticks after a high event: [src/sensor_activities_detection.rs#L10-L11](src/sensor_activities_detection.rs#L10-L11), [src/sensor_activities_detection.rs#L119-L139](src/sensor_activities_detection.rs#L119-L139).
- `update_indicator` maps sensor activity into bits 2 through 7 of `sensor_activity_indicator`: [src/sensor_activities_detection.rs#L38-L60](src/sensor_activities_detection.rs#L38-L60).
- `init_sensor_activity_detection` starts a background thread that decrements all non-zero counters once per second: [src/sensor_activities_detection.rs#L93-L117](src/sensor_activities_detection.rs#L93-L117).

### LED state model

- `BlinkLedState` stores LED intensity, the current alarm state, and an override-style `error_state`: [src/blink_led.rs#L85-L131](src/blink_led.rs#L85-L131).
- `rgb()` uses blue when there is no error override and red when `error_state != 0`: [src/blink_led.rs#L113-L119](src/blink_led.rs#L113-L119).
- `blink_count()` resolves the logical alarm state into one of the exported blink-code constants unless `error_state` overrides it: [src/blink_led.rs#L121-L131](src/blink_led.rs#L121-L131).

## GPIO Abstraction

### Trait definition

- `PullMode` defines the supported pull resistor configuration for input construction: [src/gpio_input.rs#L3-L8](src/gpio_input.rs#L3-L8).
- `GpioState` is the normalized input state enum used across both implementations: [src/gpio_input.rs#L10-L26](src/gpio_input.rs#L10-L26).
- `GpioInput` is the key abstraction. It exposes only `pin()` and `wait_for_change()`, which keeps the async monitor generic over hardware and QEMU-backed inputs: [src/gpio_input.rs#L28-L30](src/gpio_input.rs#L28-L30), [src/async_gpio.rs#L98-L118](src/async_gpio.rs#L98-L118).

### Hardware implementation

- The hardware implementation is compiled when `qemu_gpio_compat` is not enabled: [src/gpio_input.rs#L33-L84](src/gpio_input.rs#L33-L84).
- `AlarmInput::new` creates an `esp_idf_hal::gpio::PinDriver` from the numeric pin plus `PullMode`: [src/gpio_input.rs#L45-L50](src/gpio_input.rs#L45-L50).
- `is_high()` reads the pin directly from the ESP-IDF HAL driver, and `wait_for_change()` blocks on `wait_for_any_edge()` before converting the level into `GpioState`: [src/gpio_input.rs#L56-L63](src/gpio_input.rs#L56-L63).
- The trait implementation simply forwards `pin()` and `wait_for_change()` to the concrete type: [src/gpio_input.rs#L66-L73](src/gpio_input.rs#L66-L73).

### QEMU implementation

- The QEMU implementation is compiled when `qemu_gpio_compat` is enabled: [src/gpio_input.rs#L87-L216](src/gpio_input.rs#L87-L216).
- It includes a generated Rust source file containing an embedded GPIO script at build time: [src/gpio_input.rs#L100](src/gpio_input.rs#L100), [build.rs#L8-L31](build.rs#L8-L31).
- `AlarmInput::new` loads the per-pin event schedule from a shared parsed script and defaults the simulated pin state to `Low`: [src/gpio_input.rs#L133-L155](src/gpio_input.rs#L133-L155).
- `is_high()` advances pending simulated events before reporting the current state: [src/gpio_input.rs#L161-L164](src/gpio_input.rs#L161-L164).
- `wait_for_change()` loops until a scripted state transition becomes visible, sleeping briefly between checks or until the next scheduled event time: [src/gpio_input.rs#L166-L205](src/gpio_input.rs#L166-L205).
- The script loader supports three sources in priority order: build-time embedded text, `QEMU_GPIO_SCRIPT_FILE`, and `QEMU_GPIO_SCRIPT`: [src/gpio_input.rs#L262-L280](src/gpio_input.rs#L262-L280), [build.rs#L34-L45](build.rs#L34-L45).
- The parser accepts entries such as `<time> <unit> Gpio(<n>) <HIGH|LOW>` and converts them into ordered per-pin timelines: [src/gpio_input.rs#L283-L360](src/gpio_input.rs#L283-L360).

### Implementation selection

- The feature itself is declared in Cargo features: [Cargo.toml#L21-L24](Cargo.toml#L21-L24).
- The active public `AlarmInput` type is selected with conditional re-exports, so callers import one name regardless of backend: [src/gpio_input.rs#L363-L366](src/gpio_input.rs#L363-L366).
- The async sensor monitor benefits from that indirection because it constructs `AlarmInput` without caring whether the underlying implementation is hardware or QEMU-backed: [src/async_gpio.rs#L47-L53](src/async_gpio.rs#L47-L53).

## `qemu_gpio_compat` Feature Usage

- The Cargo aliases `s3qb` and `s3qc` enable `--features qemu_gpio_compat` and switch `ESP_IDF_SDKCONFIG_DEFAULTS` to `sdkconfig.qemu.defaults`: [.cargo/config.toml#L50-L52](.cargo/config.toml#L50-L52).
- Inside `gpio_input.rs`, the same feature flag selects between the hardware and QEMU `AlarmInput` modules and adjusts helper methods on `GpioState`: [src/gpio_input.rs#L16-L25](src/gpio_input.rs#L16-L25), [src/gpio_input.rs#L33](src/gpio_input.rs#L33), [src/gpio_input.rs#L87](src/gpio_input.rs#L87), [src/gpio_input.rs#L363-L366](src/gpio_input.rs#L363-L366).
- Inside `blink_led.rs`, the feature also swaps the hardware LED driver thread for a reduced QEMU-safe version that only resolves patterns and sleeps instead of touching real LED peripherals: [src/blink_led.rs#L160-L270](src/blink_led.rs#L160-L270).
- The build script embeds a GPIO event script into the binary when `QEMU_GPIO_SCRIPT_FILE` or `QEMU_GPIO_SCRIPT` is set during compilation: [build.rs#L8-L31](build.rs#L8-L31), [build.rs#L34-L45](build.rs#L34-L45).

## Behavior

### Alarm and sensor flow

1. The app creates the alarm input and immediately samples its initial level: [src/main.rs#L137-L145](src/main.rs#L137-L145).
2. It maps that initial level to either `NoAlarm` or `AlarmError` for the LED state, treating an already-high alarm input at boot as unexpected: [src/main.rs#L147-L158](src/main.rs#L147-L158).
3. The async GPIO monitor starts one worker thread per configured sensor pin and emits debounced rising/falling edge events: [src/async_gpio.rs#L35-L95](src/async_gpio.rs#L35-L95), [src/async_gpio.rs#L98-L118](src/async_gpio.rs#L98-L118).
4. The main loop ignores sensor edges during the configured startup window, then records only high events into the 60-second sensor activity model: [src/main.rs#L185-L205](src/main.rs#L185-L205).
5. Every 10 ms, the main loop re-samples the alarm input and, on transitions, updates the LED state and logs the current sensor activity indicator: [src/main.rs#L214-L245](src/main.rs#L214-L245).

### Alarm Notification Stub

- `report_alarm_state_notification(alarm_state: u8)` is called only when the alarm state changes after startup (inside the transition branch), not during initial boot state setup: [src/main.rs#L241](src/main.rs#L241), [src/main.rs#L127-L144](src/main.rs#L127-L144).
- The function gathers the current sensor activity indicator from `get_activity_indicator()` and computes the current runtime timestamp (time since startup).
- The current implementation creates and logs a text message containing:
  - alarm state (`u8`) and alarm state label
  - sensor activity indicator (`u8`, rendered as hex)
  - runtime timestamp (`Duration` since app start)
- Notification transport is intentionally deferred. Future implementations may route this message through email, SMS, or BLE-connected clients.

### LED blink patterns

- The exported blink constants are defined here: `LED_BLINK_NO_ALARM = 2`, `LED_BLINK_ALARM_ACTIVATED = 11`, and `LED_BLINK_ALARM_ERROR = 1`: [src/blink_led.rs#L16-L24](src/blink_led.rs#L16-L24).
- `BlinkLedState::blink_count()` maps `AlarmState::NoAlarm` to `LED_BLINK_NO_ALARM`, `AlarmState::AlarmActivated` to `LED_BLINK_ALARM_ACTIVATED`, and `AlarmState::AlarmError` to `LED_BLINK_ALARM_ERROR`: [src/blink_led.rs#L121-L131](src/blink_led.rs#L121-L131).
- `resolve_blink_pattern()` interprets codes `1..=4` as short primary patterns and codes `11..=14` as slower secondary patterns that subtract 10 to get the blink count: [src/blink_led.rs#L34-L62](src/blink_led.rs#L34-L62).
- That means:
  - `LED_BLINK_NO_ALARM = 2` produces two short blue blinks using `150 ms on`, `150 ms off`, then `1000 ms` pause: [src/blink_led.rs#L16-L24](src/blink_led.rs#L16-L24), [src/blink_led.rs#L35-L42](src/blink_led.rs#L35-L42), [src/blink_led.rs#L113-L119](src/blink_led.rs#L113-L119).
  - `LED_BLINK_ALARM_ACTIVATED = 11` produces one long blue blink because `11` maps to `count = 1` in the secondary pattern set, using `800 ms on`, `200 ms off`, then `1000 ms` pause: [src/blink_led.rs#L20-L24](src/blink_led.rs#L20-L24), [src/blink_led.rs#L45-L52](src/blink_led.rs#L45-L52), [src/blink_led.rs#L113-L119](src/blink_led.rs#L113-L119).
  - `LED_BLINK_ALARM_ERROR = 1` produces one short blue blink when selected through `AlarmState::AlarmError`; if `error_state` is set to a non-zero value, that override also turns the color red and uses the override blink code instead: [src/blink_led.rs#L19-L24](src/blink_led.rs#L19-L24), [src/blink_led.rs#L113-L131](src/blink_led.rs#L113-L131).
- On hardware builds, `spawn_blink_task()` repeatedly turns the selected LED on for `pattern.on_ms`, off for `pattern.off_ms`, repeats `pattern.count` times, then waits for `pattern.pause_ms`: [src/blink_led.rs#L198-L249](src/blink_led.rs#L198-L249).
- On `qemu_gpio_compat` builds, the blink task resolves the same pattern but only sleeps for the pause interval, avoiding unsupported LED peripheral access during QEMU runs: [src/blink_led.rs#L254-L270](src/blink_led.rs#L254-L270).
