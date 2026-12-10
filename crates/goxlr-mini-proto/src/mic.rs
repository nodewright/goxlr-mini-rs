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

impl MicType {
    /// Returns `true` only when +48V phantom power must be enabled (`Condenser`).
    #[must_use]
    pub const fn has_phantom_power(self) -> bool {
        matches!(self, Self::Condenser)
    }

    /// Returns the `0x80b` DCP gain key corresponding to this microphone input.
    #[must_use]
    pub const fn gain_param_key(self) -> u32 {
        match self {
            Self::Dynamic => 0x0001,
            Self::Condenser => 0x0002,
            Self::Jack => 0x0003,
        }
    }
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
            Self::Hz90 => 0x0004_0001,
            Self::Hz250 => 0x0004_0004,
            Self::Hz500 => 0x0004_0007,
            Self::Khz1 => 0x0005_0001,
            Self::Khz3 => 0x0005_0004,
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

const GATE_TIMES_MS: [u16; 46] = [
    10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200, 250,
    300, 350, 400, 450, 500, 550, 600, 650, 700, 750, 800, 850, 900, 950, 1000, 1100, 1200, 1300,
    1400, 1500, 1600, 1700, 1800, 1900, 2000,
];

const COMP_ATTACK_MS: [u8; 20] = [
    0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14, 16, 18, 20, 23, 26, 30, 35, 40,
];

const COMP_RELEASE_MS: [u16; 20] = [
    0, 15, 25, 35, 45, 55, 65, 75, 85, 100, 115, 140, 170, 230, 340, 680, 1000, 1500, 2000, 3000,
];

const GATE_ATTENUATION_DB: [i8; 26] = [
    -6, -7, -8, -9, -10, -11, -12, -13, -14, -15, -16, -17, -18, -19, -20, -21, -22, -23, -24, -25,
    -26, -27, -28, -30, -32, -61,
];

fn nearest_u16_index(table: &[u16], target: u16) -> usize {
    let mut best_idx = 0;
    let mut best_dist = u16::MAX;
    for (idx, &val) in table.iter().enumerate() {
        let dist = val.abs_diff(target);
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx;
        }
    }
    best_idx
}

fn nearest_u8_index(table: &[u8], target: u8) -> usize {
    let mut best_idx = 0;
    let mut best_dist = u8::MAX;
    for (idx, &val) in table.iter().enumerate() {
        let dist = val.abs_diff(target);
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx;
        }
    }
    best_idx
}

const fn gate_attenuation_db(pct: u8) -> i8 {
    if pct >= 100 {
        return GATE_ATTENUATION_DB[25];
    }
    let scaled = ((pct as u32 * 24) + 50) / 100;
    let idx = if scaled > 24 { 24 } else { scaled as usize };
    GATE_ATTENUATION_DB[idx]
}

/// Zero-allocation encoder serializing `MicParams` into 18 8-byte `(u32 key, [u8; 4] value)` wire pairs for `0x80b`.
#[must_use]
pub fn encode_mic_param_pairs_fixed(params: &MicParams) -> [u8; 144] {
    let gain_le = u16::from(params.gain_db.clamp(0, 72)).to_le_bytes();
    let gate_attack_idx = nearest_u16_index(&GATE_TIMES_MS, params.gate.attack_ms);
    let gate_release_idx = nearest_u16_index(&GATE_TIMES_MS, params.gate.release_ms);
    let comp_attack_idx = nearest_u8_index(&COMP_ATTACK_MS, params.comp.attack_ms);
    let comp_release_idx = nearest_u16_index(&COMP_RELEASE_MS, params.comp.release_ms);

    let pairs: [(u32, [u8; 4]); 18] = [
        (
            0x0000_0000,
            [u8::from(params.mic_type.has_phantom_power()), 0, 0, 0],
        ),
        (
            params.mic_type.gain_param_key(),
            [0, 0, gain_le[0], gain_le[1]],
        ),
        (
            0x0007_0100,
            (f32::from(params.bleep_level.clamp(-36, 0)) * 65536.0).to_le_bytes(),
        ),
        (
            MicEqBand::Hz90.param_key(),
            f32::from(params.eq.hz_90_db.clamp(-9, 9)).to_le_bytes(),
        ),
        (
            MicEqBand::Hz250.param_key(),
            f32::from(params.eq.hz_250_db.clamp(-9, 9)).to_le_bytes(),
        ),
        (
            MicEqBand::Hz500.param_key(),
            f32::from(params.eq.hz_500_db.clamp(-9, 9)).to_le_bytes(),
        ),
        (
            MicEqBand::Khz1.param_key(),
            f32::from(params.eq.khz_1_db.clamp(-9, 9)).to_le_bytes(),
        ),
        (
            MicEqBand::Khz3.param_key(),
            f32::from(params.eq.khz_3_db.clamp(-9, 9)).to_le_bytes(),
        ),
        (
            MicEqBand::Khz8.param_key(),
            f32::from(params.eq.khz_8_db.clamp(-9, 9)).to_le_bytes(),
        ),
        (
            0x0003_0200,
            f32::from(params.gate.threshold_db.clamp(-59, 0)).to_le_bytes(),
        ),
        (0x0003_0400, (gate_attack_idx as f32).to_le_bytes()),
        (0x0003_0600, (gate_release_idx as f32).to_le_bytes()),
        (
            0x0003_0900,
            f32::from(gate_attenuation_db(params.gate.attenuation_pct)).to_le_bytes(),
        ),
        (
            0x0006_0200,
            f32::from(params.comp.threshold_db.clamp(-40, 0)).to_le_bytes(),
        ),
        (
            0x0006_0300,
            f32::from(params.comp.ratio.clamp(1, 64)).to_le_bytes(),
        ),
        (0x0006_0400, (comp_attack_idx as f32).to_le_bytes()),
        (0x0006_0600, (comp_release_idx as f32).to_le_bytes()),
        (
            0x0006_0700,
            f32::from(params.comp.makeup_db.clamp(-6, 24)).to_le_bytes(),
        ),
    ];

    let mut out = [0_u8; 144];
    for (idx, (k, v)) in pairs.iter().enumerate() {
        let base = idx * 8;
        out[base..base + 4].copy_from_slice(&k.to_le_bytes());
        out[base + 4..base + 8].copy_from_slice(v);
    }
    out
}

