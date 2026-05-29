//! Centralized board and GPIO pin assignments.
//!
//! Keep hardware mappings here so the rest of the application avoids magic numbers.

// Alarm input from external alarm panel auxiliary output.
pub const ALARM_PORT_PIN: i32 = 7;

// Async GPIO activity monitor input set.
pub const ASYNC_GPIO_INPUT_PINS: [u8; 6] = [1, 2, 3, 4, 5, 6];
// Ignore transient GPIO edges right after monitor startup.
pub const ASYNC_GPIO_STARTUP_IGNORE_MS: u64 = 500;

// Board LED wiring profiles.
pub const XIAO_ESP32S3_USER_LED_PIN: u8 = 21;
pub const WAVESHARE_ESP32S3_ZERO_WS2812_PIN: u8 = 21;
pub const ESP32_C6_DEVKITC1_WS2812_PIN: u8 = 8;
