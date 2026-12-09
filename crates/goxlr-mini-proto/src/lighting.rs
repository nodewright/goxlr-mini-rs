//! GoXLR Mini LED colour map (`0x803`) and safe animation mode (`0x816`) codecs.

use serde::{Deserialize, Serialize};

use crate::dcp::ProtoError;
use crate::firmware::FirmwareVersion;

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

/// Encodes `0x803` `SetColourMap`: `520 B` on firmware `>= 1.1.8.0`, else `328 B`.
#[must_use]
pub fn encode_colour_map(fw: &FirmwareVersion, scheme: &MiniColourScheme) -> Vec<u8> {
    let total_len = if fw.supports_modern_colour_map() {
        520
    } else {
        328
    };
    let mut buf = vec![0_u8; total_len];
    let zones = total_len / 4;

    for z in 0..zones {
        let base = z * 4;
        let color = if scheme.blank_mute && matches!(z, 4 | 9 | 14 | 19) {
            [0x00, 0x00, 0x00]
        } else if matches!(z, 22 | 23) {
            scheme.active_button_rgb
        } else if z % 2 == 0 {
            scheme.accent_rgb
        } else {
            scheme.inactive_button_rgb
        };
        buf[base] = color[2];
        buf[base + 1] = color[1];
        buf[base + 2] = color[0];
        buf[base + 3] = 0x00;
    }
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

        let old_fw = FirmwareVersion::new(1, 1, 7, 0);
        let new_fw = FirmwareVersion::new(1, 3, 0, 0);
        assert_eq!(
            encode_colour_map(&old_fw, &MiniColourScheme::default()).len(),
            328
        );
        assert_eq!(
            encode_colour_map(&new_fw, &MiniColourScheme::default()).len(),
            520
        );
    }
}
