//! GoXLR Mini firmware version gates and `0x80f` hardware information parser.

use core::fmt;
use serde::{Deserialize, Serialize};

use crate::dcp::ProtoError;

/// Semantic 4-part GoXLR Mini firmware tuple (`major.minor.patch.build`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FirmwareVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
    pub build: u16,
}

impl Default for FirmwareVersion {
    fn default() -> Self {
        Self::new(1, 3, 0, 0)
    }
}

impl fmt::Display for FirmwareVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{}.{}.{}",
            self.major, self.minor, self.patch, self.build
        )
    }
}

impl FirmwareVersion {
    #[must_use]
    pub const fn new(major: u16, minor: u16, patch: u16, build: u16) -> Self {
        Self {
            major,
            minor,
            patch,
            build,
        }
    }

    #[must_use]
    pub const fn supports_modern_colour_map(self) -> bool {
        self.at_least(1, 1, 8, 0)
    }

    #[must_use]
    pub const fn supports_animations(self) -> bool {
        self.at_least(1, 1, 8, 0)
    }

    #[must_use]
    pub const fn supports_submix(self) -> bool {
        self.at_least(1, 2, 0, 46)
    }

    #[must_use]
    pub const fn needs_linked_headphone_lineout_fix(self) -> bool {
        !self.at_least(1, 2, 0, 47)
    }

    /// Mix2 / VOD routing (26-byte `0x804` payload) requires Mini firmware `>= 1.3.0.0`.
    #[must_use]
    pub const fn supports_mix2_routing(self) -> bool {
        self.at_least(1, 3, 0, 0)
    }

    #[must_use]
    pub const fn at_least(self, major: u16, minor: u16, patch: u16, build: u16) -> bool {
        if self.major != major {
            return self.major > major;
        }
        if self.minor != minor {
            return self.minor > minor;
        }
        if self.patch != patch {
            return self.patch > patch;
        }
        self.build >= build
    }
}

/// Hardware version, FPGA, DICE, and serial metadata decoded from `0x80f`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareInfo {
    pub firmware: FirmwareVersion,
    pub fpga_count: u32,
    pub dice_version: FirmwareVersion,
    pub serial_number: String,
    pub manufacture_date: String,
}

impl Default for HardwareInfo {
    fn default() -> Self {
        Self {
            firmware: FirmwareVersion::default(),
            fpga_count: 1,
            dice_version: FirmwareVersion::new(1, 0, 0, 0),
            serial_number: String::from("UNCONNECTED"),
            manufacture_date: String::from("UNKNOWN"),
        }
    }
}

impl HardwareInfo {
    /// Decodes `0x80f` sub `0` (32 B packed version tuple) and sub `1` (serial + date).
    pub fn from_dcp_replies(sub0: &[u8], sub1: &[u8]) -> Result<Self, ProtoError> {
        if sub0.len() < 32 {
            return Err(ProtoError::InvalidPayloadLength {
                context: "GetHardwareInfo sub0",
                actual: sub0.len(),
            });
        }
        let firmware = FirmwareVersion::new(
            u16::from_le_bytes([sub0[0], sub0[1]]),
            u16::from_le_bytes([sub0[2], sub0[3]]),
            u16::from_le_bytes([sub0[4], sub0[5]]),
            u16::from_le_bytes([sub0[6], sub0[7]]),
        );
        let fpga_count = u32::from_le_bytes([sub0[8], sub0[9], sub0[10], sub0[11]]);
        let dice_version = FirmwareVersion::new(
            u16::from_le_bytes([sub0[12], sub0[13]]),
            u16::from_le_bytes([sub0[14], sub0[15]]),
            u16::from_le_bytes([sub0[16], sub0[17]]),
            u16::from_le_bytes([sub0[18], sub0[19]]),
        );

        let serial_number = if sub1.len() >= 24 {
            trim_ascii_field(&sub1[0..24])
        } else {
            trim_ascii_field(sub1)
        };
        let manufacture_date = if sub1.len() >= 36 {
            trim_ascii_field(&sub1[24..36])
        } else {
            String::new()
        };

        Ok(Self {
            firmware,
            fpga_count,
            dice_version,
            serial_number,
            manufacture_date,
        })
    }

    #[must_use]
    pub fn to_sub0_bytes(&self) -> [u8; 32] {
        let mut out = [0_u8; 32];
        out[0..2].copy_from_slice(&self.firmware.major.to_le_bytes());
        out[2..4].copy_from_slice(&self.firmware.minor.to_le_bytes());
        out[4..6].copy_from_slice(&self.firmware.patch.to_le_bytes());
        out[6..8].copy_from_slice(&self.firmware.build.to_le_bytes());
        out[8..12].copy_from_slice(&self.fpga_count.to_le_bytes());
        out[12..14].copy_from_slice(&self.dice_version.major.to_le_bytes());
        out[14..16].copy_from_slice(&self.dice_version.minor.to_le_bytes());
        out[16..18].copy_from_slice(&self.dice_version.patch.to_le_bytes());
        out[18..20].copy_from_slice(&self.dice_version.build.to_le_bytes());
        out
    }
}

fn trim_ascii_field(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gates_routing_and_submix_by_firmware_version() {
        let legacy = FirmwareVersion::new(1, 1, 8, 0);
        assert!(legacy.supports_modern_colour_map());
        assert!(!legacy.supports_submix());
        assert!(!legacy.supports_mix2_routing());
        assert!(legacy.needs_linked_headphone_lineout_fix());

        let modern = FirmwareVersion::new(1, 3, 0, 0);
        assert!(modern.supports_submix());
        assert!(modern.supports_mix2_routing());
        assert!(!modern.needs_linked_headphone_lineout_fix());
    }
}
