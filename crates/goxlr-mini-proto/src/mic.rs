//! GoXLR Mini `0x80b` `SetMicrophoneParameters` encoder (6-band EQ, Gate, Comp, Bleep, Mic Gain).

use serde::{Deserialize, Serialize};

/// GoXLR Mini microphone input type (`0x000`..`0x003` parameter keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum MicType {
    #[default]
    Dynamic = 0,
    Condenser = 1,
    Jack = 2,
}

/// Six-band Mini Equalizer bands driven over `0x80b` (not Full's 10-band `0x801`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MicEqBand {
    Hz90 = 0,
    Hz250 = 1,
    Hz500 = 2,
    Khz1 = 3,
    Khz3 = 4,
    Khz8 = 5,
}

impl MicEqBand {
    pub const ALL: [Self; 6] = [
        Self::Hz90,
        Self::Hz250,
        Self::Hz500,
        Self::Khz1,
        Self::Khz3,
        Self::Khz8,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hz90 => "90 Hz",
            Self::Hz250 => "250 Hz",
            Self::Hz500 => "500 Hz",
            Self::Khz1 => "1 kHz",
            Self::Khz3 => "3 kHz",
            Self::Khz8 => "8 kHz",
        }
    }

    #[must_use]
    pub const fn param_key(self) -> u32 {
        match self {
            Self::Hz90 => 0x0004_0000,
            Self::Hz250 => 0x0004_0001,
            Self::Hz500 => 0x0004_0002,
            Self::Khz1 => 0x0005_0004,
            Self::Khz3 => 0x0005_0005,
            Self::Khz8 => 0x0005_0007,
        }
    }
}

/// Mini 6-band EQ gain settings in dB (`-9..=+9 dB`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct MicEqConfig {
    pub hz_90_db: i8,
    pub hz_250_db: i8,
    pub hz_500_db: i8,
    pub khz_1_db: i8,
    pub khz_3_db: i8,
    pub khz_8_db: i8,
}

impl MicEqConfig {
    #[must_use]
    pub const fn gain_db(&self, band: MicEqBand) -> i8 {
        match band {
            MicEqBand::Hz90 => self.hz_90_db,
            MicEqBand::Hz250 => self.hz_250_db,
            MicEqBand::Hz500 => self.hz_500_db,
            MicEqBand::Khz1 => self.khz_1_db,
            MicEqBand::Khz3 => self.khz_3_db,
            MicEqBand::Khz8 => self.khz_8_db,
        }
    }

    pub fn set_gain_db(&mut self, band: MicEqBand, db: i8) {
        let clamped = db.clamp(-9, 9);
        match band {
            MicEqBand::Hz90 => self.hz_90_db = clamped,
            MicEqBand::Hz250 => self.hz_250_db = clamped,
            MicEqBand::Hz500 => self.hz_500_db = clamped,
            MicEqBand::Khz1 => self.khz_1_db = clamped,
            MicEqBand::Khz3 => self.khz_3_db = clamped,
            MicEqBand::Khz8 => self.khz_8_db = clamped,
        }
    }
}

/// Mini Noise Gate settings (`0x30200..0x30900`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateConfig {
    pub threshold_db: i8,
    pub attenuation_pct: u8,
    pub attack_ms: u16,
    pub release_ms: u16,
}

impl Default for GateConfig {
    fn default() -> Self {
        Self {
            threshold_db: -48,
            attenuation_pct: 100,
            attack_ms: 10,
            release_ms: 200,
        }
    }
}

/// Mini Compressor settings (`0x60200..0x60700`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompressorConfig {
    pub threshold_db: i8,
    pub ratio: u8,
    pub attack_ms: u8,
    pub release_ms: u16,
    pub makeup_db: i8,
}

impl Default for CompressorConfig {
    fn default() -> Self {
        Self {
            threshold_db: -18,
            ratio: 4,
            attack_ms: 5,
            release_ms: 100,
            makeup_db: 2,
        }
    }
}

/// Aggregate microphone DSP state encoded to `0x80b` `(key: u32, val: [u8; 4])` records.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MicParams {
    pub mic_type: MicType,
    pub gain_db: u8,
    pub bleep_level: i8,
    pub eq: MicEqConfig,
    pub gate: GateConfig,
    pub comp: CompressorConfig,
}

impl Default for MicParams {
    fn default() -> Self {
        Self {
            mic_type: MicType::Dynamic,
            gain_db: 40,
            bleep_level: -12,
            eq: MicEqConfig::default(),
            gate: GateConfig::default(),
            comp: CompressorConfig::default(),
        }
    }
}

/// Serializes `MicParams` into 8-byte `(u32 key, [u8; 4] value)` wire pairs for `0x80b`.
#[must_use]
pub fn encode_mic_param_pairs(params: &MicParams) -> Vec<u8> {
    let pairs: [(u32, i32); 17] = [
        (0x0000_0000, i32::from(params.mic_type as u8)),
        (0x0000_0001, i32::from(params.gain_db.clamp(0, 72))),
        (0x0007_0100, i32::from(params.bleep_level.clamp(-36, 0))),
        (
            MicEqBand::Hz90.param_key(),
            i32::from(params.eq.hz_90_db.clamp(-9, 9)),
        ),
        (
            MicEqBand::Hz250.param_key(),
            i32::from(params.eq.hz_250_db.clamp(-9, 9)),
        ),
        (
            MicEqBand::Hz500.param_key(),
            i32::from(params.eq.hz_500_db.clamp(-9, 9)),
        ),
        (
            MicEqBand::Khz1.param_key(),
            i32::from(params.eq.khz_1_db.clamp(-9, 9)),
        ),
        (
            MicEqBand::Khz3.param_key(),
            i32::from(params.eq.khz_3_db.clamp(-9, 9)),
        ),
        (
            MicEqBand::Khz8.param_key(),
            i32::from(params.eq.khz_8_db.clamp(-9, 9)),
        ),
        (
            0x0003_0200,
            i32::from(params.gate.threshold_db.clamp(-59, 0)),
        ),
        (0x0003_0400, i32::from(params.gate.attack_ms)),
        (0x0003_0600, i32::from(params.gate.release_ms)),
        (
            0x0003_0900,
            i32::from(params.gate.attenuation_pct.clamp(0, 100)),
        ),
        (
            0x0006_0200,
            i32::from(params.comp.threshold_db.clamp(-40, 0)),
        ),
        (0x0006_0300, i32::from(params.comp.ratio.clamp(1, 32))),
        (0x0006_0400, i32::from(params.comp.attack_ms)),
        (0x0006_0700, i32::from(params.comp.makeup_db.clamp(-6, 24))),
    ];

    let mut out = Vec::with_capacity(pairs.len() * 8);
    for (k, v) in pairs {
        out.extend_from_slice(&k.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_exact_8b_aligned_param_pairs() {
        let bytes = encode_mic_param_pairs(&MicParams::default());
        assert_eq!(bytes.len() % 8, 0);
        assert_eq!(bytes.len(), 17 * 8);
    }
}
