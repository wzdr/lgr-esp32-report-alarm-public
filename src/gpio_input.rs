use anyhow::Result;

#[derive(Debug, Clone, Copy)]
pub enum PullMode {
    Floating,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpioState {
    Low,
    High,
}

impl GpioState {
    #[cfg(feature = "qemu_gpio_compat")]
    pub fn is_high(self) -> bool {
        matches!(self, Self::High)
    }

    #[cfg(not(feature = "qemu_gpio_compat"))]
    fn from_bool(is_high: bool) -> Self {
        if is_high { Self::High } else { Self::Low }
    }
}

pub trait GpioInput {
    fn pin(&self) -> u8;
    fn wait_for_change(&mut self) -> Result<GpioState>;
    fn take_last_simulated_offset(&mut self) -> Option<std::time::Duration> {
        None
    }
}

#[cfg(not(feature = "qemu_gpio_compat"))]
mod hardware_impl {
    use super::{GpioInput, GpioState, PullMode};
    use anyhow::Result;
    use esp_idf_hal::gpio::{AnyInputPin, Input, PinDriver, Pull};
    use futures::executor;

    pub struct AlarmInput {
        pin_number: u8,
        driver: PinDriver<'static, Input>,
    }

    impl AlarmInput {
        pub fn new(pin_number: u8, pull: PullMode) -> Result<Self> {
            let driver =
                PinDriver::input(unsafe { AnyInputPin::steal(pin_number) }, to_hal_pull(pull))?;
            Ok(Self { pin_number, driver })
        }

        pub fn pin(&self) -> u8 {
            self.pin_number
        }

        pub fn is_high(&mut self) -> bool {
            self.driver.is_high()
        }

        pub fn wait_for_change(&mut self) -> Result<GpioState> {
            executor::block_on(self.driver.wait_for_any_edge())?;
            Ok(GpioState::from_bool(self.driver.is_high()))
        }
    }

    impl GpioInput for AlarmInput {
        fn pin(&self) -> u8 {
            self.pin()
        }

        fn wait_for_change(&mut self) -> Result<GpioState> {
            self.wait_for_change()
        }
    }

    fn to_hal_pull(pull: PullMode) -> Pull {
        match pull {
            PullMode::Floating => Pull::Floating,
            PullMode::Up => Pull::Up,
            PullMode::Down => Pull::Down,
        }
    }

    pub use AlarmInput as ImplAlarmInput;
}

#[cfg(feature = "qemu_gpio_compat")]
mod qemu_impl {
    use std::cmp::min;
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    use anyhow::{Context, Result, anyhow};
    use log::{info, warn};

    use super::*;

    include!(concat!(env!("OUT_DIR"), "/qemu_gpio_script_embedded.rs"));

    const DEFAULT_WAIT_IDLE_SLEEP: Duration = Duration::from_millis(100);
    const MAX_NEXT_EVENT_SLEEP: Duration = Duration::from_millis(50);
    const SCRIPT_END_SENTINEL_PIN: u8 = 255;

    #[derive(Debug, Clone, Copy)]
    struct ParsedScriptEvent {
        offset: Duration,
        pin: u8,
        state: GpioState,
    }

    #[derive(Debug, Clone, Copy)]
    struct PinScriptEvent {
        at: Instant,
        offset: Duration,
        state: GpioState,
    }

    #[derive(Debug)]
    struct ScriptSchedule {
        events_by_pin: HashMap<u8, Vec<PinScriptEvent>>,
    }

    static SCRIPT_SCHEDULE: once_cell::sync::Lazy<Arc<ScriptSchedule>> =
        once_cell::sync::Lazy::new(|| Arc::new(load_schedule()));

    pub struct AlarmInput {
        pin_number: u8,
        events: Vec<PinScriptEvent>,
        next_index: usize,
        current_state: GpioState,
        last_emitted_offset: Option<Duration>,
    }

    impl AlarmInput {
        pub fn new(pin_number: u8, _pull: PullMode) -> Result<Self> {
            let schedule = SCRIPT_SCHEDULE.clone();
            let events = schedule
                .events_by_pin
                .get(&pin_number)
                .cloned()
                .unwrap_or_default();

            if events.is_empty() {
                info!(
                    "GPIO{} simulation: no scripted events, staying LOW unless script provides events",
                    pin_number
                );
            }

            Ok(Self {
                pin_number,
                events,
                next_index: 0,
                current_state: GpioState::Low,
                last_emitted_offset: None,
            })
        }

        pub fn pin(&self) -> u8 {
            self.pin_number
        }

        pub fn is_high(&mut self) -> bool {
            self.advance_to_now();
            self.current_state.is_high()
        }

        pub fn wait_for_change(&mut self) -> Result<GpioState> {
            loop {
                if let Some(changed) = self.advance_to_now() {
                    return Ok(changed);
                }

                match self.next_event() {
                    Some(next) => {
                        let remaining = next.at.saturating_duration_since(Instant::now());
                        if !remaining.is_zero() {
                            thread::sleep(min(remaining, MAX_NEXT_EVENT_SLEEP));
                        }
                    }
                    None => thread::sleep(DEFAULT_WAIT_IDLE_SLEEP),
                }
            }
        }

        fn next_event(&self) -> Option<PinScriptEvent> {
            self.events.get(self.next_index).copied()
        }

