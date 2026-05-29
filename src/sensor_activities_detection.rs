use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[cfg(feature = "activity_diagnostics")]
use std::sync::atomic::{AtomicU32, Ordering};

use log::warn;

const ZERO_ACTIVITY_VALUE: u16 = 0;
const DEFAULT_ACTIVITY_VALUE: u16 = 60;

/// Sensor activity state container.
/// Tracks 6 sensors over 60-second windows (in 1-second increments).
struct SensorActivityState {
    sensor1_activity: u16,
    sensor2_activity: u16,
    sensor3_activity: u16,
    sensor4_activity: u16,
    sensor5_activity: u16,
    sensor6_activity: u16,
    sensor_activity_indicator: u8,
}

impl SensorActivityState {
    fn new() -> Self {
        Self {
            sensor1_activity: ZERO_ACTIVITY_VALUE,
            sensor2_activity: ZERO_ACTIVITY_VALUE,
            sensor3_activity: ZERO_ACTIVITY_VALUE,
            sensor4_activity: ZERO_ACTIVITY_VALUE,
            sensor5_activity: ZERO_ACTIVITY_VALUE,
            sensor6_activity: ZERO_ACTIVITY_VALUE,
            sensor_activity_indicator: 0x00,
        }
    }

    /// Update the activity indicator based on current sensor values.
    fn update_indicator(&mut self) {
        self.sensor_activity_indicator = 0x00;

        if self.sensor1_activity > 0 {
            self.sensor_activity_indicator |= 0x04; // bit 2
        }
        if self.sensor2_activity > 0 {
            self.sensor_activity_indicator |= 0x08; // bit 3
        }
        if self.sensor3_activity > 0 {
            self.sensor_activity_indicator |= 0x10; // bit 4
        }
        if self.sensor4_activity > 0 {
            self.sensor_activity_indicator |= 0x20; // bit 5
        }
        if self.sensor5_activity > 0 {
            self.sensor_activity_indicator |= 0x40; // bit 6
        }
        if self.sensor6_activity > 0 {
            self.sensor_activity_indicator |= 0x80; // bit 7
        }
    }

    /// Decrement all non-zero activity values.
    fn decrement_activity_values_if_not_zero(&mut self) {
        if self.sensor1_activity > 0 {
            self.sensor1_activity -= 1;
        }
        if self.sensor2_activity > 0 {
            self.sensor2_activity -= 1;
        }
        if self.sensor3_activity > 0 {
            self.sensor3_activity -= 1;
        }
        if self.sensor4_activity > 0 {
            self.sensor4_activity -= 1;
        }
        if self.sensor5_activity > 0 {
            self.sensor5_activity -= 1;
        }
        if self.sensor6_activity > 0 {
            self.sensor6_activity -= 1;
        }

        self.update_indicator();
    }
}

/// Global sensor activity tracker (thread-safe).
static SENSOR_ACTIVITY: once_cell::sync::Lazy<Arc<Mutex<SensorActivityState>>> =
    once_cell::sync::Lazy::new(|| Arc::new(Mutex::new(SensorActivityState::new())));
#[cfg(feature = "activity_diagnostics")]
static ACTIVITY_TIMER_TICKS: AtomicU32 = AtomicU32::new(0);

/// Initialize the sensor activity detection system.
/// Clears all activity values and spawns a background timer thread that decrements activity values every second.
pub fn init_sensor_activity_detection() {
    clear_activity_values();
    #[cfg(feature = "activity_diagnostics")]
    ACTIVITY_TIMER_TICKS.store(0, Ordering::Relaxed);

    let state = Arc::clone(&*SENSOR_ACTIVITY);

    thread::Builder::new()
        .name("sensor-activity-timer".into())
        .stack_size(8192)
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));

                if let Ok(mut s) = state.lock() {
                    s.decrement_activity_values_if_not_zero();
                }
                #[cfg(feature = "activity_diagnostics")]
                ACTIVITY_TIMER_TICKS.fetch_add(1, Ordering::Relaxed);
            }
        })
        .expect("Failed to spawn sensor activity timer thread");
}

/// Set activity for a specified sensor (1-6).
/// Sets the sensor's activity value to DEFAULT_ACTIVITY_VALUE (60 seconds).
pub fn set_activity_value_for_sensor(sensor_nbr: u8) {
    if !(1..=6).contains(&sensor_nbr) {
        warn!("Invalid sensor number: {}", sensor_nbr);
        return;
    }

    if let Ok(mut state) = SENSOR_ACTIVITY.lock() {
        match sensor_nbr {
            1 => state.sensor1_activity = DEFAULT_ACTIVITY_VALUE,
            2 => state.sensor2_activity = DEFAULT_ACTIVITY_VALUE,
            3 => state.sensor3_activity = DEFAULT_ACTIVITY_VALUE,
            4 => state.sensor4_activity = DEFAULT_ACTIVITY_VALUE,
            5 => state.sensor5_activity = DEFAULT_ACTIVITY_VALUE,
            6 => state.sensor6_activity = DEFAULT_ACTIVITY_VALUE,
            _ => {}
        }
        state.update_indicator();
    }
}

/// Clear all sensor activity values and the activity indicator (private).
fn clear_activity_values() {
    if let Ok(mut state) = SENSOR_ACTIVITY.lock() {
        state.sensor1_activity = ZERO_ACTIVITY_VALUE;
        state.sensor2_activity = ZERO_ACTIVITY_VALUE;
        state.sensor3_activity = ZERO_ACTIVITY_VALUE;
        state.sensor4_activity = ZERO_ACTIVITY_VALUE;
        state.sensor5_activity = ZERO_ACTIVITY_VALUE;
        state.sensor6_activity = ZERO_ACTIVITY_VALUE;
        state.sensor_activity_indicator = 0x00;
    }
}

/// Get the current sensor activity indicator byte.
/// Bits 2-7 indicate which sensors have non-zero activity.
#[allow(dead_code)]
pub fn get_activity_indicator() -> u8 {
    SENSOR_ACTIVITY
        .lock()
        .map(|state| state.sensor_activity_indicator)
        .unwrap_or(0x00)
}

/// Runtime diagnostics for validating sensor countdown behavior.
#[cfg(feature = "activity_diagnostics")]
pub fn get_activity_diagnostics() -> Option<(u8, u16, u32)> {
    let (indicator, sensor6) = SENSOR_ACTIVITY
        .lock()
        .map(|state| (state.sensor_activity_indicator, state.sensor6_activity))
        .unwrap_or((0x00, 0));

    let timer_ticks = ACTIVITY_TIMER_TICKS.load(Ordering::Relaxed);
    Some((indicator, sensor6, timer_ticks))
}

/// Runtime diagnostics are disabled unless the `activity_diagnostics` feature is enabled.
#[cfg(not(feature = "activity_diagnostics"))]
pub fn get_activity_diagnostics() -> Option<(u8, u16, u32)> {
    None
}
