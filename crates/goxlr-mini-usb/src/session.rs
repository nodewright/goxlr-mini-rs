//! DCP transaction session handling pacing, cold-boot init, retries, and resync.

use std::time::{Duration, Instant};

use goxlr_mini_proto::constants::{
    DCP_MAX_FRAME_LEN, DCP_REQ_RECV, DCP_REQ_RESET_COMMAND_INDEX, DCP_REQ_SEND, MAX_PIPE_RETRIES,
    MINI_COMMAND_PACING_MS,
};
use goxlr_mini_proto::mixer::encode_fader_assignment;
use goxlr_mini_proto::{
    ChannelId, DcpCategory, DcpResponse, FaderId, FirmwareVersion, HardwareInfo,
    HardwareInputState, MicParams, MiniColourScheme, ProtoError, RoutingRow, Submix,
    decode_button_states, decode_response, encode_animation_mode, encode_button_states,
    encode_channel_mute, encode_channel_volume, encode_colour_map, encode_mic_param_pairs,
    encode_monitored_mix, encode_request, encode_routing_row_lr, encode_submix_assignments,
};

use crate::transport::{ControlRecipient, ControlSetup, ControlType, UsbError, UsbTransport};

/// Stateful DCP control session over any `UsbTransport`.
pub struct DcpSession<T: UsbTransport> {
    transport: T,
    command_index: u16,
    pacing: Duration,
    timeout: Duration,
    last_transfer: Option<Instant>,
    firmware: FirmwareVersion,
}

