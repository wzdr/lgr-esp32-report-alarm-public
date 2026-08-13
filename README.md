# lgr-esp32-report-alarm-public

# (Public mirror of private repo 'lgr-esp32-report-alarm')

## Purpose

`lgr-esp32-report-alarm` is part of the Let's Get Rusty (LGR) bootcamp. The ESP32 firmware monitors alarm and sensor inputs so it can report which sensors were active when an alarm activation occurs.

This project uses Rust on top of ESP-IDF/FreeRTOS instead of a pure Rust bare-metal (`no_std`) stack because of

- its faster development and integration cycle
- mature vendor driver support
- easier logging/debug tooling
- a cleaner path to higher-level features

Future higher-level features can be added such as networking, BLE, and OTA while still keeping application logic in Rust.

A bare-metal `no_std` approach can offer tighter timing and lower footprint, but it generally requires more low-level platform work and a longer development/debug cycle.

## Key Points

### 1) Inputs are constantly monitored

A maximum of six sensor inputs and one alarm input are constantly monitored.

### 2) The sensor events monitoring timeframe is 60 seconds

Whenever a sensor input event happens, the program remembers it for 60 seconds. Earlier events age out automatically.

### 3) Whenever an alarm activation occurs, all sensor input states will be captured

Each sensor input state is reflected in `SensorActivityState`.

### 4) Alarm state changes now produce a notification stub message

When the alarm input changes state after startup, `report_alarm_state_notification(alarm_state: u8)` is called.

At this stage, the function only creates a text message that includes:

- the current alarm state
- the current sensor activity indicator from `get_activity_indicator()`
- the current runtime timestamp (time since app startup)

Delivery to external channels (for example email, SMS, or a BLE-connected device) is intentionally out of scope for this project stage.

## Design Notes

See [DESIGN.md](DESIGN.md) for the high-level architecture, data model, behavior, and line-level code references for the GPIO abstraction, QEMU compatibility mode, and LED blink patterns.

## Target Switching Shortcuts

This project supports both ESP32-C6 and ESP32-S3 build targets through Cargo aliases in `.cargo/config.toml`.

### Aliases

- `cargo c6b`: build for ESP32-C6
- `cargo c6c`: check for ESP32-C6
- `cargo c6r`: run/flash for ESP32-C6
- `cargo s3b`: build for ESP32-S3 with the default hardware settings
- `cargo s3c`: check for ESP32-S3 with the default hardware settings
- `cargo s3r`: run/flash for ESP32-S3 with the default hardware settings
- `cargo s3hb`: explicit ESP32-S3 hardware build
- `cargo s3hc`: explicit ESP32-S3 hardware check
- `cargo s3hr`: explicit ESP32-S3 hardware run/flash
- `cargo s3qb`: ESP32-S3 QEMU compatibility build
- `cargo s3qc`: ESP32-S3 QEMU compatibility check

### Examples

```bash
cargo c6b
cargo c6r
cargo s3b
cargo s3r
cargo s3qb
```

### Notes

- Default target in `.cargo/config.toml` is currently ESP32-S3.
- These aliases also set the matching `MCU` value expected by ESP-IDF tooling.
- The `s3q*` aliases also select `sdkconfig.qemu.defaults` and enable the `qemu_gpio_compat` feature.
- Full QEMU launch still goes through the helper scripts because `cargo run` for the ESP32-S3 target is wired to the hardware flashing runner.
- If you prefer explicit commands, use `scripts/cargo-esp.sh` (macOS/Linux) or `scripts/cargo-esp.ps1` (Windows / cross-platform).

## Shared ESP-IDF Tools Setup (One-Time)

### macOS / Linux

To reuse Espressif downloads across future projects, add this to your shell profile (for example `~/.zshrc`):

```bash
export IDF_TOOLS_PATH="$HOME/.espressif"
export SSL_CERT_FILE="$(python3 -c 'import certifi; print(certifi.where())')"
export CARGO_HTTP_CAINFO="$SSL_CERT_FILE"
```

Then open a new terminal (or run `source ~/.zshrc`).

### Windows

The Cargo runners use **PowerShell 7** (`pwsh`), which is required on all platforms.

