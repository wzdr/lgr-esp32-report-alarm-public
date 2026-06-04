# QEMU Debug Feature

This document describes how one-click QEMU debugging works in this workspace.

## Overview

The working debug path is the VS Code launch configuration `Debug: QEMU` in
[.vscode/launch.json](.vscode/launch.json).

At launch time, VS Code executes:

1. `preLaunchTask`: `QEMU: Start` — builds firmware, generates flash image, starts QEMU
2. GDB attaches to QEMU gdbstub on `localhost:1234`
3. `postDebugTask`: `QEMU: Stop` — kills QEMU and clears the PID file

## Components

| File                                           | Role                                 |
| ---------------------------------------------- | ------------------------------------ |
| [.vscode/launch.json](.vscode/launch.json)     | VS Code debug launch configuration   |
| [.vscode/tasks.json](.vscode/tasks.json)       | `QEMU: Start` and `QEMU: Stop` tasks |
| [.vscode/qemu-start.sh](.vscode/qemu-start.sh) | Build, image generation, QEMU launch |
| [.vscode/qemu-stop.sh](.vscode/qemu-stop.sh)   | Kill QEMU, clear port 1234           |

## Startup Flow (`QEMU: Start`)

1. Clears old run log (`.vscode/qemu.log`).
2. Builds Rust firmware with `cargo build --target xtensa-esp32s3-espidf`.
   embuild manages the ESP-IDF toolchain — no manual env-var setup needed.
3. Generates `result.bin` (merged bootloader + partition table + app) via
   `espflash save-image --chip esp32s3 --merge --flash-size 8mb`.
4. Writes a startup guard block to `.vscode/qemu.log`:
   - UTC build time
   - short git SHA
   - `result.bin` size in bytes
   - ELF path
5. Stops any stale QEMU instance / listeners on port 1234.
6. Starts QEMU detached (`-s -S`) with the GDB stub listening on `localhost:1234`.
7. Waits until the port 1234 listener belongs to the newly started QEMU PID.

This keeps source, ELF, and flash image in sync for every debug session.

## How to Start a Debug Session

1. Open VS Code in this workspace.
2. Go to **Run and Debug** (`⇧⌘D`).
3. Select **Debug: QEMU** from the launch dropdown.
4. Press **Start Debugging** (`F5`).

VS Code will build, launch QEMU, attach GDB, and break at `app_main`.

## Breakpoint Behavior

QEMU gdbstub does not supply hardware breakpoints for this target.
The launch config therefore uses software breakpoints, which work reliably:

```json
"set breakpoint always-inserted on"
"tbreak app_main"
```

Set additional breakpoints in the VS Code editor after the debugger attaches.

## Key Paths (local machine)

| Resource           | Path                                                                                                           |
| ------------------ | -------------------------------------------------------------------------------------------------------------- |
| QEMU binary        | `/Users/macwz/MyDocuments/RUST_Development/ESPRESSIF_QEMU/qemu/build/qemu-system-xtensa-unsigned`              |
| QEMU ROM dir       | `/Users/macwz/MyDocuments/RUST_Development/ESPRESSIF_QEMU/qemu/build/qemu-bundle/opt/homebrew/share/qemu`      |
| GDB binary         | `/Users/macwz/.espressif/tools/xtensa-esp-elf-gdb/16.3_20250913/xtensa-esp-elf-gdb/bin/xtensa-esp32s3-elf-gdb` |
| ELF (debug build)  | `target/xtensa-esp32s3-espidf/debug/lgr-esp32-report-alarm`                                                    |
| Merged flash image | `result.bin` (generated, not committed)                                                                        |

## Runtime Files (not committed)

| File               | Purpose                                              |
| ------------------ | ---------------------------------------------------- |
| `result.bin`       | Merged flash image, regenerated on each debug launch |
| `.vscode/qemu.pid` | PID of the running QEMU process                      |
| `.vscode/qemu.log` | QEMU stdout/stderr + startup guard block             |

## Reference: Manual QEMU Commands

Build and generate image manually:

```sh
cargo build --target xtensa-esp32s3-espidf

espflash save-image \
  --chip esp32s3 --merge --flash-size 8mb \
  target/xtensa-esp32s3-espidf/debug/lgr-esp32-report-alarm \
  result.bin
```

Run QEMU in debug-halt mode (GDB stub on port 1234):

```sh
/Users/macwz/MyDocuments/RUST_Development/ESPRESSIF_QEMU/qemu/build/qemu-system-xtensa-unsigned \
  -s -S -nographic \
  -machine esp32s3 \
  -drive file=result.bin,if=mtd,format=raw \
  -L /Users/macwz/MyDocuments/RUST_Development/ESPRESSIF_QEMU/qemu/build/qemu-bundle/opt/homebrew/share/qemu
```

Attach GDB manually:

```sh
/Users/macwz/.espressif/tools/xtensa-esp-elf-gdb/16.3_20250913/xtensa-esp-elf-gdb/bin/xtensa-esp32s3-elf-gdb \
  target/xtensa-esp32s3-espidf/debug/lgr-esp32-report-alarm \
  -ex "target extended-remote localhost:1234" \
  -ex "set remotetimeout 20" \
  -ex "tbreak app_main" \
  -ex "continue"
```

## Reference Project

This setup was modeled after the working proof-of-concept in:

`/Users/macwz/MyDocuments/ESP-IDF/qemu-test-1`

That project is a minimal C/ESP-IDF app that demonstrated QEMU + GDB on ESP32-S3.
The key pattern (detached QEMU process + gdbstub on 1234 + VS Code `cppdbg` launch) is identical here, adapted for Rust / embuild / espflash.
