# AGENTS.md — `goxlr-mini-rs`

## Clean-Room & Safety Contract
- **Scope:** Strictly scoped to **TC-Helicon GoXLR Mini (`VID 0x1220`, `PID 0x8fe4`)**. Never copy proprietary vendor binaries, extracted strings, or decompiled artifacts into this repository.
- **USB / ALSA Isolation:** Steady-state DCP commands and `GetButtonStates` polling MUST run on Linux without holding Interface `0` claimed so `snd-usb-audio` / PipeWire streams never disconnect. Temporary Interface `0` claim + USB reset is allowed ONLY during cold-boot activation (`bRequest=0` magic validation + UAC `SET_CUR 48000 Hz`).
- **Opcode Safety:** Reject Full-only opcodes (`0x802` scribble, `0x80a`/`0x811` encoders, `0x814` bar meters), `Ripple` LED animation on `0x816`, and flash-write commands (`0x004`, `0x810`) in `goxlr-mini-proto`.
- **Verification:** Avoid `unwrap()`/`expect()` outside `#[cfg(test)]`. Run `task check` (`fmt`, `clippy -- -D warnings`, workspace + mock IPC tests, `cargo kani --package goxlr-mini-proto`, release build) before committing.
