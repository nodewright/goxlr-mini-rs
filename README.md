# goxlr-mini-rs

Clean-room pure-Rust controller suite for the **TC-Helicon GoXLR Mini** (`1220:8fe4`) on Linux:
- **`goxlr-mini-proto`** — Zero-dependency clean-room DCP wire protocol (`0x000`–`0x818` Mini subset), `22 B`/`26 B` Mix2 routing, Mini 6-band EQ/Gate/Comp, soft-pickup non-motorized fader state machine, and Kani formal proofs.
- **`goxlr-mini-usb`** — Pure-Rust `nusb` USB transport (zero `libusb-1.0-devel` needed) + deterministic `MockUsbTransport` with cold-boot `0x04061973`/`0x18101966` magic check, UAC `48000 Hz` activation, `10 ms` command pacing, and command-index wrap/resync.
- **`goxlr-minid` & `goxlrctl`** — Lightweight Unix domain socket daemon (`--mock` supported) and CLI controller + declarative TOML profiles.
- **`goxlr-mini-ui`** — Minimal Wayland-native GPUI (`0.2.2`) desktop controller sharing the daemon IPC protocol.

## Quickstart
```bash
task check    # fmt, clippy, unit + mock-USB + IPC tests, Kani proofs, release binaries
task install  # install goxlr-minid, goxlrctl, goxlr-mini-ui into ~/.cargo/bin and ~/.local/bin
```
