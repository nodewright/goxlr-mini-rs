# goxlr-mini-rs

Clean-room pure-Rust controller suite for the **TC-Helicon GoXLR Mini** (`1220:8fe4`) on Linux:

- **`goxlr-mini-proto`** — Zero-dependency clean-room DCP wire protocol (`0x000`–`0x818` Mini subset), `22 B`/`26 B` L/R routing, `8 B`/`10 B` submixes, Mini 6-band EQ / Gate / Compressor + `+48V` condenser phantom guard, `328 B`/`520 B` LED maps + `0x808` button states, soft-pickup non-motorized fader state machine, and Kani formal proofs.
- **`goxlr-mini-usb`** — Pure-Rust `nusb` USB transport (zero `libusb-1.0-devel` needed) + deterministic `MockUsbTransport` with cold-boot `0x04061973`/`0x18101966` magic validation, UAC `48000 Hz` clock activation, `10 ms` command pacing, and command-index wrap/resync.
- **`goxlr-minid` & `goxlrctl`** — Lightweight Unix domain socket daemon (`--mock` supported, Cough & Bleep hardware button support), CLI controller, and declarative TOML presets (`~/.config/goxlr-mini/presets/`).
- **`goxlr-mini-ui`** — Minimal Wayland-native GPUI (`0.2.2`, zero X11 runtime dependencies) desktop controller with live 150 ms polling and one-click preset switching.

## Quickstart

```bash
task check    # fmt, clippy -D warnings, unit + mock-USB + IPC + UI tests, Kani proofs, release binaries
task install  # install goxlr-minid, goxlrctl, and goxlr-mini-ui into ~/.cargo/bin and ~/.local/bin
```

### Everyday Control & Presets

```bash
goxlrctl status
goxlrctl mic condenser 30                # enables +48V phantom power with 30 dB gain
goxlrctl preset list                     # lists ~/.config/goxlr-mini/presets/*.toml
goxlrctl preset apply jam-discord        # switches active profile with SoftPickup protection
goxlrctl route line-in chat-mic true     # optional guitar-to-Discord toggle
```

See [docs/guides/dual-interface-rig.md](docs/guides/dual-interface-rig.md) for dual-interface Scarlett Solo + GoXLR Mini analog bridge wiring and [docs/adr/ADR-0001-goxlr-mini-rs.md](docs/adr/ADR-0001-goxlr-mini-rs.md) for architectural decisions.

## Formal Verification

All protocol codecs, opcode allowlists (rejecting GoXLR Full-only and flash-write opcodes), `0x80f` 24-byte hardware info unpacking, `0x80b` condenser `+48V` phantom-power isolation, and soft-pickup invariants are checked via Kani (`0.68.0`):

```bash
cargo kani --package goxlr-mini-proto
```

## References & Attribution

- [**`GoXLR-on-Linux/goxlr-utility`**](https://github.com/GoXLR-on-Linux/goxlr-utility) (MIT) — Clean-room community GoXLR USB/DCP wire-protocol research that informed this Mini-only implementation.
- [**`nusb`**](https://github.com/kevinmehall/nusb) (MIT / Apache-2.0) — Pure-Rust Linux `usbfs` USB library.
- [**`gpui`**](https://github.com/zed-industries/zed) (Apache-2.0, Zed Industries) — Wayland-native GPU UI framework powering `goxlr-mini-ui`.
- [**Kani Rust Verifier**](https://github.com/model-checking/kani) — Model checking for wire-safety invariants.

See [NOTICE](NOTICE) for complete attributions. Dual-licensed under MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`).

## Disclaimer & Trademarks

`goxlr-mini-rs` is an independent, unofficial open-source project and is not affiliated with, endorsed by, or sponsored by TC-Helicon or Music Tribe. "TC-Helicon" and "GoXLR" are trademarks of Music Tribe Global Brands Ltd., used strictly to identify hardware compatibility.
