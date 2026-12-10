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
    /// Decodes the 24-byte `0x80f` sub `0` reply into `(firmware, fpga_count, dice_version)`.
    pub fn decode_sub0_versions(
        sub0: &[u8],
    ) -> Result<(FirmwareVersion, u32, FirmwareVersion), ProtoError> {
        if sub0.len() < 24 {
            return Err(ProtoError::InvalidPayloadLength {
                context: "GetHardwareInfo sub0",
                actual: sub0.len(),
            });
        }
        let firmware_packed = u32::from_le_bytes([sub0[0], sub0[1], sub0[2], sub0[3]]);
        let firmware_build = u32::from_le_bytes([sub0[4], sub0[5], sub0[6], sub0[7]]);
        // Bytes [8..12] are an undocumented reserved field skipped by hardware decoders.
        let fpga_count = u32::from_le_bytes([sub0[12], sub0[13], sub0[14], sub0[15]]);
        let dice_build = u32::from_le_bytes([sub0[16], sub0[17], sub0[18], sub0[19]]);
        let dice_packed = u32::from_le_bytes([sub0[20], sub0[21], sub0[22], sub0[23]]);

        let firmware = FirmwareVersion::new(
            u16::try_from(firmware_packed >> 12).unwrap_or(u16::MAX),
            ((firmware_packed >> 8) & 0xF) as u16,
            (firmware_packed & 0xFF) as u16,
            u16::try_from(firmware_build).unwrap_or(u16::MAX),
        );
        let dice_version = FirmwareVersion::new(
            ((dice_packed >> 20) & 0xF) as u16,
            ((dice_packed >> 12) & 0xFF) as u16,
            (dice_packed & 0xFFF) as u16,
            u16::try_from(dice_build).unwrap_or(u16::MAX),
        );

        Ok((firmware, fpga_count, dice_version))
    }

    /// Encodes `(firmware, fpga_count, dice_version)` into the 24-byte `0x80f` sub `0` format.
    #[must_use]
    pub fn encode_sub0_versions(
        firmware: FirmwareVersion,
        fpga_count: u32,
        dice_version: FirmwareVersion,
    ) -> [u8; 24] {
        let mut out = [0_u8; 24];
        let firmware_packed = (u32::from(firmware.major) << 12)
            | ((u32::from(firmware.minor) & 0xF) << 8)
            | (u32::from(firmware.patch) & 0xFF);
        let firmware_build = u32::from(firmware.build);
        let dice_build = u32::from(dice_version.build);
        let dice_packed = ((u32::from(dice_version.major) & 0xF) << 20)
            | ((u32::from(dice_version.minor) & 0xFF) << 12)
            | (u32::from(dice_version.patch) & 0xFFF);

        out[0..4].copy_from_slice(&firmware_packed.to_le_bytes());
        out[4..8].copy_from_slice(&firmware_build.to_le_bytes());
        out[8..12].copy_from_slice(&0_u32.to_le_bytes());
        out[12..16].copy_from_slice(&fpga_count.to_le_bytes());
        out[16..20].copy_from_slice(&dice_build.to_le_bytes());
        out[20..24].copy_from_slice(&dice_packed.to_le_bytes());
        out
    }

    /// Decodes `0x80f` sub `0` (24 B packed version tuple) and sub `1` (serial + date).
    pub fn from_dcp_replies(sub0: &[u8], sub1: &[u8]) -> Result<Self, ProtoError> {
        let (firmware, fpga_count, dice_version) = Self::decode_sub0_versions(sub0)?;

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
    pub fn to_sub0_bytes(&self) -> [u8; 24] {
        Self::encode_sub0_versions(self.firmware, self.fpga_count, self.dice_version)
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

    #[test]
    fn decodes_and_roundtrips_24b_sub0_hardware_info() {
        for fw in [
            FirmwareVersion::new(1, 3, 0, 48),
            FirmwareVersion::new(1, 1, 8, 0),
        ] {
            let info = HardwareInfo {
                firmware: fw,
                fpga_count: 1,
                dice_version: FirmwareVersion::new(1, 2, 15, 7),
                serial_number: String::from("S123456"),
                manufacture_date: String::from("2026-12-09"),
            };
            let bytes = info.to_sub0_bytes();
            assert_eq!(bytes.len(), 24);
            // Verify raw packed u32 word 0 for firmware = (major << 12) | (minor << 8) | patch.
            let expected_fw_packed =
                (u32::from(fw.major) << 12) | (u32::from(fw.minor) << 8) | u32::from(fw.patch);
            assert_eq!(
                u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
                expected_fw_packed
            );
            let decoded = HardwareInfo::from_dcp_replies(&bytes, b"S123456\0").expect("decode 24B");
            assert_eq!(decoded.firmware, fw);
            assert_eq!(decoded.fpga_count, 1);
            assert_eq!(decoded.dice_version, FirmwareVersion::new(1, 2, 15, 7));
            assert_eq!(decoded.serial_number, "S123456");
        }
    }

    #[test]
    fn rejects_short_sub0_payload_below_24_bytes() {
        let err = HardwareInfo::from_dcp_replies(&[0_u8; 23], &[]).unwrap_err();
        assert_eq!(
            err,
            ProtoError::InvalidPayloadLength {
                context: "GetHardwareInfo sub0",
                actual: 23,
            }
        );
    }
}
