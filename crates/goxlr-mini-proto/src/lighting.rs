//! GoXLR Mini LED colour map (`0x803`) and safe animation mode (`0x816`) codecs.

use serde::{Deserialize, Serialize};

use crate::dcp::ProtoError;
use crate::firmware::FirmwareVersion;

/// Button illumination selector written to `0x808` `SetButtonStates` (`24 B`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ButtonLedState {
    Colour2 = 0x00,
    Colour1 = 0x01,
    DimmedColour1 = 0x02,
    Flashing = 0x03,
    DimmedColour2 = 0x04,
}

/// Builds the 24-byte `0x808` `SetButtonStates` buffer for GoXLR Mini hardware buttons.
#[must_use]
pub const fn build_mini_button_states(
    fader_muted: [bool; 4],
    bleep_active: bool,
    cough_muted: bool,
) -> [u8; 24] {
    let mut out = [ButtonLedState::DimmedColour1 as u8; 24];
    out[4] = if fader_muted[0] {
        ButtonLedState::Colour1 as u8
    } else {
        ButtonLedState::Colour2 as u8
    };
    out[9] = if fader_muted[1] {
        ButtonLedState::Colour1 as u8
    } else {
        ButtonLedState::Colour2 as u8
    };
    out[14] = if fader_muted[2] {
        ButtonLedState::Colour1 as u8
    } else {
        ButtonLedState::Colour2 as u8
    };
    out[19] = if fader_muted[3] {
        ButtonLedState::Colour1 as u8
    } else {
        ButtonLedState::Colour2 as u8
    };
    out[22] = if bleep_active {
        ButtonLedState::Colour1 as u8
    } else {
        ButtonLedState::Colour2 as u8
    };
    out[23] = if cough_muted {
        ButtonLedState::Colour1 as u8
    } else {
        ButtonLedState::Colour2 as u8
    };
    out
}

/// Supported GoXLR Mini LED animation modes (excluding Full-only `Ripple = 5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum MiniAnimationMode {
    #[default]
    None = 0,
    RetroRainbow = 1,
    RainbowDark = 2,
    RainbowBright = 3,
    Simple = 4,
}

/// Parses wire animation byte strictly rejecting Full-only `Ripple` (`5`).
pub const fn decode_wire_animation_mode(raw: u8) -> Result<MiniAnimationMode, ProtoError> {
    match raw {
        0 => Ok(MiniAnimationMode::None),
        1 => Ok(MiniAnimationMode::RetroRainbow),
        2 => Ok(MiniAnimationMode::RainbowDark),
        3 => Ok(MiniAnimationMode::RainbowBright),
        4 => Ok(MiniAnimationMode::Simple),
        _ => Err(ProtoError::RippleAnimationUnsupported),
    }
}

/// Encodes `0x816` `SetAnimationMode` 5-byte payload, clamping modifiers to `0..=100`.
#[must_use]
pub const fn encode_animation_mode(
    mode: MiniAnimationMode,
    mod1: u8,
    mod2: u8,
    waterfall: bool,
) -> [u8; 5] {
    let enabled = if matches!(mode, MiniAnimationMode::None) {
        0
    } else {
        1
    };
    let m1 = if mod1 > 100 { 100 } else { mod1 };
    let m2 = if mod2 > 100 { 100 } else { mod2 };
    [enabled, mode as u8, m1, m2, if waterfall { 1 } else { 0 }]
}

/// Declarative LED theme for GoXLR Mini buttons, fader zones, and mute blanking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MiniColourScheme {
    pub accent_rgb: [u8; 3],
    pub active_button_rgb: [u8; 3],
    pub inactive_button_rgb: [u8; 3],
    pub blank_mute: bool,
    pub animation_mode: MiniAnimationMode,
    pub animation_mod1: u8,
    pub animation_mod2: u8,
}

impl Default for MiniColourScheme {
    fn default() -> Self {
        Self {
            accent_rgb: [0x20, 0xd4, 0xc8],
            active_button_rgb: [0xff, 0x3b, 0x30],
            inactive_button_rgb: [0x26, 0x30, 0x38],
            blank_mute: true,
            animation_mode: MiniAnimationMode::None,
            animation_mod1: 50,
            animation_mod2: 50,
        }
    }
}

fn write_bgra(buf: &mut [u8], slot: usize, rgb: [u8; 3]) {
    let base = slot * 4;
    if let Some(dst) = buf.get_mut(base..base + 4) {
        dst[0] = rgb[2];
        dst[1] = rgb[1];
        dst[2] = rgb[0];
        dst[3] = 0xFF;
    }
}

