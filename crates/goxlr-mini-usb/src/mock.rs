//! Deterministic in-memory GoXLR Mini USB emulator for unattended tests & `--mock` daemon mode.

use std::collections::VecDeque;
use std::time::Duration;

use goxlr_mini_proto::constants::{
    COLD_BOOT_MAGIC_0, COLD_BOOT_MAGIC_1, DCP_HEADER_LEN, DCP_REQ_RECV,
    DCP_REQ_RESET_COMMAND_INDEX, DCP_REQ_SEND,
};
use goxlr_mini_proto::{
    DcpCategory, DcpHeader, FirmwareVersion, HardwareInfo, validate_cold_boot_activation,
    validate_raw_category,
};

use crate::transport::{ControlRecipient, ControlSetup, ControlType, UsbError, UsbTransport};

/// Record of every validated DCP command received by the mock hardware.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedDcpCommand {
    pub category: DcpCategory,
    pub sub_index: u16,
    pub command_index: u16,
    pub body: Vec<u8>,
}

/// Fault-injection & hardware configuration for `MockUsbTransport`.
#[derive(Debug, Clone)]
pub struct MockConfig {
    pub require_cold_boot: bool,
    pub corrupt_cold_boot_magic: bool,
    pub firmware: FirmwareVersion,
    pub serial: String,
    pub pipe_stalls_before_reply: u8,
    pub inject_desync_once: bool,
}

impl Default for MockConfig {
    fn default() -> Self {
        Self {
            require_cold_boot: true,
            corrupt_cold_boot_magic: false,
            firmware: FirmwareVersion::new(1, 3, 0, 0),
            serial: String::from("MOCK-GOXLR-MINI-001"),
            pipe_stalls_before_reply: 0,
            inject_desync_once: false,
        }
    }
}

/// Pure-software hardware simulator implementing `UsbTransport`.
pub struct MockUsbTransport {
    config: MockConfig,
    activated: bool,
    remaining_stalls: u8,
    desync_pending: bool,
    pending_replies: VecDeque<Vec<u8>>,
    pub interface_0_claims: u32,
    pub recorded_commands: Vec<CapturedDcpCommand>,
    pub faders: [u8; 4],
    pub button_mask: u32,
    pub mic_level: u16,
}

impl MockUsbTransport {
    #[must_use]
    pub fn new(config: MockConfig) -> Self {
        let activated = !config.require_cold_boot;
        let remaining_stalls = config.pipe_stalls_before_reply;
        let desync_pending = config.inject_desync_once;
        Self {
            config,
            activated,
            remaining_stalls,
            desync_pending,
            pending_replies: VecDeque::new(),
            interface_0_claims: 0,
            recorded_commands: Vec::new(),
            faders: [128, 128, 128, 128],
            button_mask: 0,
            mic_level: 1024,
        }
    }

    pub fn set_physical_fader(&mut self, index: usize, value: u8) {
        if let Some(slot) = self.faders.get_mut(index) {
            *slot = value;
        }
    }

    pub fn set_button_mask(&mut self, mask: u32) {
        self.button_mask = mask;
    }

    fn build_reply_frame(command_id: u32, command_index: u16, body: &[u8]) -> Vec<u8> {
        let hdr = DcpHeader {
            command_id,
            body_len: body.len() as u16,
            command_index,
            status: 0,
        };
        let mut frame = Vec::with_capacity(DCP_HEADER_LEN + body.len());
        frame.extend_from_slice(&hdr.encode());
        frame.extend_from_slice(body);
        frame
    }
}

impl UsbTransport for MockUsbTransport {
    fn control_out(
        &mut self,
        setup: ControlSetup,
        data: &[u8],
        _timeout: Duration,
    ) -> Result<(), UsbError> {
        if setup.control_type != ControlType::Vendor
            || setup.recipient != ControlRecipient::Interface
        {
            return Err(UsbError::Transport(String::from(
                "unexpected control target",
            )));
        }
        if !self.activated {
            return Err(UsbError::PipeStall);
        }
        if setup.request == DCP_REQ_RESET_COMMAND_INDEX {
            self.pending_replies.clear();
            return Ok(());
        }
        if setup.request != DCP_REQ_SEND {
            return Err(UsbError::PipeStall);
        }

        let hdr = DcpHeader::decode(data)?;
        let raw_cat = ((hdr.command_id >> 12) & 0x0fff) as u16;
        let sub_index = (hdr.command_id & 0x0fff) as u16;
        let cat = validate_raw_category(raw_cat)?;
        let body_end = DCP_HEADER_LEN + usize::from(hdr.body_len);
        if data.len() < body_end {
            return Err(UsbError::Transport(String::from("truncated outbound DCP")));
        }
        let body = data[DCP_HEADER_LEN..body_end].to_vec();

        self.recorded_commands.push(CapturedDcpCommand {
            category: cat,
            sub_index,
            command_index: hdr.command_index,
            body,
        });

        let reply_body = match (cat, sub_index) {
            (DcpCategory::GetHardwareInfo, 0) => HardwareInfo {
                firmware: self.config.firmware,
                fpga_count: 1,
                dice_version: FirmwareVersion::new(1, 0, 2, 0),
                serial_number: self.config.serial.clone(),
                manufacture_date: String::from("2026-12-09"),
            }
            .to_sub0_bytes()
            .to_vec(),
            (DcpCategory::GetHardwareInfo, _) => {
                let mut b = vec![0_u8; 36];
                let serial = self.config.serial.as_bytes();
                let scopy = serial.len().min(24);
                b[..scopy].copy_from_slice(&serial[..scopy]);
                let date = b"2026-12-09";
                b[24..24 + date.len()].copy_from_slice(date);
                b
            }
            (DcpCategory::GetButtonStates, _) => {
                let mut b = vec![0_u8; 16];
                b[0..4].copy_from_slice(&self.button_mask.to_le_bytes());
                b[8..12].copy_from_slice(&self.faders);
                b
            }
            (DcpCategory::GetMicrophoneLevel, _) => self.mic_level.to_le_bytes().to_vec(),
            _ => Vec::new(),
        };

        let reply_idx = if self.desync_pending {
            self.desync_pending = false;
            hdr.command_index.wrapping_add(7)
        } else {
            hdr.command_index
        };

        self.pending_replies.push_back(Self::build_reply_frame(
            hdr.command_id,
            reply_idx,
            &reply_body,
        ));
        Ok(())
    }

