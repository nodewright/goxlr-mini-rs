//! 16-byte DCP wire framing and strict Mini runtime opcode allowlist.

use thiserror::Error;

use crate::constants::{COLD_BOOT_MAGIC_0, COLD_BOOT_MAGIC_1, DCP_HEADER_LEN, DCP_MAX_BODY_LEN};

/// Typed protocol validation and decoding errors.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProtoError {
    #[error("rejected Full-only DCP opcode {0:#05x} not present on GoXLR Mini hardware")]
    FullOnlyOpcodeRejected(u16),
    #[error("rejected firmware flash DCP opcode {0:#05x} from runtime daemon")]
    FlashOpcodeRejected(u16),
    #[error("unknown or undocumented DCP opcode {0:#05x}")]
    UnknownOpcode(u16),
    #[error("DCP body length {0} exceeds maximum {DCP_MAX_BODY_LEN}")]
    BodyTooLarge(usize),
    #[error("truncated DCP frame: expected at least {expected} bytes, got {actual}")]
    TruncatedFrame { expected: usize, actual: usize },
    #[error("DCP command_index mismatch: expected {expected}, got {actual}")]
    CommandIndexMismatch { expected: u16, actual: u16 },
    #[error("DCP firmware returned non-zero status {0:#010x}")]
    FirmwareStatus(u32),
    #[error("cold-boot magic validation failed (got {m0:#010x}, {m1:#010x})")]
    ColdBootMagicMismatch { m0: u32, m1: u32 },
    #[error("Ripple animation mode is not supported on GoXLR Mini")]
    RippleAnimationUnsupported,
    #[error("invalid firmware response payload length for {context}: got {actual}")]
    InvalidPayloadLength {
        context: &'static str,
        actual: usize,
    },
}

/// Allowed GoXLR Mini runtime DCP categories (`0x000`–`0x818`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum DcpCategory {
    SystemInfo = 0x000,
    GetButtonStates = 0x800,
    SetColourMap = 0x803,
    SetRouting = 0x804,
    SetFader = 0x805,
    SetChannelVolume = 0x806,
    SetButtonStates = 0x808,
    SetChannelState = 0x809,
    SetMicrophoneParameters = 0x80b,
    GetMicrophoneLevel = 0x80c,
    GetHardwareInfo = 0x80f,
    SetAnimationMode = 0x816,
    SetChannelMixes = 0x817,
    SetMonitoredMix = 0x818,
}

impl DcpCategory {
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self as u16
    }
}

/// Validates a raw 12-bit DCP category strictly against the Mini runtime allowlist.
pub const fn validate_raw_category(raw: u16) -> Result<DcpCategory, ProtoError> {
    match raw {
        0x000 => Ok(DcpCategory::SystemInfo),
        0x800 => Ok(DcpCategory::GetButtonStates),
        0x803 => Ok(DcpCategory::SetColourMap),
        0x804 => Ok(DcpCategory::SetRouting),
        0x805 => Ok(DcpCategory::SetFader),
        0x806 => Ok(DcpCategory::SetChannelVolume),
        0x808 => Ok(DcpCategory::SetButtonStates),
        0x809 => Ok(DcpCategory::SetChannelState),
        0x80b => Ok(DcpCategory::SetMicrophoneParameters),
        0x80c => Ok(DcpCategory::GetMicrophoneLevel),
        0x80f => Ok(DcpCategory::GetHardwareInfo),
        0x816 => Ok(DcpCategory::SetAnimationMode),
        0x817 => Ok(DcpCategory::SetChannelMixes),
        0x818 => Ok(DcpCategory::SetMonitoredMix),
        // Explicitly reject Full-only hardware paths and firmware flash actions.
        0x802 | 0x80a | 0x811 | 0x814 => Err(ProtoError::FullOnlyOpcodeRejected(raw)),
        0x004 | 0x810 => Err(ProtoError::FlashOpcodeRejected(raw)),
        _ => Err(ProtoError::UnknownOpcode(raw)),
    }
}

/// Builds 32-bit DCP `command_id = (category << 12) | sub_index`.
#[must_use]
pub const fn encode_command_id(category: DcpCategory, sub_index: u16) -> u32 {
    ((category.as_u16() as u32) << 12) | ((sub_index & 0x0fff) as u32)
}

/// 16-byte little-endian DCP header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DcpHeader {
    pub command_id: u32,
    pub body_len: u16,
    pub command_index: u16,
    pub status: u32,
}