- **Windows 10/11**: install from the [PowerShell GitHub releases](https://github.com/PowerShell/PowerShell/releases) or via `winget install Microsoft.PowerShell`.
- **macOS**: `brew install powershell`

Set the ESP32 serial port for your session (adjust the COM port number as needed):

```powershell
$env:ESPFLASH_PORT = 'COM3'
```

To make it permanent, add the line above to your PowerShell profile (`$PROFILE`).

Notes:

- `IDF_TOOLS_PATH` is a shared cache and can be used by all your ESP projects.
- If a project has stale local artifacts, remove `.embuild`, `target`, `build.log`, and `Cargo.lock` before retrying `cargo build`.

## Board Variant Selection

LED control is selected by one constant in `src/main.rs`:

```rust
const ACTIVE_BOARD: BoardVariant = BoardVariant::XiaoEsp32S3;
```

Change `ACTIVE_BOARD` to match your hardware:

- `BoardVariant::XiaoEsp32S3`
  - Onboard user LED on GPIO21
  - Active-low GPIO LED driver
- `BoardVariant::WaveshareEsp32S3Zero`
  - Onboard WS2812 LED on GPIO21
  - WS2812 LED driver
- `BoardVariant::Esp32C6DevkitC1`
  - Onboard RGB LED on GPIO8
  - WS2812-compatible LED driver

Note: the blink pattern logic is shared for all variants; only the LED driver/pin mapping changes.

## ESP32-C6 Flashing Notes

### Summary

This project now uses a dedicated C6 runner for `cargo c6r` that flashes the
Cargo-built ELF directly (ESP-IDF image format, explicit C6 flash options).

This ensures the device boots the actual Rust app, not a generic `libespidf`
image.

### One-time Environment

- Recommended port on macOS: `/dev/cu.usbserial-510`
- Recommended port on Windows: `COM3` (adjust as needed)
- Set once per shell session:

**macOS / Linux (bash/zsh):**

```bash
export ESPFLASH_PORT=/dev/cu.usbserial-510
export SSL_CERT_FILE="$(python3 -c 'import certifi; print(certifi.where())')"
```

**Windows (PowerShell):**

```powershell
$env:ESPFLASH_PORT = 'COM3'
```

### Normal C6 Flow

```bash
cargo c6b
cargo c6r
```

### Port selection for flashing and running program

(1) `espflash list-ports`
(2) Export port definition:

(a) MacOS: `export ESPFLASH_PORT=/dev/cu.usbmodem5101` (change to correct port)
(b) Windows: `$env:ESPFLASH_PORT = 'COM6'` (change to correct port)

(3) Check

(a) MacOS: `echo $ESPFLASH_PORT`
(b) Windows: `echo $env:ESPFLASH_PORT`

### Full Recovery (if boot issues return)

**macOS / Linux:**

```bash
./scripts/recover_c6_flash.sh /dev/cu.usbserial-510
```

**Windows (PowerShell):**

```powershell
pwsh -File scripts/recover_c6_flash.ps1 COM3
```

This script does:

- `cargo c6b`
- `espflash erase-flash`
- `cargo c6r` (flash + monitor)

### Bootloader Entry (if connect fails)

If `espflash` cannot connect:

1. Hold `BOOT`
2. Tap `RESET`/`EN`
3. Release `BOOT` after about 1 second
4. Re-run the command

### Known Symptoms and Meaning

- `Segment 0 load address ... doesn't match data ...`
  - Factory app image at `0x10000` is invalid for current bootloader/image format.
  - Use the recovery script above.

- `Project name: libespidf` followed by `main_task: Returned from app_main()`
  - Device is running a generic ESP-IDF image, not this Rust firmware.
  - Reflash with `cargo c6r` (or run recovery script).

- `Detected size(8192k) larger than the size in the binary image header(2048k)`
  - Firmware header flash size did not match hardware.
  - Fixed by setting in `sdkconfig.defaults`:
    - `CONFIG_ESPTOOLPY_FLASHSIZE_8MB=y`
    - `CONFIG_ESPTOOLPY_FLASHSIZE="8MB"`

## Known Limitation (ESP32-S3 QEMU)

- In QEMU (`esp32s3` machine), firmware variants that pull in `esp-idf-hal::gpio` may stall during early startup before `main_task: Calling app_main()`.
- In this state, Rust `info!` application logs do not appear because `app_main` is never reached.
- A staged probe in a safety clone confirmed that raw `esp_idf_sys` GPIO calls can still run under QEMU, while `esp-idf-hal::gpio` usage triggers the pre-`app_main` stall in this environment.
- This appears to be a QEMU/runtime compatibility limitation, not a confirmed hardware issue.

Temporary guidance:

- For real hardware, keep using the standard `esp-idf-hal` GPIO implementation.
- For QEMU debugging on ESP32-S3, use a QEMU-only GPIO abstraction/path that avoids `esp-idf-hal::gpio` imports.

QEMU compatibility mode (uses `esp_idf_sys` GPIO path for alarm/async input):

Recommended command (logged + scripted input):

```bash
scripts/run_qemu_s3_with_gpio_script.sh /tmp/qemu_gpio_events.txt
```

This helper uses the logged runner automatically and writes a timestamped QEMU
log on every launch.

If you want the logged runner directly:

```bash
scripts/run_qemu_s3_logged.sh /tmp/qemu_gpio_events.txt
```

For an interactive prompt that avoids hardcoded paths:

```bash
scripts/run_qemu_s3_logged_prompt.sh
```

Prompt options include:

- Use sample gpio event file
- Enter custom gpio script path
- Run without gpio script

The log is saved under:

`.vscode/qemu-runs/qemu-s3-<UTC timestamp>.log`

Sample gpio event file in the repo:

`sample_qemu_gpio_events.txt`

### QEMU Scripted GPIO Input Simulation

When running with `qemu_gpio_compat`, you can inject GPIO level changes from a timeline script.

Supported script event format:

`<time> <unit> Gpio(<pin>) <HIGH|LOW>`

Examples:

- `2 s Gpio(1) HIGH`
- `5 s Gpio(1) LOW`
- `8 s Gpio(3) HIGH`
- `12 s Gpio(7) HIGH`
- `18 s Gpio(7) LOW`
- `20 s Gpio(3) LOW`

End-of-script sentinel:

- `Gpio(255)` is reserved as a virtual sentinel in `qemu_gpio_compat` mode.
- When the parser reaches this event, script parsing stops and all later lines are ignored.
- Recommended pattern: keep `Gpio(255)` as the final event in the script.

Runtime summary logs at sentinel:

- When the sentinel event is consumed, the firmware logs:
  - `All simulated qemu gpio events have been consumed`
- Immediately after that, the firmware logs a per-pin/per-state timeline summary based on the script event offsets, for example:
  - `GPIO1 High: 2 sec`
  - `GPIO1 Low: 5 sec`
  - `GPIO3 High: 8 sec`
  - `GPIO3 Low: 20 sec`
  - `GPIO7 High: 12 sec, 66 sec, 81 sec`
  - `GPIO7 Low: 18 sec, 67 sec, 82 sec`
- Final line:
  - `Total number of simulated GPIO event triggers: 10`
- Notes:
  - The sentinel pin (`GPIO255`) marks completion and is not counted in the trigger total.
  - Alarm pin transitions are included in this summary, but are not treated as sensor activity updates.

Example script with sentinel as final event:

```text
2 s Gpio(1) HIGH,
5 s Gpio(1) LOW,
8 s Gpio(3) HIGH,
12 s Gpio(7) HIGH,
18 s Gpio(7) LOW,
20 s Gpio(3) LOW,
66 s Gpio(7) HIGH,
67 s Gpio(7) LOW,
81 s Gpio(7) HIGH,
82 s Gpio(7) LOW,
83 s Gpio(255) HIGH,
```

Script file (comma-separated and/or one event per line):

```bash
cat > /tmp/qemu_gpio_events.txt <<'EOF'
2 s Gpio(1) HIGH,
5 s Gpio(1) LOW,
8 s Gpio(3) HIGH,
12 s Gpio(7) HIGH,
18 s Gpio(7) LOW,
20 s Gpio(3) LOW
EOF

export QEMU_GPIO_SCRIPT_FILE=/tmp/qemu_gpio_events.txt
CARGO_FEATURES=qemu_gpio_compat scripts/run_qemu_s3.sh
```

Logged one-command helper (recommended):

```bash
scripts/run_qemu_s3_with_gpio_script.sh /tmp/qemu_gpio_events.txt
```

The helper script automatically enables `qemu_gpio_compat`, embeds your script
at build time, and runs the logged QEMU launcher.

`scripts/run_qemu_s3_with_gpio_script.sh` delegates to `scripts/run_qemu_s3_logged.sh`,
so each run is also saved under `.vscode/qemu-runs/`.

After quitting QEMU (`Ctrl+A`, then `X`), you can verify/cleanup leftovers with:

```bash
scripts/qemu_ensure_stopped.sh
```

Check-only mode (no kill):

```bash
scripts/qemu_ensure_stopped.sh --check-only
```

To monitor the workspace QEMU runtime log without typing `tail` flags:

```bash
scripts/qemu_tail_log.sh
```

Optional line count:

```bash
scripts/qemu_tail_log.sh 400
```

Notes:

- Supported units: `s`, `sec`, `second(s)`, `ms`, `millisecond(s)`.
- GPIO states are case-insensitive (`HIGH`/`LOW` or `1`/`0`).
- If no script is provided, simulated inputs stay LOW.
- When `QEMU_GPIO_SCRIPT_FILE` is set, `build.rs` also tracks that file with `rerun-if-changed`, so editing the script triggers re-embed on the next build.
- Default builds are unchanged.
- This mode is intended for QEMU troubleshooting and is not required for hardware flashing.

### QEMU Startup Fix

If you want the full startup-debugging postmortem and the workaround that was needed to reach `app_main()` and Rust `main()`, see [docs/qemu-startup-fix.md](docs/qemu-startup-fix.md).

### Reusing QEMU Debug Setup in Other Projects

If you want to apply a similar QEMU + VS Code + GDB setup in another Rust project, see [docs/qemu-debug-reuse-guide.md](docs/qemu-debug-reuse-guide.md).

## Known Warnings

- `W (...) i2c: This driver is an old driver, please migrate your application code to adapt driver/i2c_master.h`
  - This warning is emitted by ESP-IDF itself (`components/driver/i2c/i2c.c`) during startup.
  - Current app code in this repository does not call legacy I2C APIs directly.
  - It is non-fatal and does not block startup or GPIO monitoring.
  - Treat as informational for now; revisit when upgrading ESP-IDF/esp-idf-hal to versions that fully transition off legacy driver paths.