impl<T: UsbTransport> DcpSession<T> {
    #[must_use]
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            command_index: 1,
            pacing: Duration::from_millis(MINI_COMMAND_PACING_MS),
            timeout: Duration::from_millis(250),
            last_transfer: None,
            firmware: FirmwareVersion::default(),
        }
    }

    #[must_use]
    pub fn with_pacing(mut self, pacing: Duration) -> Self {
        self.pacing = pacing;
        self
    }

    #[must_use]
    pub const fn firmware(&self) -> FirmwareVersion {
        self.firmware
    }

    #[must_use]
    pub const fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Probes DCP readiness (`ResetCommandIndex`), triggering cold-boot activation if stalled.
    pub fn initialize(&mut self) -> Result<HardwareInfo, UsbError> {
        match self.reset_command_index_probe() {
            Ok(()) => {
                self.flush_pending();
            }
            Err(UsbError::PipeStall) => {
                self.transport.cold_boot_activate_and_reset()?;
                std::thread::sleep(Duration::from_millis(25));
                self.reset_command_index_probe()?;
                self.flush_pending();
            }
            Err(err) => return Err(err),
        }

        let hw = self.get_hardware_info()?;
        self.firmware = hw.firmware;
        Ok(hw)
    }

    pub fn get_hardware_info(&mut self) -> Result<HardwareInfo, UsbError> {
        let sub0 = self.send_command(DcpCategory::GetHardwareInfo, 0, &[])?;
        let sub1 = self.send_command(DcpCategory::GetHardwareInfo, 1, &[])?;
        Ok(HardwareInfo::from_dcp_replies(&sub0.body, &sub1.body)?)
    }

    pub fn get_button_states(&mut self) -> Result<HardwareInputState, UsbError> {
        let resp = self.send_command(DcpCategory::GetButtonStates, 0, &[])?;
        Ok(decode_button_states(&resp.body)?)
    }

    pub fn get_microphone_level(&mut self) -> Result<u16, UsbError> {
        let resp = self.send_command(DcpCategory::GetMicrophoneLevel, 0, &[])?;
        if resp.body.len() < 2 {
            return Err(UsbError::Protocol(ProtoError::InvalidPayloadLength {
                context: "GetMicrophoneLevel",
                actual: resp.body.len(),
            }));
        }
        Ok(u16::from_le_bytes([resp.body[0], resp.body[1]]))
    }

    pub fn set_fader_channel(
        &mut self,
        fader: FaderId,
        channel: ChannelId,
    ) -> Result<(), UsbError> {
        let body = encode_fader_assignment(channel);
        self.send_command(DcpCategory::SetFader, fader as u16, &body)?;
        Ok(())
    }

    pub fn set_channel_volume(&mut self, channel: ChannelId, volume: u8) -> Result<(), UsbError> {
        let body = encode_channel_volume(volume);
        self.send_command(
            DcpCategory::SetChannelVolume,
            u16::from(channel.wire_id()),
            &body,
        )?;
        Ok(())
    }

    pub fn set_channel_mute(&mut self, channel: ChannelId, muted: bool) -> Result<(), UsbError> {
        let body = encode_channel_mute(muted);
        self.send_command(
            DcpCategory::SetChannelState,
            u16::from(channel.wire_id()),
            &body,
        )?;
        Ok(())
    }

    pub fn set_routing_row(
        &mut self,
        input: goxlr_mini_proto::InputDevice,
        row: &RoutingRow,
    ) -> Result<(), UsbError> {
        let (left_sub, right_sub) = input.wire_lr_sub_indices();
        let (left, right) = encode_routing_row_lr(&self.firmware, row);
        self.send_command(DcpCategory::SetRouting, left_sub, &left)?;
        self.send_command(DcpCategory::SetRouting, right_sub, &right)?;
        Ok(())
    }

    pub fn set_button_states(&mut self, states: &[u8; 24]) -> Result<(), UsbError> {
        let body = encode_button_states(states);
        self.send_command(DcpCategory::SetButtonStates, 0, &body)?;
        Ok(())
    }

    pub fn set_mic_params(&mut self, params: &MicParams) -> Result<(), UsbError> {
        let body = encode_mic_param_pairs(params);
        self.send_command(DcpCategory::SetMicrophoneParameters, 0, &body)?;
        Ok(())
    }

    pub fn set_colour_map(&mut self, scheme: &MiniColourScheme) -> Result<(), UsbError> {
        let body = encode_colour_map(&self.firmware, scheme);
        self.send_command(DcpCategory::SetColourMap, 0, &body)?;
        if self.firmware.supports_animations() {
            let anim = encode_animation_mode(
                scheme.animation_mode,
                scheme.animation_mod1,
                scheme.animation_mod2,
                false,
            );
            self.send_command(DcpCategory::SetAnimationMode, 0, &anim)?;
        }
        Ok(())
    }

    pub fn set_submixes(&mut self, assignments: &[Submix; 8]) -> Result<(), UsbError> {
        if !self.firmware.supports_submix() {
            return Ok(());
        }
        let body = encode_submix_assignments(&self.firmware, assignments);
        self.send_command(DcpCategory::SetChannelMixes, 0, &body)?;
        Ok(())
    }

    pub fn set_monitored_mix(&mut self, mix: Submix) -> Result<(), UsbError> {
        if !self.firmware.supports_submix() {
            return Ok(());
        }
        let body = encode_monitored_mix(mix);
        self.send_command(DcpCategory::SetMonitoredMix, 0, &body)?;
        Ok(())
    }

    /// Sends one DCP request and reads its matching response with retry/resync.
    pub fn send_command(
        &mut self,
        category: DcpCategory,
        sub_index: u16,
        body: &[u8],
    ) -> Result<DcpResponse, UsbError> {
        match self.send_command_once(category, sub_index, body) {
            Ok(resp) => Ok(resp),
            Err(UsbError::Protocol(ProtoError::CommandIndexMismatch { .. })) => {
                self.reset_command_index_probe()?;
                self.flush_pending();
                self.command_index = 1;
                self.send_command_once(category, sub_index, body)
            }
            Err(err) => Err(err),
        }
    }

    fn send_command_once(
        &mut self,
        category: DcpCategory,
        sub_index: u16,
        body: &[u8],
    ) -> Result<DcpResponse, UsbError> {
        if self.command_index == u16::MAX {
            self.reset_command_index_probe()?;
            self.flush_pending();
            self.command_index = 1;
        }
        let idx = self.command_index;
        self.command_index = self.command_index.wrapping_add(1).max(1);

        let frame = encode_request(category, sub_index, idx, body)?;
        self.wait_pacing();

        let mut out_ok = false;
        let mut last_err = UsbError::PipeStall;
        for _ in 0..MAX_PIPE_RETRIES {
            match self.transport.control_out(
                ControlSetup {
                    control_type: ControlType::Vendor,
                    recipient: ControlRecipient::Interface,
                    request: DCP_REQ_SEND,
                    value: 0,
                    index: 0,
                },
                &frame,
                self.timeout,
            ) {
                Ok(()) => {
                    out_ok = true;
                    break;
                }
                Err(UsbError::PipeStall) => {
                    last_err = UsbError::PipeStall;
                    if !self.pacing.is_zero() {
                        std::thread::sleep(self.pacing);
                    }
                }
                Err(err) => return Err(err),
            }
        }
        if !out_ok {
            return Err(last_err);
        }

        self.wait_pacing();
        for _ in 0..MAX_PIPE_RETRIES {
            match self.transport.control_in(
                ControlSetup {
                    control_type: ControlType::Vendor,
                    recipient: ControlRecipient::Interface,
                    request: DCP_REQ_RECV,
                    value: 0,
                    index: 0,
                },
                DCP_MAX_FRAME_LEN as u16,
                self.timeout,
            ) {
                Ok(raw) => {
                    self.last_transfer = Some(Instant::now());
                    return Ok(decode_response(&raw, idx)?);
                }
                Err(UsbError::PipeStall) => {
                    last_err = UsbError::PipeStall;
                    if !self.pacing.is_zero() {
                        std::thread::sleep(self.pacing);
                    }
                }
                Err(err) => return Err(err),
            }
        }
        Err(last_err)
    }

    fn reset_command_index_probe(&mut self) -> Result<(), UsbError> {
        self.wait_pacing();
        let res = self.transport.control_out(
            ControlSetup {
                control_type: ControlType::Vendor,
                recipient: ControlRecipient::Interface,
                request: DCP_REQ_RESET_COMMAND_INDEX,
                value: 0,
                index: 0,
            },
            &[],
            self.timeout,
        );
        self.last_transfer = Some(Instant::now());
        res
    }

    fn flush_pending(&mut self) {
        let _ = self.transport.control_in(
            ControlSetup {
                control_type: ControlType::Vendor,
                recipient: ControlRecipient::Interface,
                request: DCP_REQ_RECV,
                value: 0,
                index: 0,
            },
            DCP_MAX_FRAME_LEN as u16,
            self.timeout,
        );
        self.last_transfer = Some(Instant::now());
    }

    fn wait_pacing(&self) {
        if self.pacing.is_zero() {
            return;
        }
        if let Some(prev) = self.last_transfer {
            let elapsed = prev.elapsed();
            if elapsed < self.pacing {
                std::thread::sleep(self.pacing - elapsed);
            }
        }
    }
}
