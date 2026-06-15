#![no_main]

use core::ffi::c_char;
use core::fmt::Write as FmtWrite;
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
mod async_gpio;
mod blink_led;
//mod gpio_input;
mod pins;
mod sensor_activities_detection;

use async_gpio::spawn_async_gpio_monitor;
use blink_led::{AlarmState, BlinkLedState, LedConfig, LedDriver};
//use gpio_input::{AlarmInput, PullMode};
use esp_idf_hal::gpio::{AnyInputPin, PinDriver, Pull};
use log::{LevelFilter, Log, Metadata, Record, info, warn};
use pins::{
    ALARM_PORT_PIN, ASYNC_GPIO_INPUT_PINS, ASYNC_GPIO_STARTUP_IGNORE_MS,
    ESP32_C6_DEVKITC1_WS2812_PIN, WAVESHARE_ESP32S3_ZERO_WS2812_PIN, XIAO_ESP32S3_USER_LED_PIN,
};
use sensor_activities_detection::{
    get_activity_diagnostics, get_activity_indicator, init_sensor_activity_detection,
    set_activity_value_for_sensor,
};

// firmware version
const FIRMWARE_VERSION: &str = "1.00.01";
const APP_MAIN_ENTER_MSG: &[u8] = b"[LGR] app_main entered\n\0";
const RUN_ENTER_MSG: &[u8] = b"[LGR] run entered\n\0";

struct UartLogger;
static LOGGER: UartLogger = UartLogger;

struct StackBuf {
    data: [u8; 256],
    pos: usize,
}

impl StackBuf {
    fn new() -> Self {
        Self {
            data: [0u8; 256],
            pos: 0,
        }
    }
}

impl FmtWrite for StackBuf {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &b in s.as_bytes() {
            if self.pos + 1 < self.data.len() {
                self.data[self.pos] = b;
                self.pos += 1;
            }
        }
        self.data[self.pos] = 0;
        Ok(())
    }
}

unsafe extern "C" {
    fn puts(s: *const c_char) -> i32;
}

impl Log for UartLogger {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn flush(&self) {}

    fn log(&self, record: &Record) {
        let mut buf = StackBuf::new();
        let level = match record.level() {
            log::Level::Error => 'E',
            log::Level::Warn => 'W',
            log::Level::Info => 'I',
            log::Level::Debug => 'D',
            log::Level::Trace => 'V',
        };
        let _ = write!(buf, "{} ({}) {}", level, record.target(), record.args());
        unsafe { puts(buf.data.as_ptr() as *const c_char) };
    }
}

fn init_uart_logger() {
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(LevelFilter::Info);
}

const ALARM_ACTIVE_HIGH: bool = true;
const SIREN_AUX_MONITOR_TIME: Duration = Duration::from_millis(10);

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
enum BoardVariant {
    XiaoEsp32S3,
    WaveshareEsp32S3Zero,
    Esp32C6DevkitC1,
}

// Quick switch:
//   BoardVariant::XiaoEsp32S3        // Seeed XIAO ESP32-S3 (GPIO21, active-low user LED)
//   BoardVariant::WaveshareEsp32S3Zero // Waveshare ESP32-S3-Zero (GPIO21 WS2812)
//   BoardVariant::Esp32C6DevkitC1    // ESP32-C6-DevKitC-1 (GPIO8 WS2812-compatible RGB)
// Select the board in use.
const ACTIVE_BOARD: BoardVariant = BoardVariant::Esp32C6DevkitC1;

fn selected_led_config() -> LedConfig {
    match ACTIVE_BOARD {
        // XIAO ESP32-S3 user LED is on GPIO21 and is active-low.
        BoardVariant::XiaoEsp32S3 => LedConfig {
            driver: LedDriver::GpioActiveLow {
                pin: XIAO_ESP32S3_USER_LED_PIN,
            },
            intensity: 255,
        },
        // ESP32-S3-Zero uses onboard WS2812 on GPIO21.
        BoardVariant::WaveshareEsp32S3Zero => LedConfig {
            driver: LedDriver::Ws2812 {
                pin: WAVESHARE_ESP32S3_ZERO_WS2812_PIN,
            },
            intensity: 10,
        },
        // ESP32-C6-DevKitC-1 uses onboard RGB LED (WS2812-compatible) on GPIO8.
        BoardVariant::Esp32C6DevkitC1 => LedConfig {
            driver: LedDriver::Ws2812 {
                pin: ESP32_C6_DEVKITC1_WS2812_PIN,
            },
            intensity: 10,
        },
    }
}

const ASYNC_GPIO_DEBOUNCE_TIME: Duration = Duration::from_millis(30);
const ASYNC_GPIO_STARTUP_IGNORE_TIME: Duration =
    Duration::from_millis(ASYNC_GPIO_STARTUP_IGNORE_MS);

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
enum AlarmInputPull {
    None,
    Up,
    Down,
}

const ALARM_INPUT_PULL: AlarmInputPull = AlarmInputPull::Down;

#[derive(Debug)]
struct AppState {
    alarm_port_state: u8,
}

impl AppState {
    fn new(initial_alarm_state: u8) -> Self {
        Self {
            alarm_port_state: initial_alarm_state,
        }
    }
}

