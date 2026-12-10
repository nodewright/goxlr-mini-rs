# Dual-Interface Rig Guide: Scarlett Solo 3G + GoXLR Mini + Rode NT1-A

Permanent hardware wiring, USB controller isolation, Rode NT1-A (`+48V`) GoXLR Mini preset layout, and operating modes for Linux PipeWire workstations.

## Physical Wiring & Clock Separation

- **Focusrite Scarlett Solo 3rd Gen (`1235:8211`)** sits on a dedicated CPU-direct xHCI controller (`0000:2f:00.3` on AMD X570) and owns guitar DI capture (`Ch 2 INST`, `+12.5 dBu` ref, `Direct Monitor = OFF`) and live Carla/Ardour monitoring (`48 kHz / 128 frames`).
- **TC-Helicon GoXLR Mini (`1220:8fe4`)** sits on a separate chipset xHCI controller (`0000:2a:00.1`), powers the **Rode NT1-A** condenser mic (`mic_type = "Condenser"`, `+48V` enabled, `gain_db = 30`), and mixes desktop/game/chat streams alongside wet guitar via a **dual 1/4" TS -> 3.5 mm TRS Y-cable** from Scarlett Rear `Line Out` (Monitor knob ~11–12 o'clock) into GoXLR Mini `Line In`.
- PipeWire never bridges USB sample clocks between Scarlett and GoXLR; both remain clock-independent.

## Presets (`~/.config/goxlr-mini/presets/`)

All presets use `sync_mode = "SoftPickup"` and Rode NT1-A Condenser tuning (`+48V`, `30 dB` gain, 6-band EQ `-2 dB @ 90 Hz` + `+1 dB @ 3 kHz/8 kHz`, Gate `-46 dB`, Comp `4:1 @ -18 dB`):

1. **`everyday-discord.toml`** (`profile.toml` default):
   - Faders: `Mic`, `System`, `Game`, `Chat` (`LineIn -> ChatMic` OFF).
   - Used in **Direct Wireless** everyday mode (`CORSAIR VIRTUOSO XT` wireless desktop playback + `GoXLRMini Chat Mic` for Discord).
2. **`jam-discord.toml`**:
   - Faders: `Mic`, `LineIn` (Guitar), `Game`, `Chat`.
   - Headset 3.5 mm aux plugged into GoXLR Mini front Headphones jack; `LineIn -> Headphones, BroadcastMix` ON (`ChatMic` OFF by default; toggle with `goxlrctl route line-in chat-mic true|false`).
3. **`studio-record.toml`**:
   - Mutes `LineIn` and clears `LineIn` routes so GoXLR cannot bleed while monitoring directly from Scarlett Solo's front 1/4" headphone jack in Ardour (`Multitrack-Recording`).

## Switching Commands

```bash
goxlrctl apply ~/.config/goxlr-mini/presets/everyday-discord.toml
goxlrctl apply ~/.config/goxlr-mini/presets/jam-discord.toml
goxlrctl apply ~/.config/goxlr-mini/presets/studio-record.toml
goxlrctl route line-in chat-mic true   # share guitar with Discord
goxlrctl route line-in chat-mic false  # private guitar monitor
goxlrctl status
```

See also the workstation template guide at `~/Music/Templates/AUDIO-RIG-GUIDE.md`.