/// Encodes `0x803` `SetColourMap`: `520 B` on firmware `>= 1.1.8.0`, else `328 B`.
#[must_use]
pub fn encode_colour_map(fw: &FirmwareVersion, scheme: &MiniColourScheme) -> Vec<u8> {
    let modern = fw.supports_modern_colour_map();
    let total_len = if modern { 520 } else { 328 };
    let mut buf = vec![0_u8; total_len];

    // InternalLight (8, 9) and LogoX (10, 11) accent illumination.
    for slot in [8, 9, 10, 11] {
        write_bgra(&mut buf, slot, scheme.accent_rgb);
    }

    // Fader mute buttons: slot+0 = Colour1 (muted), slot+1 = Colour2 (unmuted/live).
    for start in [12, 14, 16, 18] {
        write_bgra(&mut buf, start, scheme.active_button_rgb);
        write_bgra(&mut buf, start + 1, scheme.accent_rgb);
    }

    // Physical fader track meters (modern 520 B vs legacy 328 B slot table).
    let fade_starts = if modern {
        [20, 34, 48, 62]
    } else {
        [20, 22, 24, 26]
    };
    for start in fade_starts {
        write_bgra(&mut buf, start, scheme.accent_rgb);
        write_bgra(&mut buf, start + 1, scheme.accent_rgb);
    }

    // Bleep & Cough (MicrophoneMute): slot+0 = Colour1 (active/muted), slot+1 = Colour2 (idle).
    let (bleep_start, cough_start) = if modern { (126, 128) } else { (78, 80) };
    write_bgra(&mut buf, bleep_start, scheme.active_button_rgb);
    write_bgra(&mut buf, bleep_start + 1, scheme.accent_rgb);
    write_bgra(&mut buf, cough_start, scheme.active_button_rgb);
    write_bgra(&mut buf, cough_start + 1, scheme.accent_rgb);

    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ripple_is_rejected_and_colour_map_matches_firmware_lengths() {
        assert_eq!(
            decode_wire_animation_mode(5),
            Err(ProtoError::RippleAnimationUnsupported)
        );
        let anim = encode_animation_mode(MiniAnimationMode::RainbowBright, 250, 120, false);
        assert_eq!(anim, [1, 3, 100, 100, 0]);

        let scheme = MiniColourScheme::default();
        let old_fw = FirmwareVersion::new(1, 1, 7, 0);
        let new_fw = FirmwareVersion::new(1, 3, 0, 0);

        let old_map = encode_colour_map(&old_fw, &scheme);
        assert_eq!(old_map.len(), 328);
        assert_eq!(old_map[40..44], [0xc8, 0xd4, 0x20, 0xff]);
        assert_eq!(old_map[48..52], [0x30, 0x3b, 0xff, 0xff]);
        assert_eq!(old_map[52..56], [0xc8, 0xd4, 0x20, 0xff]);
        assert_eq!(
            old_map[80..88],
            [0xc8, 0xd4, 0x20, 0xff, 0xc8, 0xd4, 0x20, 0xff]
        );
        assert_eq!(
            old_map[312..320],
            [0x30, 0x3b, 0xff, 0xff, 0xc8, 0xd4, 0x20, 0xff]
        );
        assert_eq!(
            old_map[320..328],
            [0x30, 0x3b, 0xff, 0xff, 0xc8, 0xd4, 0x20, 0xff]
        );

        let new_map = encode_colour_map(&new_fw, &scheme);
        assert_eq!(new_map.len(), 520);
        assert_eq!(new_map[40..44], [0xc8, 0xd4, 0x20, 0xff]);
        assert_eq!(new_map[48..52], [0x30, 0x3b, 0xff, 0xff]);
        assert_eq!(new_map[52..56], [0xc8, 0xd4, 0x20, 0xff]);
        assert_eq!(
            new_map[80..88],
            [0xc8, 0xd4, 0x20, 0xff, 0xc8, 0xd4, 0x20, 0xff]
        );
        assert_eq!(
            new_map[504..512],
            [0x30, 0x3b, 0xff, 0xff, 0xc8, 0xd4, 0x20, 0xff]
        );
        assert_eq!(
            new_map[512..520],
            [0x30, 0x3b, 0xff, 0xff, 0xc8, 0xd4, 0x20, 0xff]
        );
    }

    #[test]
    fn builds_24b_mini_button_led_states() {
        let states = build_mini_button_states([true, false, true, false], true, true);
        assert_eq!(states[4], ButtonLedState::Colour1 as u8);
        assert_eq!(states[9], ButtonLedState::Colour2 as u8);
        assert_eq!(states[14], ButtonLedState::Colour1 as u8);
        assert_eq!(states[19], ButtonLedState::Colour2 as u8);
        assert_eq!(states[22], ButtonLedState::Colour1 as u8);
        assert_eq!(states[23], ButtonLedState::Colour1 as u8);
        assert_eq!(states[0], ButtonLedState::DimmedColour1 as u8);

        let clear = build_mini_button_states([false, false, false, false], false, false);
        assert_eq!(clear[4], ButtonLedState::Colour2 as u8);
        assert_eq!(clear[22], ButtonLedState::Colour2 as u8);
        assert_eq!(clear[23], ButtonLedState::Colour2 as u8);
    }
}