    fn control_in(
        &mut self,
        setup: ControlSetup,
        _length: u16,
        _timeout: Duration,
    ) -> Result<Vec<u8>, UsbError> {
        if setup.request != DCP_REQ_RECV {
            return Err(UsbError::PipeStall);
        }
        if self.remaining_stalls > 0 {
            self.remaining_stalls -= 1;
            return Err(UsbError::PipeStall);
        }
        match self.pending_replies.pop_front() {
            Some(frame) => Ok(frame),
            None => Ok(Self::build_reply_frame(0, 0, &[])),
        }
    }

    fn cold_boot_activate_and_reset(&mut self) -> Result<(), UsbError> {
        self.interface_0_claims += 1;
        let mut reply = [0_u8; 24];
        if !self.config.corrupt_cold_boot_magic {
            reply[0..4].copy_from_slice(&COLD_BOOT_MAGIC_0.to_le_bytes());
            reply[4..8].copy_from_slice(&COLD_BOOT_MAGIC_1.to_le_bytes());
        }
        validate_cold_boot_activation(&reply)?;
        self.activated = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::DcpSession;
    use goxlr_mini_proto::{InputDevice, RoutingRow};

    #[test]
    fn cold_boot_activates_validates_magic_and_never_reclaims_interface0() {
        let mock = MockUsbTransport::new(MockConfig::default());
        let mut session = DcpSession::new(mock).with_pacing(Duration::ZERO);
        let hw = session.initialize().expect("cold boot init");
        assert_eq!(hw.firmware, FirmwareVersion::new(1, 3, 0, 0));
        assert_eq!(session.transport().interface_0_claims, 1);

        // Steady-state polling & routing commands must never claim Interface 0 again.
        let _ = session.get_button_states().expect("poll states");
        session
            .set_routing_row(
                InputDevice::Microphone,
                &RoutingRow {
                    broadcast_mix: true,
                    mix2: true,
                    ..RoutingRow::default()
                },
            )
            .expect("set routing");
        assert_eq!(session.transport().interface_0_claims, 1);

        let route_cmds: Vec<_> = session
            .transport()
            .recorded_commands
            .iter()
            .filter(|c| c.category == DcpCategory::SetRouting)
            .collect();
        assert_eq!(route_cmds.len(), 2);
        assert_eq!(route_cmds[0].sub_index, 0x02);
        assert_eq!(route_cmds[0].body.len(), 26);
        assert_eq!(route_cmds[1].sub_index, 0x03);
        assert_eq!(route_cmds[1].body.len(), 26);
    }

    #[test]
    fn corrupt_magic_fails_loudly_and_desync_recovers() {
        let bad_mock = MockUsbTransport::new(MockConfig {
            corrupt_cold_boot_magic: true,
            ..MockConfig::default()
        });
        let mut bad_session = DcpSession::new(bad_mock).with_pacing(Duration::ZERO);
        assert!(matches!(
            bad_session.initialize(),
            Err(UsbError::Protocol(
                goxlr_mini_proto::ProtoError::ColdBootMagicMismatch { .. }
            ))
        ));

        let resync_mock = MockUsbTransport::new(MockConfig {
            require_cold_boot: false,
            pipe_stalls_before_reply: 2,
            inject_desync_once: true,
            firmware: FirmwareVersion::new(1, 1, 8, 0),
            ..MockConfig::default()
        });
        let mut session = DcpSession::new(resync_mock).with_pacing(Duration::ZERO);
        let hw = session.initialize().expect("resync & retry");
        assert_eq!(hw.firmware, FirmwareVersion::new(1, 1, 8, 0));

        // Legacy firmware routing must emit 22 bytes cleanly for both L and R channels.
        session
            .set_routing_row(InputDevice::System, &RoutingRow::default())
            .expect("legacy route");
        let route_cmds: Vec<_> = session
            .transport()
            .recorded_commands
            .iter()
            .filter(|c| c.category == DcpCategory::SetRouting)
            .collect();
        assert_eq!(route_cmds.len(), 2);
        assert_eq!(route_cmds[0].sub_index, 0x08);
        assert_eq!(route_cmds[0].body.len(), 22);
        assert_eq!(route_cmds[1].sub_index, 0x09);
        assert_eq!(route_cmds[1].body.len(), 22);
    }
}
