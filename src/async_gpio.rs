use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use crate::gpio_input::{AlarmInput, GpioInput, GpioState, PullMode};
use anyhow::Result;
use log::{info, warn};

#[derive(Debug, Clone, Copy)]
pub struct GpioEdgeEvent {
    pub pin: u8,
    pub is_high: bool,
    pub at: Instant,
    pub simulated_offset: Option<Duration>,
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
                        let mut pin = match AlarmInput::new(pin_number, pull) {
                            Ok(p) => p,
                            Err(e) => {
                                warn!("GPIO{} monitor init failed: {e}", pin_number);
                                return;
                            }
                        };

                        info!("GPIO{} async edge monitor started", pin_number);
                        let mut last_event_at: Option<Instant> = None;

                        loop {
                            let event = match next_edge_event(
                                &mut pin,
                                &mut last_event_at,
                                debounce_time,
                            ) {
                                Ok(Some(event)) => event,
                                Ok(None) => continue,
                                Err(e) => {
                                    warn!("GPIO{} wait_for_change failed: {e}", pin_number);
                                    std::thread::sleep(std::time::Duration::from_millis(20));
                                    continue;
                                }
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

fn next_edge_event<T: GpioInput>(
    input: &mut T,
    last_event_at: &mut Option<Instant>,
    debounce_time: Duration,
) -> Result<Option<GpioEdgeEvent>> {
    let next_state = input.wait_for_change()?;
    let simulated_offset = input.take_last_simulated_offset();
    let now = Instant::now();

    if let Some(last) = *last_event_at {
        if now.duration_since(last) < debounce_time {
            return Ok(None);
        }
    }
    *last_event_at = Some(now);

    Ok(Some(GpioEdgeEvent {
        pin: input.pin(),
        is_high: matches!(next_state, GpioState::High),
        at: now,
        simulated_offset,
    }))
}