impl DcpHeader {
    #[must_use]
    pub fn encode(&self) -> [u8; DCP_HEADER_LEN] {
        let mut out = [0_u8; DCP_HEADER_LEN];
        out[0..4].copy_from_slice(&self.command_id.to_le_bytes());
        out[4..6].copy_from_slice(&self.body_len.to_le_bytes());
        out[6..8].copy_from_slice(&self.command_index.to_le_bytes());
        out[8..12].copy_from_slice(&self.status.to_le_bytes());
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtoError> {
        if bytes.len() < DCP_HEADER_LEN {
            return Err(ProtoError::TruncatedFrame {
                expected: DCP_HEADER_LEN,
                actual: bytes.len(),
            });
        }
        let command_id = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let body_len = u16::from_le_bytes([bytes[4], bytes[5]]);
        if usize::from(body_len) > DCP_MAX_BODY_LEN {
            return Err(ProtoError::BodyTooLarge(usize::from(body_len)));
        }
        let command_index = u16::from_le_bytes([bytes[6], bytes[7]]);
        let status = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        Ok(Self {
            command_id,
            body_len,
            command_index,
            status,
        })
    }
}

/// Decoded DCP response frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DcpResponse {
    pub header: DcpHeader,
    pub body: Vec<u8>,
}

/// Encodes a complete DCP request frame (`16 B` header + body).
pub fn encode_request(
    category: DcpCategory,
    sub_index: u16,
    command_index: u16,
    body: &[u8],
) -> Result<Vec<u8>, ProtoError> {
    if body.len() > DCP_MAX_BODY_LEN {
        return Err(ProtoError::BodyTooLarge(body.len()));
    }
    let header = DcpHeader {
        command_id: encode_command_id(category, sub_index),
        body_len: body.len() as u16,
        command_index,
        status: 0,
    };
    let mut frame = Vec::with_capacity(DCP_HEADER_LEN + body.len());
    frame.extend_from_slice(&header.encode());
    frame.extend_from_slice(body);
    Ok(frame)
}

/// Decodes and validates a DCP response frame.
pub fn decode_response(bytes: &[u8], expected_index: u16) -> Result<DcpResponse, ProtoError> {
    let header = DcpHeader::decode(bytes)?;
    if header.command_index != expected_index {
        return Err(ProtoError::CommandIndexMismatch {
            expected: expected_index,
            actual: header.command_index,
        });
    }
    if header.status != 0 {
        return Err(ProtoError::FirmwareStatus(header.status));
    }
    let expected_total = DCP_HEADER_LEN + usize::from(header.body_len);
    if bytes.len() < expected_total {
        return Err(ProtoError::TruncatedFrame {
            expected: expected_total,
            actual: bytes.len(),
        });
    }
    let body = bytes[DCP_HEADER_LEN..expected_total].to_vec();
    Ok(DcpResponse { header, body })
}

/// Validates the 24-byte reply from Vendor `Control IN bRequest=0` cold-boot activation.
pub fn validate_cold_boot_activation(reply: &[u8]) -> Result<(), ProtoError> {
    if reply.len() < 8 {
        return Err(ProtoError::TruncatedFrame {
            expected: 8,
            actual: reply.len(),
        });
    }
    let m0 = u32::from_le_bytes([reply[0], reply[1], reply[2], reply[3]]);
    let m1 = u32::from_le_bytes([reply[4], reply[5], reply[6], reply[7]]);
    if m0 != COLD_BOOT_MAGIC_0 || m1 != COLD_BOOT_MAGIC_1 {
        return Err(ProtoError::ColdBootMagicMismatch { m0, m1 });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_full_and_flash_opcodes() {
        for full in [0x802, 0x80a, 0x811, 0x814] {
            assert_eq!(
                validate_raw_category(full),
                Err(ProtoError::FullOnlyOpcodeRejected(full))
            );
        }
        for flash in [0x004, 0x810] {
            assert_eq!(
                validate_raw_category(flash),
                Err(ProtoError::FlashOpcodeRejected(flash))
            );
        }
    }

    #[test]
    fn validates_cold_boot_magic_constants() {
        let mut ok = [0_u8; 24];
        ok[0..4].copy_from_slice(&COLD_BOOT_MAGIC_0.to_le_bytes());
        ok[4..8].copy_from_slice(&COLD_BOOT_MAGIC_1.to_le_bytes());
        assert_eq!(validate_cold_boot_activation(&ok), Ok(()));

        let bad = [0_u8; 24];
        assert!(matches!(
            validate_cold_boot_activation(&bad),
            Err(ProtoError::ColdBootMagicMismatch { .. })
        ));
    }
}
