# SPEC-001: GoXLR Mini (`1220:8fe4`) Clean-Room USB & DCP Wire Specification

## 1. USB Identity & Audio Channel Map
- **Device:** `VID 0x1220`, `PID 0x8fe4` (`TC-HELICON GoXLR Mini`).
- **Kernel Audio Quirk:** Linux mainline `snd-usb-audio` (`IMPLICIT_FB_SKIP_DEV(0x1220, 0x8fe4)` in 5.15.46+ / 5.18.3+ / 5.19+).
- **USB Playback (10 ch):** `0-1` System, `2-3` Game, `4-5` Chat, `6-7` Music, `8-9` Sample.
- **USB Capture (6 ch):** `0-1` Broadcast Stream Mix, `2-3` Chat Mic, `4-5` Sample.

## 2. Cold-Boot Activation Sequence
Freshly USB-powered devices stall DCP transfers until activated:
1. Probe `ResetCommandIndex`: USB Control OUT (`Vendor`, `Interface`, `bRequest = 1`, `wValue = 0`, `wIndex = 0`, `data = []`). If ready, flush `bRequest = 3` (`1040 B` IN).
2. On `Pipe` stall: detach kernel driver if active and claim Interface `0`.
3. Issue Vendor IN (`bRequest = 0`, `wValue = 0`, `wIndex = 0`, `len = 24`). Validate little-endian `u32` magic constants:
   - `[0..4] == 0x0406_1973`
   - `[4..8] == 0x1810_1966`
4. Issue UAC Class OUT (`Class`, `Interface`, `bRequest = 1 (SET_CUR)`, `wValue = 0x0100`, `wIndex = 0x2900`, `data = [0x80, 0xbb, 0x00, 0x00]` for `48000 Hz`).
5. Release Interface `0` and trigger USB device reset so `snd-usb-audio` binds clean audio endpoints, then pause briefly and send `ResetCommandIndex` + flush.
6. **Steady-State Constraint:** Interface `0` MUST NOT remain claimed during steady-state polling or control writes.

## 3. DCP Framing (16-Byte Header + Body)
- **Control transfers:** Request OUT `Vendor, Interface, bRequest = 2, wValue = 0, wIndex = 0`; Response IN `Vendor, Interface, bRequest = 3, wValue = 0, wIndex = 0, max_len = 1040`.
- **16-byte LE header:**
  - `[0..4]`: `command_id: u32 = (category << 12) | sub_index`
  - `[4..6]`: `body_len: u16` (`<= 1024`)
  - `[6..8]`: `command_index: u16` (`1..=65535`, wrapped via `ResetCommandIndex`)
  - `[8..12]`: `status: u32` (`0` on request; `0 = OK`, nonzero = firmware error on reply)
  - `[12..16]`: reserved `0`
- **Mini Timing & Resync:** Minimum `10 ms` turnaround pacing between transactions, up to `20` `Pipe` retries, and `ResetCommandIndex` + flush + `1` retry on `command_index` mismatch.

## 4. Mini Runtime DCP Allowlist vs Rejected Opcodes
- **Allowed categories:** `0x000` (`SystemInfo`/`Reset`), `0x800` (`GetButtonStates`), `0x803` (`SetColourMap`: `520 B` on `>= 1.1.8.0`, `328 B` on `< 1.1.8.0`), `0x804` (`SetRouting`: `26 B` on `>= 1.3.0.0`, `22 B` on `< 1.3.0.0`), `0x805` (`SetFader`), `0x806` (`SetChannelVolume`), `0x808` (`SetButtonStates`), `0x809` (`SetChannelState`), `0x80b` (`SetMicrophoneParameters`: 6-band EQ, Gate, Comp, Bleep, Mic Gain), `0x80c` (`GetMicrophoneLevel`), `0x80f` (`GetHardwareInfo`), `0x816` (`SetAnimationMode`, rejecting `Ripple`, `mod1 <= 100`, `mod2 <= 100`), `0x817` (`SetChannelMixes`, `8 B`), `0x818` (`SetMonitoredMix`, `1 B`).
- **Strictly rejected:** `0x802` (Scribble), `0x80a` / `0x811` (Encoders), `0x814` (Bar LED meters), `0x004` / `0x810` (Flash firmware actions).
