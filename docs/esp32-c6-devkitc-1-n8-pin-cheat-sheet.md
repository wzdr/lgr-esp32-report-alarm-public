# ESP32-C6-DevKitC-1-N8 Pin Cheat Sheet

Applies to:

- Espressif ESP32-C6-DevKitC-1-N8
- Boards marketed as ESP32-C6-DEV-KIT-N8 that state pinout compatibility with DevKitC-1

Use this as a quick project reference. Always verify your exact board silkscreen before wiring.

## Quick Facts

- MCU module: ESP32-C6-WROOM-1-N8 (8 MB flash)
- Onboard RGB LED: GPIO8
- Default UART0 pins: TX GPIO16, RX GPIO17
- Native USB signal pins: GPIO13 (D+), GPIO12 (D-)

## Strapping Pins (Boot-Sensitive)

Avoid forcing these pins high or low during reset/power-up unless intentional:

- GPIO4
- GPIO5
- GPIO8
- GPIO9
- GPIO15

Practical rule:

- Do not connect hard pull-ups or pull-downs on these lines without checking boot mode requirements.

## Header Mapping (Commonly Used GPIOs)

From the official DevKitC-1 header tables (J1 and J3):

- GPIO0
- GPIO1
- GPIO2
- GPIO3
- GPIO4
- GPIO5
- GPIO6
- GPIO7
- GPIO8
- GPIO9
- GPIO10
- GPIO11
- GPIO12
- GPIO13
- GPIO15
- GPIO16 (U0TXD)
- GPIO17 (U0RXD)
- GPIO18
- GPIO19
- GPIO20
- GPIO21
- GPIO22
- GPIO23

Also available on headers:

- 3V3
- 5V
- GND
- RST

## Recommended Pin Choices by Function

General digital IO (safe defaults):

- GPIO2, GPIO3, GPIO6, GPIO7, GPIO10, GPIO11, GPIO18, GPIO19, GPIO20, GPIO21, GPIO22, GPIO23

UART (console/default):

- TX: GPIO16
- RX: GPIO17

I2C candidates:

- SDA: GPIO6
- SCL: GPIO7
  Alternative pair often seen in examples:
- SDA: GPIO3
- SCL: GPIO4 (boot-sensitive, use with care)

SPI candidates (example-friendly):

- SCLK: GPIO6
- MOSI: GPIO7
- MISO: GPIO2 (or another free GPIO depending on routing)
- CS: GPIO10

LED output:

- External LED: prefer non-strapping pins such as GPIO18 or GPIO19
- Onboard RGB LED control line: GPIO8 (strapping pin, already used by board design)

## Pins to Treat Carefully in Projects

- GPIO8: onboard RGB plus strapping
- GPIO12 and GPIO13: native USB D-/D+
- GPIO16 and GPIO17: default serial console
- Strapping pins: GPIO4, GPIO5, GPIO8, GPIO9, GPIO15

## Bring-Up Checklist

1. Confirm board label matches ESP32-C6 DevKitC-1 compatible pinout.
2. Start with UART logging on GPIO16/GPIO17 and a simple blink on GPIO18 or GPIO19.
3. Avoid strapping pins for first boot tests.
4. Only repurpose USB or UART pins if you are sure you do not need that interface at runtime.

## Official References

- Espressif user guide:
  https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c6/esp32-c6-devkitc-1/user_guide.html
- Pin layout section:
  https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c6/esp32-c6-devkitc-1/user_guide.html#pin-layout
- Waveshare board page (states DevKitC-1 pinout compatibility):
  https://www.waveshare.com/wiki/ESP32-C6-DEV-KIT-N8
