use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
#[cfg(not(feature = "qemu_gpio_compat"))]
use esp_idf_hal::gpio::{AnyOutputPin, Output, PinDriver};
#[cfg(not(feature = "qemu_gpio_compat"))]
use esp_idf_hal::rmt::{
    PinState, Pulse, PulseTicks, Symbol, TxChannelDriver,
    config::{TransmitConfig, TxChannelConfig},
    encoder::CopyEncoder,
};
#[cfg(not(feature = "qemu_gpio_compat"))]
use esp_idf_hal::units::MegaHertz;

pub const LED_1_ON_MS: u32 = 150;
pub const LED_1_OFF_MS: u32 = 150;
pub const LED_1_PAUSE_MS: u32 = 1000;
pub const LED_BLINK_NO_ALARM: u8 = 2;
pub const LED_BLINK_ALARM_ACTIVATED: u8 = 11;
pub const LED_BLINK_ALARM_ERROR: u8 = 1;
pub const LED_2_ON_MS: u32 = 800;
pub const LED_2_OFF_MS: u32 = 200;
pub const LED_2_PAUSE_MS: u32 = 1000;

#[derive(Debug, Clone, Copy)]
struct BlinkPattern {
    count: u8,
    on_ms: u32,
    off_ms: u32,
    pause_ms: u32,
}

