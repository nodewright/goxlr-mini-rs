//! GoXLR Mini channels, faders, `0x804` routing (`22 B`/`26 B`), submixes, and buttons.

use serde::{Deserialize, Serialize};

use crate::dcp::ProtoError;
use crate::firmware::FirmwareVersion;

/// Four physical non-motorized faders on the GoXLR Mini.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum FaderId {
    A = 0,
    B = 1,
    C = 2,
    D = 3,
}

impl FaderId {
    pub const ALL: [Self; 4] = [Self::A, Self::B, Self::C, Self::D];

    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::A => "Fader A",
            Self::B => "Fader B",
            Self::C => "Fader C",
            Self::D => "Fader D",
        }
    }
}

/// GoXLR Mini channel identifiers (`0..=10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum ChannelId {
    Mic = 0,
    LineIn = 1,
    Console = 2,
    System = 3,
    Game = 4,
    Chat = 5,
    Sample = 6,
    Music = 7,
    Headphones = 8,
    MicMonitor = 9,
    LineOut = 10,
}

impl ChannelId {
    pub const ALL: [Self; 11] = [
        Self::Mic,
        Self::LineIn,
        Self::Console,
        Self::System,
        Self::Game,
        Self::Chat,
        Self::Sample,
        Self::Music,
        Self::Headphones,
        Self::MicMonitor,
        Self::LineOut,
    ];

    /// Subset of channels assignable to Mini physical faders and submixes.
    pub const MIXABLE: [Self; 8] = [
        Self::Mic,
        Self::LineIn,
        Self::Console,
        Self::System,
        Self::Game,
        Self::Chat,
        Self::Sample,
        Self::Music,
    ];

    #[must_use]
    pub const fn wire_id(self) -> u8 {
        self as u8
    }
}

/// Routing matrix input rows (`0x804` DCP `sub_index`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum InputDevice {
    Microphone = 0x02,
    LineIn = 0x06,
    Console = 0x08,
    System = 0x0a,
    Game = 0x0c,
    Chat = 0x0e,
    Samples = 0x10,
    Music = 0x04,
}

impl InputDevice {
    pub const ALL: [Self; 8] = [
        Self::Microphone,
        Self::Music,
        Self::Game,
        Self::Chat,
        Self::Console,
        Self::LineIn,
        Self::System,
        Self::Samples,
    ];

    #[must_use]
    pub const fn wire_sub_index(self) -> u16 {
        self as u16
    }
}

/// Routing matrix output columns on GoXLR Mini.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(usize)]
pub enum OutputDevice {
    Headphones = 0,
    BroadcastMix = 1,
    LineOut = 2,
    ChatMic = 3,
    Sampler = 4,
    Mix2 = 5,
}

impl OutputDevice {
    pub const ALL: [Self; 6] = [
        Self::Headphones,
        Self::BroadcastMix,
        Self::LineOut,
        Self::ChatMic,
        Self::Sampler,
        Self::Mix2,
    ];
}

/// Stereo slot index pairs inside GoXLR Mini `0x804` routing table (`13` u16 LE slots max = `26 B`).
const ROUTING_ON_VALUE: u16 = 0x2000;

/// Single input's 13 stereo/routing slots serialized to `22 B` (`< 1.3.0.0`) or `26 B` (`>= 1.3.0.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RoutingRow {
    pub headphones: bool,
    pub broadcast_mix: bool,
    pub line_out: bool,
    pub chat_mic: bool,
    pub sampler: bool,
    pub mix2: bool,
}

impl RoutingRow {
    #[must_use]
    pub const fn get(&self, out: OutputDevice) -> bool {
        match out {
            OutputDevice::Headphones => self.headphones,
            OutputDevice::BroadcastMix => self.broadcast_mix,
            OutputDevice::LineOut => self.line_out,
            OutputDevice::ChatMic => self.chat_mic,
            OutputDevice::Sampler => self.sampler,
            OutputDevice::Mix2 => self.mix2,
        }
    }

    pub fn set(&mut self, out: OutputDevice, enabled: bool) {
        match out {
            OutputDevice::Headphones => self.headphones = enabled,
            OutputDevice::BroadcastMix => self.broadcast_mix = enabled,
            OutputDevice::LineOut => self.line_out = enabled,
            OutputDevice::ChatMic => self.chat_mic = enabled,
            OutputDevice::Sampler => self.sampler = enabled,
            OutputDevice::Mix2 => self.mix2 = enabled,
        }
    }
}

