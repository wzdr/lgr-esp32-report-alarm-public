use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
#[cfg(feature = "qemu_gpio_compat")]
use std::{collections::BTreeMap, fmt::Write};

use anyhow::Result;
mod async_gpio;
mod blink_led;
mod gpio_input;
mod pins;
mod sensor_activities_detection;

use async_gpio::spawn_async_gpio_monitor;
use blink_led::{AlarmState, BlinkLedState, LedConfig, LedDriver};
use gpio_input::{AlarmInput, PullMode};
use log::{info, warn};
use pins::{
    ALARM_PORT_PIN, ASYNC_GPIO_INPUT_PINS, ASYNC_GPIO_STARTUP_IGNORE_MS,
    ESP32_C6_DEVKITC1_WS2812_PIN, WAVESHARE_ESP32S3_ZERO_WS2812_PIN, XIAO_ESP32S3_USER_LED_PIN,
};
use sensor_activities_detection::{
    get_activity_diagnostics, get_activity_indicator, init_sensor_activity_detection,
    set_activity_value_for_sensor,
};

// firmware version
const FIRMWARE_VERSION: &str = "1.00.04";

const ALARM_ACTIVE_HIGH: bool = true;
const SIREN_AUX_MONITOR_TIME: Duration = Duration::from_millis(10);
static APP_START_INSTANT: OnceLock<Instant> = OnceLock::new();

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
const ACTIVE_BOARD: BoardVariant = BoardVariant::XiaoEsp32S3;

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
#[cfg(feature = "qemu_gpio_compat")]
const QEMU_GPIO_SCRIPT_END_SENTINEL_PIN: u8 = 255;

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

fn selected_pull() -> PullMode {
    match ALARM_INPUT_PULL {
        AlarmInputPull::None => PullMode::Floating,
        AlarmInputPull::Up => PullMode::Up,
        AlarmInputPull::Down => PullMode::Down,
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

fn async_gpio_monitor_pins() -> Vec<u8> {
    let mut pins = ASYNC_GPIO_INPUT_PINS.to_vec();
    #[cfg(feature = "qemu_gpio_compat")]
    {
        // Track alarm pin transitions in QEMU stats/log summary as well.
        let alarm_pin = ALARM_PORT_PIN as u8;
        if !pins.contains(&alarm_pin) {
            pins.push(alarm_pin);
        }
        // Virtual pin used only by QEMU script playback to mark end-of-script.
        pins.push(QEMU_GPIO_SCRIPT_END_SENTINEL_PIN);
    }
    pins
}

// The purpose of this function is to notify the client about the alarm state and sensor activity indicator.
// Possible options for implementing this is for instance, calling an email or SMS library service or communicate with a BLE connected device which then could handle the notification.
fn report_alarm_state_notification(alarm_state: u8) {
    let activity_indicator = get_activity_indicator();
    let runtime_since_start = APP_START_INSTANT
        .get()
        .map(|start| Instant::now().duration_since(*start))
        .unwrap_or(Duration::from_secs(0));

    let message = format!(
        "Alarm notification: alarm_state={} ({}) sensor_activity_indicator=0x{:02X} runtime_since_start={:?}",
        alarm_state,
        alarm_state_label(alarm_state),
        activity_indicator,
        runtime_since_start
    );

    info!("{}", message);
}

#[cfg(feature = "qemu_gpio_compat")]
#[derive(Default)]
struct SimulatedGpioStats {
    entries: BTreeMap<u8, PinStateTimes>,
    total_triggers: usize,
}

#[cfg(feature = "qemu_gpio_compat")]
#[derive(Default)]
struct PinStateTimes {
    high: Vec<Duration>,
    low: Vec<Duration>,
}

#[cfg(feature = "qemu_gpio_compat")]
impl SimulatedGpioStats {
    fn record(&mut self, pin: u8, is_high: bool, offset: Duration) {
        let entry = self.entries.entry(pin).or_default();
        if is_high {
            entry.high.push(offset);
        } else {
            entry.low.push(offset);
        }
        self.total_triggers += 1;
    }

    fn emit_summary_logs(&self) {
        for (pin, times) in &self.entries {
            if !times.high.is_empty() {
                info!("GPIO{} High: {}", pin, format_offsets(&times.high));
            }
            if !times.low.is_empty() {
                info!("GPIO{} Low: {}", pin, format_offsets(&times.low));
            }
        }
        info!(
            "Total number of simulated GPIO event triggers: {}",
            self.total_triggers
        );
    }
}

#[cfg(feature = "qemu_gpio_compat")]
fn format_offsets(offsets: &[Duration]) -> String {
    let mut out = String::new();
    for (idx, offset) in offsets.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let millis = offset.as_millis();
        if millis % 1000 == 0 {
            let _ = write!(&mut out, "{} sec", millis / 1000);
        } else {
            let _ = write!(&mut out, "{} ms", millis);
        }
    }
    out
}

fn main() -> Result<()> {
    esp_idf_sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    let _ = APP_START_INSTANT.set(Instant::now());
    info!("App booting");
    info!("Firmware version: {}", FIRMWARE_VERSION);

    let led_config = selected_led_config();
    info!(
        "Board profile: {:?}, LED config: {:?}",
        ACTIVE_BOARD, led_config
    );

    let mut alarm_pin = AlarmInput::new(ALARM_PORT_PIN as u8, selected_pull())?;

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
        async_gpio_monitor_pins(),
        PullMode::Down,
        ASYNC_GPIO_DEBOUNCE_TIME,
    )
    .expect("Async GPIO monitor spawn failed");
    let async_monitor_started_at = Instant::now();

    let mut last_siren_aux_monitor = Instant::now();
    #[cfg(feature = "qemu_gpio_compat")]
    let mut simulated_gpio_stats = SimulatedGpioStats::default();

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

                    #[cfg(feature = "qemu_gpio_compat")]
                    if event.pin == QEMU_GPIO_SCRIPT_END_SENTINEL_PIN {
                        info!("All simulated qemu gpio events have been consumed");
                        simulated_gpio_stats.emit_summary_logs();
                        continue;
                    }

                    #[cfg(feature = "qemu_gpio_compat")]
                    if let Some(offset) = event.simulated_offset {
                        simulated_gpio_stats.record(event.pin, event.is_high, offset);
                    }

                    if event.is_high && event.pin != ALARM_PORT_PIN as u8 {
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
                info!(
                    "Alarm state changed to {} at {:?}",
                    alarm_state_label(pin_state),
                    now
                );
                report_alarm_state_notification(pin_state);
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
