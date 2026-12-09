# ADR-0001: Pure-Rust GoXLR-Mini Controller Suite (`goxlr-mini-rs`)

- **Status:** Accepted
- **Date:** 2026-12-09
- **Decisions:** `G-P0-1`, `G-P0-2`, `G-P0-3`, `G-P0-4`

## Context
Broadcast/comms audio runs on the **TC-Helicon GoXLR Mini** (`1220:8fe4`), physically isolated from guitar capture/monitoring on the **Focusrite Scarlett Solo 3rd Gen** (`1235:8211`). Clean-room specification work (`[GoXLR-M1]`) identified the Mini's exact USB initialization and DCP opcode subset (`0x000`–`0x818`), missing magic-constant validation in existing tooling (`0x04061973`/`0x18101966`), firmware-gated `0x804` routing buffer lengths (`22 B` vs `26 B`), Mini-specific `0x80b` 6-band EQ/Gate/Comp paths, and non-motorized physical fader ergonomics.

## Decision
1. **`G-P0-1` — Greenfield Clean-Room Workspace (`MIT OR Apache-2.0`):** Implement all protocol codecs, USB transport, daemon, CLI, and GUI from clean-room wire specifications under Rust `1.100.1`. Use pure-Rust `nusb` (`0.2.9`) over Linux `usbfs` ioctls so zero `libusb-1.0-devel` package is required.
2. **`G-P0-2` — Dedicated Repository:** Host at `/home/nanoninja/Documents/code/EpicBlackWolfZ/goxlr-mini-rs`.
3. **`G-P0-3` — Control Surfaces in v1:** Deliver `goxlr-minid` (Unix socket daemon + systemd user unit), `goxlrctl` (CLI + TOML profile sync), **and** a minimal Wayland-native **GPUI** (`0.2.2`, `font-kit` + `wayland`, no X11 deps) GUI `goxlr-mini-ui`.
4. **`G-P0-4` — Soft-Pickup Fader Sync:** On boot/profile load (`SyncMode::SoftPickup`), preserve physical pot positions without sudden gain jumps until each fader physically crosses its software target within deadband (with explicit `apply --force` override when full overwrite is desired).

## Guardrails & Rollback
- Exclude Full-only opcodes (`0x802`, `0x80a`, `0x811`, `0x814`), `Ripple` LED animations (`0x816`), and flash-write opcodes (`0x004`, `0x810`), enforced both at type-level and by Kani proofs.
- Never claim USB Interface `0` during steady-state polling so ALSA/PipeWire streams remain uninterrupted.
- **Rollback:** Disable/stop user systemd service `goxlr-minid.service` and remove binaries from `~/.cargo/bin/`.