/// Full Mini routing matrix across all 8 input rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutingMatrix {
    pub microphone: RoutingRow,
    pub music: RoutingRow,
    pub game: RoutingRow,
    pub chat: RoutingRow,
    pub console: RoutingRow,
    pub line_in: RoutingRow,
    pub system: RoutingRow,
    pub samples: RoutingRow,
}

impl Default for RoutingMatrix {
    fn default() -> Self {
        Self {
            microphone: RoutingRow {
                broadcast_mix: true,
                chat_mic: true,
                ..RoutingRow::default()
            },
            music: RoutingRow {
                headphones: true,
                broadcast_mix: true,
                ..RoutingRow::default()
            },
            game: RoutingRow {
                headphones: true,
                broadcast_mix: true,
                ..RoutingRow::default()
            },
            chat: RoutingRow {
                headphones: true,
                broadcast_mix: true,
                ..RoutingRow::default()
            },
            console: RoutingRow {
                headphones: true,
                ..RoutingRow::default()
            },
            line_in: RoutingRow {
                headphones: true,
                ..RoutingRow::default()
            },
            system: RoutingRow {
                headphones: true,
                broadcast_mix: true,
                ..RoutingRow::default()
            },
            samples: RoutingRow {
                headphones: true,
                broadcast_mix: true,
                ..RoutingRow::default()
            },
        }
    }
}

impl RoutingMatrix {
    #[must_use]
    pub const fn row(&self, input: InputDevice) -> &RoutingRow {
        match input {
            InputDevice::Microphone => &self.microphone,
            InputDevice::Music => &self.music,
            InputDevice::Game => &self.game,
            InputDevice::Chat => &self.chat,
            InputDevice::Console => &self.console,
            InputDevice::LineIn => &self.line_in,
            InputDevice::System => &self.system,
            InputDevice::Samples => &self.samples,
        }
    }

    pub fn row_mut(&mut self, input: InputDevice) -> &mut RoutingRow {
        match input {
            InputDevice::Microphone => &mut self.microphone,
            InputDevice::Music => &mut self.music,
            InputDevice::Game => &mut self.game,
            InputDevice::Chat => &mut self.chat,
            InputDevice::Console => &mut self.console,
            InputDevice::LineIn => &mut self.line_in,
            InputDevice::System => &mut self.system,
            InputDevice::Samples => &mut self.samples,
        }
    }
}

/// Zero-allocation encoder for `0x804` routing rows (`26 B` for `>= 1.3.0.0` vs `22 B` legacy).
#[must_use]
pub fn encode_routing_row_fixed(fw: &FirmwareVersion, row: &RoutingRow) -> ([u8; 26], usize) {
    let mut slots = [0_u16; 13];
    if row.headphones {
        slots[0] = ROUTING_ON_VALUE;
        slots[1] = ROUTING_ON_VALUE;
    }
    if row.broadcast_mix {
        slots[2] = ROUTING_ON_VALUE;
        slots[3] = ROUTING_ON_VALUE;
    }
    if row.chat_mic {
        slots[4] = ROUTING_ON_VALUE;
        slots[5] = ROUTING_ON_VALUE;
    }
    if row.sampler {
        slots[6] = ROUTING_ON_VALUE;
        slots[7] = ROUTING_ON_VALUE;
    }
    if row.line_out {
        slots[8] = ROUTING_ON_VALUE;
        slots[9] = ROUTING_ON_VALUE;
    }

    let slot_count = if fw.supports_mix2_routing() {
        if row.mix2 {
            slots[11] = ROUTING_ON_VALUE;
            slots[12] = ROUTING_ON_VALUE;
        }
        13
    } else {
        11
    };

    let mut buf = [0_u8; 26];
    let mut idx = 0;
    while idx < slot_count {
        let pair = slots[idx].to_le_bytes();
        buf[idx * 2] = pair[0];
        buf[idx * 2 + 1] = pair[1];
        idx += 1;
    }
    (buf, slot_count * 2)
}

