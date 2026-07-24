# Reusing This QEMU Debug Setup in Other Projects

This repository includes a working ESP32-S3 QEMU + GDB workflow. You can reuse the same pattern in other Rust projects.

## What You Can Reuse As-Is

- VS Code `cppdbg` remote attach flow
- QEMU start/stop task pattern
- GDB remote attach to `127.0.0.1:<port>`
- Symbol load from your built ELF

## What Usually Needs Changes

1. `program` path in `launch.json`
2. Entry breakpoints (for example `app_main`, Rust `main`, `_start`, or `Reset`)
3. Target triple and build command in your QEMU start script
4. QEMU machine/load options for your chip and image format

## Two Recommended Debug Profiles

1. **Attach Only**
   - `stopAtConnect: true`
   - Useful for startup issues and early boot debugging

2. **Fast Attach**
   - `stopAtConnect: false`
   - Useful for day-to-day application debugging

## Important Notes

- QEMU behavior can differ from hardware.
- Workarounds in this repository are specific to this project and chip/runtime combination.
- If you copy this setup to another project, start minimal and add breakpoints/options incrementally.