fn resolve_blink_pattern(code: u8) -> BlinkPattern {
    // Primary patterns: 1..=4
    if (1..=4).contains(&code) {
        return BlinkPattern {
            count: code,
            on_ms: LED_1_ON_MS,
            off_ms: LED_1_OFF_MS,
            pause_ms: LED_1_PAUSE_MS,
        };
    }

    // Secondary patterns: 11..=14 (maps to 1..=4 blinks)
    if (11..=14).contains(&code) {
        return BlinkPattern {
            count: code - 10,
            on_ms: LED_2_ON_MS,
            off_ms: LED_2_OFF_MS,
            pause_ms: LED_2_PAUSE_MS,
        };
    }

    // Fallback to a safe supported default if code is out of range.
    BlinkPattern {
        count: 1,
        on_ms: LED_1_ON_MS,
        off_ms: LED_1_OFF_MS,
        pause_ms: LED_1_PAUSE_MS,
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub enum LedDriver {
    Ws2812 { pin: u8 },
    GpioActiveHigh { pin: u8 },
    GpioActiveLow { pin: u8 },
}

#[derive(Debug, Clone, Copy)]
pub struct LedConfig {
    pub driver: LedDriver,
    pub intensity: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmState {
    NoAlarm,
    AlarmActivated,
    AlarmError,
}

#[derive(Debug, Clone, Copy)]
pub struct BlinkLedState {
    intensity: u8,
    alarm_state: AlarmState,
    error_state: u8,
}

impl BlinkLedState {
    pub fn new(intensity: u8) -> Self {
        Self {
            intensity,
            alarm_state: AlarmState::NoAlarm,
            error_state: 0,
        }
    }

    pub fn set_intensity(&mut self, intensity: u8) {
        self.intensity = intensity;
    }

    pub fn set_alarm_state(&mut self, alarm_state: AlarmState) {
        self.alarm_state = alarm_state;
    }

    pub fn set_error_state(&mut self, error_state: u8) {
        self.error_state = error_state;
    }

    fn rgb(&self) -> (u8, u8, u8) {
        if self.error_state == 0 {
            (0, 0, self.intensity)
        } else {
            (self.intensity, 0, 0)
        }
    }

    fn blink_count(&self) -> u8 {
        if self.error_state == 0 {
            match self.alarm_state {
                AlarmState::NoAlarm => LED_BLINK_NO_ALARM,
                AlarmState::AlarmActivated => LED_BLINK_ALARM_ACTIVATED,
                AlarmState::AlarmError => LED_BLINK_ALARM_ERROR,
            }
        } else {
            self.error_state
        }
    }
}

/// Write a single WS2812 RGB pixel via RMT.
/// Channel resolution is 80 MHz (1 tick = 12.5 ns).
#[cfg(not(feature = "qemu_gpio_compat"))]
fn ws2812_write_pixel(tx: &mut TxChannelDriver<'_>, r: u8, g: u8, b: u8) -> Result<()> {
    const T0H: u16 = 32; // ~400 ns
    const T0L: u16 = 68; // ~850 ns
    const T1H: u16 = 64; // ~800 ns
    const T1L: u16 = 36; // ~450 ns

    // WS2812 expects GRB byte order.
    let color: u32 = ((g as u32) << 16) | ((r as u32) << 8) | (b as u32);
    let mut symbols = [Symbol::default(); 24];
    for i in 0..24usize {
        let bit = (color >> (23 - i)) & 1 != 0;
        let (h, l) = if bit { (T1H, T1L) } else { (T0H, T0L) };
        symbols[i] = Symbol::new(
            Pulse::new(PinState::High, PulseTicks::new(h).unwrap()),
            Pulse::new(PinState::Low, PulseTicks::new(l).unwrap()),
        );
    }

    let encoder = CopyEncoder::new()?;
    tx.send_and_wait(encoder, &symbols, &TransmitConfig::default())?;
    Ok(())
}

#[cfg(not(feature = "qemu_gpio_compat"))]
pub fn spawn_blink_task(
    led_config: LedConfig,
    led_state: Arc<Mutex<BlinkLedState>>,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .stack_size(16384)
        .spawn(move || {
            let mut ws2812_tx: Option<TxChannelDriver<'_>> = None;
            let mut gpio_pin: Option<PinDriver<'static, Output>> = None;

            match led_config.driver {
                LedDriver::Ws2812 { pin } => {
                    let out_pin = unsafe { AnyOutputPin::steal(pin) };
                    let channel_config = TxChannelConfig {
                        resolution: MegaHertz(80).into(),
                        ..TxChannelConfig::default()
                    };
                    ws2812_tx = Some(
                        TxChannelDriver::new(out_pin, &channel_config).expect("RMT TX init failed"),
                    );
                }
                LedDriver::GpioActiveHigh { pin } | LedDriver::GpioActiveLow { pin } => {
                    let out_pin = unsafe { AnyOutputPin::steal(pin) };
                    let mut p = PinDriver::output(out_pin).expect("GPIO LED init failed");
                    match led_config.driver {
                        LedDriver::GpioActiveHigh { .. } => {
                            p.set_low().ok();
                        }
                        LedDriver::GpioActiveLow { .. } => {
                            p.set_high().ok();
                        }
                        LedDriver::Ws2812 { .. } => {}
                    }
                    gpio_pin = Some(p);
                }
            }

            loop {
                let (blink_code, r, g, b) = {
                    let s = led_state.lock().expect("LED state mutex poisoned");
                    let (r, g, b) = s.rgb();
                    (s.blink_count(), r, g, b)
                };

                let pattern = resolve_blink_pattern(blink_code);

                let effective_count = pattern.count.max(1);
                for _ in 0..effective_count {
                    match led_config.driver {
                        LedDriver::Ws2812 { .. } => {
                            if let Some(tx) = ws2812_tx.as_mut() {
                                ws2812_write_pixel(tx, r, g, b).ok();
                            }
                        }
                        LedDriver::GpioActiveHigh { .. } => {
                            if let Some(pin) = gpio_pin.as_mut() {
                                pin.set_high().ok();
                            }
                        }
                        LedDriver::GpioActiveLow { .. } => {
                            if let Some(pin) = gpio_pin.as_mut() {
                                pin.set_low().ok();
                            }
                        }
                    }

                    std::thread::sleep(Duration::from_millis(pattern.on_ms as u64));

                    match led_config.driver {
                        LedDriver::Ws2812 { .. } => {
                            if let Some(tx) = ws2812_tx.as_mut() {
                                ws2812_write_pixel(tx, 0, 0, 0).ok();
                            }
                        }
                        LedDriver::GpioActiveHigh { .. } => {
                            if let Some(pin) = gpio_pin.as_mut() {
                                pin.set_low().ok();
                            }
                        }
                        LedDriver::GpioActiveLow { .. } => {
                            if let Some(pin) = gpio_pin.as_mut() {
                                pin.set_high().ok();
                            }
                        }
                    }

                    std::thread::sleep(Duration::from_millis(pattern.off_ms as u64));
                }
                std::thread::sleep(Duration::from_millis(pattern.pause_ms as u64));
            }
        })
}

#[cfg(feature = "qemu_gpio_compat")]
pub fn spawn_blink_task(
    _led_config: LedConfig,
    led_state: Arc<Mutex<BlinkLedState>>,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().stack_size(8192).spawn(move || {
        loop {
            let blink_code = {
                let s = led_state.lock().expect("LED state mutex poisoned");
                s.blink_count()
            };

            let pattern = resolve_blink_pattern(blink_code);
            std::thread::sleep(Duration::from_millis(pattern.pause_ms as u64));
        }
    })
}