fn selected_pull() -> Pull {
    match ALARM_INPUT_PULL {
        AlarmInputPull::None => Pull::Floating,
        AlarmInputPull::Up => Pull::Up,
        AlarmInputPull::Down => Pull::Down,
    }
}

fn alarm_state_from_pin(is_high: bool) -> u8 {
    if ALARM_ACTIVE_HIGH {
        if is_high { 1 } else { 0 }
    } else if is_high {
        0
    } else {
        1
    }
}

fn alarm_state_label(alarm_state: u8) -> &'static str {
    match alarm_state {
        0 => "NOT ACTIVE",
        1 => "ACTIVATED",
        _ => "UNKNOWN",
    }
}

fn run() -> Result<()> {
    unsafe { puts(RUN_ENTER_MSG.as_ptr() as *const c_char) };
    esp_idf_sys::link_patches();
    init_uart_logger();
    info!("App booting");
    info!("Firmware version: {}", FIRMWARE_VERSION);

    let led_config = selected_led_config();
    info!(
        "Board profile: {:?}, LED config: {:?}",
        ACTIVE_BOARD, led_config
    );

    // let alarm_pin = AlarmInput::new(ALARM_PORT_PIN as u8, selected_pull())?;
    let alarm_pin = PinDriver::input(
        unsafe {
            // Safe if ALARM_PORT_PIN is valid and uniquely owned by this driver.
            AnyInputPin::steal(ALARM_PORT_PIN as u8)
        },
        selected_pull(),
    )?;

    let initial_alarm = alarm_state_from_pin(alarm_pin.is_high());
    info!(
        "Alarm pin GPIO{} initial state: {}",
        ALARM_PORT_PIN, initial_alarm
    );
    let state = Arc::new(Mutex::new(AppState::new(initial_alarm)));
    let led_state = Arc::new(Mutex::new(BlinkLedState::new(led_config.intensity)));

    {
        let mut led = led_state.lock().expect("LED state mutex poisoned");
        led.set_intensity(led_config.intensity);
        if initial_alarm == 0 {
            info!("Alarm state: NOT ACTIVE");
            led.set_alarm_state(AlarmState::NoAlarm);
        } else {
            led.set_alarm_state(AlarmState::AlarmError);
            warn!("Unexpected Alarm State: HIGH");
        }
        led.set_error_state(0);
    }

    info!(
        "Initial sensor activity indicator: 0x{:02X}",
        get_activity_indicator()
    );

    blink_led::spawn_blink_task(led_config, Arc::clone(&led_state))
        .expect("LED thread spawn failed");

    init_sensor_activity_detection();

    let async_gpio_monitor = spawn_async_gpio_monitor(
        ASYNC_GPIO_INPUT_PINS.to_vec(),
        Pull::Down,
        ASYNC_GPIO_DEBOUNCE_TIME,
    )
    .expect("Async GPIO monitor spawn failed");
    let async_monitor_started_at = Instant::now();

    let mut last_siren_aux_monitor = Instant::now();

    loop {
        std::thread::sleep(Duration::from_millis(10));

        let now = Instant::now();

        loop {
            match async_gpio_monitor.try_recv() {
                Ok(event) => {
                    if now.duration_since(async_monitor_started_at) < ASYNC_GPIO_STARTUP_IGNORE_TIME
                    {
                        info!(
                            "GPIO{} edge ignored during startup window: level={} at {:?}",
                            event.pin, event.is_high, event.at
                        );
                        continue;
                    }

                    info!(
                        "GPIO{} edge: level={} at {:?}",
                        event.pin, event.is_high, event.at
                    );

                    if event.is_high {
                        set_activity_value_for_sensor(event.pin);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    warn!("Async GPIO monitor disconnected");
                    break;
                }
            }
        }

        if now.duration_since(last_siren_aux_monitor) >= SIREN_AUX_MONITOR_TIME {
            last_siren_aux_monitor = now;

            let pin_state = alarm_state_from_pin(alarm_pin.is_high());
            let mut alarm_changed = false;

            {
                let mut s = state.lock().expect("state mutex poisoned");
                if pin_state != s.alarm_port_state {
                    s.alarm_port_state = pin_state;
                    alarm_changed = true;
                }
            }

            if alarm_changed {
                info!("Alarm state changed to {}", alarm_state_label(pin_state));
                let mut led = led_state.lock().expect("LED state mutex poisoned");
                if pin_state == 0 {
                    led.set_alarm_state(AlarmState::NoAlarm);
                } else {
                    info!(
                        "Sensor activity indicator: 0x{:02X}",
                        get_activity_indicator()
                    );
                    if let Some((indicator, sensor6_counter, timer_ticks)) =
                        get_activity_diagnostics()
                    {
                        info!(
                            "Activity diagnostics: sensor6_counter={}, timer_ticks={}",
                            sensor6_counter, timer_ticks
                        );
                        if indicator != get_activity_indicator() {
                            warn!(
                                "Activity diagnostics mismatch: indicator=0x{:02X}, direct=0x{:02X}",
                                indicator,
                                get_activity_indicator()
                            );
                        }
                    }
                    led.set_alarm_state(AlarmState::AlarmActivated);
                }
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    unsafe { puts(APP_MAIN_ENTER_MSG.as_ptr() as *const c_char) };
    run().expect("Fatal application error");
}