/// Serializes `MicParams` into 18 8-byte `(u32 key, [u8; 4] value)` wire pairs for `0x80b`.
#[must_use]
pub fn encode_mic_param_pairs(params: &MicParams) -> Vec<u8> {
    encode_mic_param_pairs_fixed(params).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_pair(bytes: &[u8], idx: usize) -> (u32, [u8; 4]) {
        let base = idx * 8;
        let k = u32::from_le_bytes([
            bytes[base],
            bytes[base + 1],
            bytes[base + 2],
            bytes[base + 3],
        ]);
        let v = [
            bytes[base + 4],
            bytes[base + 5],
            bytes[base + 6],
            bytes[base + 7],
        ];
        (k, v)
    }

    #[test]
    fn emits_exact_8b_aligned_param_pairs_and_phantom_guard() {
        let dyn_bytes = encode_mic_param_pairs(&MicParams::default());
        assert_eq!(dyn_bytes.len() % 8, 0);
        assert_eq!(dyn_bytes.len(), 18 * 8);

        assert_eq!(decode_pair(&dyn_bytes, 0), (0x0000_0000, [0, 0, 0, 0]));
        assert_eq!(decode_pair(&dyn_bytes, 1), (0x0000_0001, [0, 0, 40, 0]));
        assert_eq!(
            decode_pair(&dyn_bytes, 2),
            (0x0007_0100, (-12.0_f32 * 65536.0).to_le_bytes())
        );
        assert_eq!(
            decode_pair(&dyn_bytes, 3),
            (0x0004_0001, 0.0_f32.to_le_bytes())
        );
        assert_eq!(
            decode_pair(&dyn_bytes, 4),
            (0x0004_0004, 0.0_f32.to_le_bytes())
        );
        assert_eq!(
            decode_pair(&dyn_bytes, 5),
            (0x0004_0007, 0.0_f32.to_le_bytes())
        );
        assert_eq!(
            decode_pair(&dyn_bytes, 6),
            (0x0005_0001, 0.0_f32.to_le_bytes())
        );
        assert_eq!(
            decode_pair(&dyn_bytes, 7),
            (0x0005_0004, 0.0_f32.to_le_bytes())
        );
        assert_eq!(
            decode_pair(&dyn_bytes, 8),
            (0x0005_0007, 0.0_f32.to_le_bytes())
        );
        assert_eq!(
            decode_pair(&dyn_bytes, 12),
            (0x0003_0900, (-61.0_f32).to_le_bytes())
        );
        assert_eq!(
            decode_pair(&dyn_bytes, 16),
            (0x0006_0600, 9.0_f32.to_le_bytes())
        );

        let condenser = MicParams {
            mic_type: MicType::Condenser,
            gain_db: 52,
            ..MicParams::default()
        };
        let cond_bytes = encode_mic_param_pairs(&condenser);
        assert_eq!(decode_pair(&cond_bytes, 0), (0x0000_0000, [1, 0, 0, 0]));
        assert_eq!(decode_pair(&cond_bytes, 1), (0x0000_0002, [0, 0, 52, 0]));

        let jack = MicParams {
            mic_type: MicType::Jack,
            gain_db: 35,
            ..MicParams::default()
        };
        let jack_bytes = encode_mic_param_pairs(&jack);
        assert_eq!(decode_pair(&jack_bytes, 0), (0x0000_0000, [0, 0, 0, 0]));
        assert_eq!(decode_pair(&jack_bytes, 1), (0x0000_0003, [0, 0, 35, 0]));
    }
}