/// Encodes `0x804` routing buffer: **`26 B`** for `>= 1.3.0.0` (Mix2) vs **`22 B`** for `< 1.3.0.0`.
#[must_use]
pub fn encode_routing_row(fw: &FirmwareVersion, row: &RoutingRow) -> Vec<u8> {
    let (buf, len) = encode_routing_row_fixed(fw, row);
    buf[..len].to_vec()
}

/// Submix bus selector (`>= 1.2.0.46`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Submix {
    MixA = 0,
    MixB = 1,
}

/// Physical buttons present on GoXLR Mini (`0x800` / `0x808` bit positions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum MiniButton {
    FaderAMute = 4,
    FaderBMute = 9,
    FaderCMute = 14,
    FaderDMute = 19,
    Bleep = 22,
    Cough = 23,
}

impl MiniButton {
    pub const ALL: [Self; 6] = [
        Self::FaderAMute,
        Self::FaderBMute,
        Self::FaderCMute,
        Self::FaderDMute,
        Self::Bleep,
        Self::Cough,
    ];
}

/// Hardware fader pot positions and button presses decoded from `0x800` `GetButtonStates`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HardwareInputState {
    pub button_mask: u32,
    pub faders: [u8; 4],
}

impl HardwareInputState {
    #[must_use]
    pub const fn is_pressed(&self, btn: MiniButton) -> bool {
        (self.button_mask & (1_u32 << (btn as u8))) != 0
    }
}

/// Decodes `0x800` `GetButtonStates` reply body (`>= 12 B`).
pub fn decode_button_states(body: &[u8]) -> Result<HardwareInputState, ProtoError> {
    if body.len() < 12 {
        return Err(ProtoError::InvalidPayloadLength {
            context: "GetButtonStates",
            actual: body.len(),
        });
    }
    let button_mask = u32::from_le_bytes([body[0], body[1], body[2], body[3]]);
    // Bytes [4..8] are Full-only encoders; [8..12] are physical fader values 0..=255.
    let faders = [body[8], body[9], body[10], body[11]];
    Ok(HardwareInputState {
        button_mask,
        faders,
    })
}

/// Encodes `0x808` `SetButtonStates` 24-byte button LED state buffer.
#[must_use]
pub fn encode_button_states(states: &[u8; 24]) -> [u8; 24] {
    *states
}

/// Encodes `0x805` `SetFader` body `[channel_id, 0, 0, 0]`.
#[must_use]
pub const fn encode_fader_assignment(channel: ChannelId) -> [u8; 4] {
    [channel.wire_id(), 0, 0, 0]
}

/// Encodes `0x806` `SetChannelVolume` single-byte body.
#[must_use]
pub const fn encode_channel_volume(volume: u8) -> [u8; 1] {
    [volume]
}

/// Encodes `0x809` `SetChannelState` (`0x00 = Unmuted`, `0x01 = Muted`).
#[must_use]
pub const fn encode_channel_mute(muted: bool) -> [u8; 1] {
    [if muted { 0x01 } else { 0x00 }]
}

/// Encodes `0x817` `SetChannelMixes` 8-byte mix assignment bitmap across mixable channels.
#[must_use]
pub fn encode_submix_assignments(assignments: &[Submix; 8]) -> [u8; 8] {
    let mut out = [0_u8; 8];
    for (dst, &mix) in out.iter_mut().zip(assignments.iter()) {
        *dst = mix as u8;
    }
    out
}

/// Encodes `0x818` `SetMonitoredMix` 1-byte selector (`0 = Mix A`, `1 = Mix B`).
#[must_use]
pub const fn encode_monitored_mix(mix: Submix) -> [u8; 1] {
    [mix as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_22b_or_26b_routing_by_firmware_version() {
        let row = RoutingRow {
            headphones: true,
            broadcast_mix: true,
            mix2: true,
            ..RoutingRow::default()
        };
        let legacy = FirmwareVersion::new(1, 2, 0, 47);
        let modern = FirmwareVersion::new(1, 3, 0, 0);

        let bytes_22 = encode_routing_row(&legacy, &row);
        let bytes_26 = encode_routing_row(&modern, &row);
        assert_eq!(bytes_22.len(), 22);
        assert_eq!(bytes_26.len(), 26);
        assert_ne!(&bytes_26[22..26], &[0, 0, 0, 0]);
    }
}