        fn advance_to_now(&mut self) -> Option<GpioState> {
            let now = Instant::now();
            let mut changed = None;

            while let Some(next) = self.next_event() {
                if next.at > now {
                    break;
                }

                self.next_index += 1;
                if next.state != self.current_state {
                    self.current_state = next.state;
                    self.last_emitted_offset = Some(next.offset);
                    changed = Some(self.current_state);
                }
            }

            changed
        }
    }

    impl GpioInput for AlarmInput {
        fn pin(&self) -> u8 {
            self.pin()
        }

        fn wait_for_change(&mut self) -> Result<GpioState> {
            self.wait_for_change()
        }

        fn take_last_simulated_offset(&mut self) -> Option<Duration> {
            self.last_emitted_offset.take()
        }
    }

    fn load_schedule() -> ScriptSchedule {
        let started_at = Instant::now();
        let script_text = match load_script_text() {
            Ok(script) => script,
            Err(err) => {
                warn!("Failed to load QEMU GPIO script: {err}");
                String::new()
            }
        };

        let events = match parse_script_events(&script_text) {
            Ok(parsed) => parsed,
            Err(err) => {
                warn!("Invalid QEMU GPIO script, simulation disabled: {err}");
                Vec::new()
            }
        };

        let mut events_by_pin: HashMap<u8, Vec<PinScriptEvent>> = HashMap::new();
        for event in events {
            events_by_pin
                .entry(event.pin)
                .or_default()
                .push(PinScriptEvent {
                    at: started_at + event.offset,
                    offset: event.offset,
                    state: event.state,
                });
        }

        for pin_events in events_by_pin.values_mut() {
            pin_events.sort_by_key(|event| event.at);
        }

        if !events_by_pin.is_empty() {
            info!(
                "Loaded QEMU GPIO script with {} pin timelines (start={:?})",
                events_by_pin.len(),
                started_at
            );
        }

        ScriptSchedule { events_by_pin }
    }

    fn load_script_text() -> Result<String> {
        if !QEMU_GPIO_SCRIPT_EMBEDDED.trim().is_empty() {
            info!("Loaded QEMU GPIO script from build-time embedded data");
            return Ok(QEMU_GPIO_SCRIPT_EMBEDDED.to_owned());
        }

        if let Ok(path) = std::env::var("QEMU_GPIO_SCRIPT_FILE") {
            let content = std::fs::read_to_string(&path)
                .with_context(|| format!("cannot read QEMU_GPIO_SCRIPT_FILE: {path}"))?;
            info!("Loaded QEMU GPIO script from file: {}", path);
            return Ok(content);
        }

        if let Ok(inline) = std::env::var("QEMU_GPIO_SCRIPT") {
            info!("Loaded QEMU GPIO script from QEMU_GPIO_SCRIPT env var");
            return Ok(inline);
        }

        Ok(String::new())
    }

    fn parse_script_events(script_text: &str) -> Result<Vec<ParsedScriptEvent>> {
        let mut events = Vec::new();

        for raw in script_text.split([',', '\n']) {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }

            let event = parse_event_line(line)
                .with_context(|| format!("cannot parse script event: '{line}'"))?;
            events.push(event);

            // The sentinel event explicitly marks the end of simulated playback.
            // Any text after it is ignored by design.
            if event.pin == SCRIPT_END_SENTINEL_PIN {
                break;
            }
        }

        events.sort_by_key(|event| event.offset);
        Ok(events)
    }

    fn parse_event_line(line: &str) -> Result<ParsedScriptEvent> {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 4 {
            return Err(anyhow!(
                "expected format '<time> <unit> Gpio(<n>) <HIGH|LOW>', got '{line}'"
            ));
        }

        let time_value: u64 = tokens[0]
            .parse()
            .with_context(|| format!("invalid time value '{}': expected integer", tokens[0]))?;
        let unit = tokens[1].to_ascii_lowercase();
        let gpio_token = tokens[2];
        let state_token = tokens[3];

        let offset = match unit.as_str() {
            "s" | "sec" | "secs" | "second" | "seconds" => Duration::from_secs(time_value),
            "ms" | "msec" | "millisecond" | "milliseconds" => Duration::from_millis(time_value),
            _ => {
                return Err(anyhow!(
                    "unsupported time unit '{}': use s/sec/seconds or ms/milliseconds",
                    tokens[1]
                ));
            }
        };

        let pin = parse_gpio_token(gpio_token)?;
        let state = parse_state_token(state_token)?;

        Ok(ParsedScriptEvent { offset, pin, state })
    }

    fn parse_gpio_token(token: &str) -> Result<u8> {
        let lower = token.to_ascii_lowercase();
        if !lower.starts_with("gpio(") || !lower.ends_with(')') {
            return Err(anyhow!(
                "invalid GPIO token '{}': expected Gpio(<n>)",
                token
            ));
        }

        let inner = &token[5..token.len() - 1];
        inner
            .parse::<u8>()
            .with_context(|| format!("invalid GPIO number in '{}': expected u8", token))
    }

    fn parse_state_token(token: &str) -> Result<GpioState> {
        let state = token.to_ascii_lowercase();
        match state.as_str() {
            "high" | "1" => Ok(GpioState::High),
            "low" | "0" => Ok(GpioState::Low),
            _ => Err(anyhow!(
                "invalid GPIO state '{}': use HIGH/LOW or 1/0",
                token
            )),
        }
    }

    pub use AlarmInput as ImplAlarmInput;
}

#[cfg(not(feature = "qemu_gpio_compat"))]
pub use hardware_impl::ImplAlarmInput as AlarmInput;
#[cfg(feature = "qemu_gpio_compat")]
pub use qemu_impl::ImplAlarmInput as AlarmInput;
