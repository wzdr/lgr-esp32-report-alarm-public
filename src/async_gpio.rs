use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

// #[cfg(feature = "qemu_gpio_compat")]
// use crate::gpio_input::AlarmInput;
// use crate::gpio_input::PullMode;
use anyhow::Result;
#[cfg(not(feature = "qemu_gpio_compat"))]
use esp_idf_hal::gpio::{AnyInputPin, Input, PinDriver, Pull};
#[cfg(not(feature = "qemu_gpio_compat"))]
use futures::executor;
use log::{info, warn};

#[derive(Debug, Clone, Copy)]
pub struct GpioEdgeEvent {
    pub pin: u8,
    pub is_high: bool,
    pub at: Instant,
}

#[derive(Debug)]
pub struct AsyncGpioMonitor {
    rx: Receiver<GpioEdgeEvent>,
    _worker: thread::JoinHandle<()>,
}

impl AsyncGpioMonitor {
    pub fn try_recv(&self) -> std::result::Result<GpioEdgeEvent, mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}

#[cfg(not(feature = "qemu_gpio_compat"))]
pub fn spawn_async_gpio_monitor(
    pins: Vec<u8>,
    pull: Pull,
    debounce_time: Duration,
) -> Result<AsyncGpioMonitor> {
    let (tx, rx) = mpsc::channel();

    let worker = thread::Builder::new()
        .name("async-gpio".into())
        .stack_size(16384)
        .spawn(move || {
            let mut handles = Vec::new();

            for pin_number in pins {
                let tx_pin = tx.clone();
                let handle = thread::Builder::new()
                    .name(format!("gpio-{}", pin_number))
                    .stack_size(12288)
                    .spawn(move || {
                        let mut pin: PinDriver<'static, Input> =
                            match PinDriver::input(unsafe { AnyInputPin::steal(pin_number) }, pull)
                            {
                                Ok(p) => p,
                                Err(e) => {
                                    warn!("GPIO{} monitor init failed: {e}", pin_number);
                                    return;
                                }
                            };

                        info!("GPIO{} async edge monitor started", pin_number);
                        let mut last_event_at: Option<Instant> = None;

                        loop {
                            if let Err(e) = executor::block_on(pin.wait_for_any_edge()) {
                                warn!("GPIO{} wait_for_any_edge failed: {e}", pin_number);
                                std::thread::sleep(std::time::Duration::from_millis(20));
                                continue;
                            }

                            let now = Instant::now();
                            if let Some(last) = last_event_at {
                                if now.duration_since(last) < debounce_time {
                                    continue;
                                }
                            }
                            last_event_at = Some(now);

                            let event = GpioEdgeEvent {
                                pin: pin_number,
                                is_high: pin.is_high(),
                                at: now,
                            };

                            if tx_pin.send(event).is_err() {
                                return;
                            }
                        }
                    });

                match handle {
                    Ok(handle) => handles.push(handle),
                    Err(e) => warn!("Failed to spawn GPIO{} monitor thread: {e}", pin_number),
                }
            }

            for handle in handles {
                if let Err(e) = handle.join() {
                    warn!("GPIO monitor thread ended unexpectedly: {:?}", e);
                }
            }
        })?;

    Ok(AsyncGpioMonitor {
        rx,
        _worker: worker,
    })
}

#[cfg(not(feature = "qemu_gpio_compat"))]
// fn to_hal_pull(pull: PullMode) -> Pull {
//     match pull {
//         PullMode::Floating => Pull::Floating,
//         PullMode::Up => Pull::Up,
//         PullMode::Down => Pull::Down,
//     }
// }
#[cfg(feature = "qemu_gpio_compat")]
pub fn spawn_async_gpio_monitor(
    pins: Vec<u8>,
    pull: PullMode,
    debounce_time: Duration,
) -> Result<AsyncGpioMonitor> {
    let (tx, rx) = mpsc::channel();

    let worker = thread::Builder::new()
        .name("async-gpio".into())
        .stack_size(16384)
        .spawn(move || {
            let mut handles = Vec::new();

            for pin_number in pins {
                let tx_pin = tx.clone();
                let handle = thread::Builder::new()
                    .name(format!("gpio-{}", pin_number))
                    .stack_size(12288)
                    .spawn(move || {
                        let pin = match AlarmInput::new(pin_number, pull) {
                            Ok(p) => p,
                            Err(e) => {
                                warn!("GPIO{} monitor init failed: {e}", pin_number);
                                return;
                            }
                        };

                        info!(
                            "GPIO{} async edge monitor started (QEMU polling mode)",
                            pin.pin()
                        );
                        let mut last_event_at: Option<Instant> = None;
                        let mut last_level = pin.is_high();

                        loop {
                            std::thread::sleep(std::time::Duration::from_millis(10));

                            let level = pin.is_high();
                            if level == last_level {
                                continue;
                            }
                            last_level = level;

                            let now = Instant::now();
                            if let Some(last) = last_event_at {
                                if now.duration_since(last) < debounce_time {
                                    continue;
                                }
                            }
                            last_event_at = Some(now);

                            let event = GpioEdgeEvent {
                                pin: pin.pin(),
                                is_high: level,
                                at: now,
                            };

                            if tx_pin.send(event).is_err() {
                                return;
                            }
                        }
                    });

                match handle {
                    Ok(handle) => handles.push(handle),
                    Err(e) => warn!("Failed to spawn GPIO{} monitor thread: {e}", pin_number),
                }
            }

            for handle in handles {
                if let Err(e) = handle.join() {
                    warn!("GPIO monitor thread ended unexpectedly: {:?}", e);
                }
            }
        })?;

    Ok(AsyncGpioMonitor {
        rx,
        _worker: worker,
    })
}
