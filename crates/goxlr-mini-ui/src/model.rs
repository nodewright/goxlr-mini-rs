//! Headless view-model state and IPC action builders for `goxlr-mini-ui`.

use std::path::PathBuf;

use goxlr_mini_proto::ipc::ConnectionState;
use goxlr_mini_proto::{
    ChannelId, DaemonStatus, FaderId, FaderStatusSnapshot, FirmwareVersion, InputDevice,
    IpcRequest, IpcResponse, MicEqBand, MiniProfile, OutputDevice, PickupStatus, Submix, SyncMode,
    default_presets_dir, list_preset_names, resolve_preset_path, send_ipc_request,
};

/// Client view-model synchronized with `goxlr-minid` over Unix domain sockets.
#[derive(Debug, Clone)]
pub struct UiState {
    pub socket_path: PathBuf,
    pub status: Option<DaemonStatus>,
    pub banner: String,
}

impl UiState {
    #[must_use]
    pub fn new(socket_path: PathBuf) -> Self {
        Self {
            socket_path,
            status: None,
            banner: String::from("Connecting to goxlr-minid..."),
        }
    }

    pub fn refresh_from_daemon(&mut self) -> bool {
        let prev_status = self.status.clone();
        let prev_banner = self.banner.clone();

        match send_ipc_request(&self.socket_path, &IpcRequest::GetStatus) {
            Ok(IpcResponse::Status(st)) => {
                self.banner = if let Some(ref err) = st.last_error {
                    format!(
                        "Error: {err} (commands={}, profile={})",
                        st.command_count,
                        st.profile_path.display()
                    )
                } else {
                    format!(
                        "Synced (commands={}, profile={})",
                        st.command_count,
                        st.profile_path.display()
                    )
                };
                self.status = Some(*st);
            }
            Ok(IpcResponse::Ack { command_count }) => {
                self.banner = format!("Daemon acknowledged (commands={command_count})");
            }
            Ok(IpcResponse::Error(msg)) => {
                self.banner = format!("Daemon error: {msg}");
            }
            Err(err) => {
                self.status = None;
                self.banner = format!(
                    "Daemon offline at {} ({err}) — start `goxlr-minid` or `goxlr-minid --mock`",
                    self.socket_path.display()
                );
            }
        }

        self.status != prev_status || self.banner != prev_banner
    }

    pub fn dispatch_request(&mut self, req: &IpcRequest) {
        match send_ipc_request(&self.socket_path, req) {
            Ok(IpcResponse::Error(msg)) => {
                self.banner = format!("Action error: {msg}");
            }
            Ok(IpcResponse::Status(st)) => {
                self.status = Some(*st);
                self.banner = String::from("Status updated");
            }
            Ok(IpcResponse::Ack { .. }) => {
                let _ = self.refresh_from_daemon();
            }
            Err(err) => {
                self.banner = format!("IPC error: {err}");
            }
        }
    }

    #[must_use]
    pub fn active_profile(&self) -> MiniProfile {
        self.status
            .as_ref()
            .map_or_else(MiniProfile::default, |s| s.profile.clone())
    }

    #[must_use]
    pub fn firmware_version(&self) -> FirmwareVersion {
        self.status
            .as_ref()
            .map_or_else(FirmwareVersion::default, |s| s.hardware.firmware)
    }

    #[must_use]
    pub fn faders(&self) -> [FaderStatusSnapshot; 4] {
        if let Some(ref st) = self.status {
            return st.faders.clone();
        }
        let default = MiniProfile::default();
        std::array::from_fn(|i| FaderStatusSnapshot {
            fader: FaderId::ALL[i],
            channel: default.faders[i],
            target_volume: default.channel_volume(default.faders[i]),
            muted: false,
            pickup: PickupStatus::Latched,
        })
    }

    #[must_use]
    pub fn connection_badge(&self) -> (String, ConnectionBadgeTone) {
        match &self.status {
            None => (String::from("DAEMON OFFLINE"), ConnectionBadgeTone::Offline),
            Some(st) => match st.connection {
                ConnectionState::Disconnected => (
                    String::from("HARDWARE UNPLUGGED (1220:8fe4)"),
                    ConnectionBadgeTone::Unplugged,
                ),
                ConnectionState::MockConnected => (
                    format!("MOCK (FW {})", st.hardware.firmware),
                    ConnectionBadgeTone::Mock,
                ),
                ConnectionState::UsbConnected => (
                    format!("USB READY (FW {})", st.hardware.firmware),
                    ConnectionBadgeTone::Connected,
                ),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionBadgeTone {
    Connected,
    Mock,
    Unplugged,
    Offline,
}

#[must_use]
pub fn pickup_badge(pickup: PickupStatus) -> (String, bool) {
    match pickup {
        PickupStatus::Latched => (String::from("Latched"), true),
        PickupStatus::WaitingMoveUp { hardware, target } => {
            (format!("Move Pot ^ ({hardware}->{target})"), false)
        }
        PickupStatus::WaitingMoveDown { hardware, target } => {
            (format!("Move Pot v ({hardware}->{target})"), false)
        }
    }
}

#[must_use]
pub fn step_volume(current: u8, delta: i16) -> u8 {
    (i16::from(current) + delta).clamp(0, 255) as u8
}

#[must_use]
pub fn step_eq_gain(current_db: i8, delta: i8) -> i8 {
    current_db.saturating_add(delta).clamp(-9, 9)
}

#[must_use]
pub fn build_volume_step_request(channel: ChannelId, current: u8, delta: i16) -> IpcRequest {
    IpcRequest::SetVolume {
        channel,
        volume: step_volume(current, delta),
    }
}

#[must_use]
pub const fn build_mute_toggle_request(channel: ChannelId, current_muted: bool) -> IpcRequest {
    IpcRequest::SetMute {
        channel,
        muted: !current_muted,
    }
}

#[must_use]
pub const fn build_route_toggle_request(
    input: InputDevice,
    output: OutputDevice,
    current_enabled: bool,
) -> IpcRequest {
    IpcRequest::SetRoute {
        input,
        output,
        enabled: !current_enabled,
    }
}

#[must_use]
pub fn build_eq_step_request(band: MicEqBand, current_db: i8, delta: i8) -> IpcRequest {
    IpcRequest::SetMicEq {
        band,
        gain_db: step_eq_gain(current_db, delta),
    }
}

#[must_use]
pub const fn build_mix_select_request(mix: Submix) -> IpcRequest {
    IpcRequest::SetMonitoredMix { mix }
}

#[must_use]
pub const fn build_reload_soft_pickup_request() -> IpcRequest {
    IpcRequest::ApplyProfile {
        path: None,
        mode: SyncMode::SoftPickup,
    }
}

#[must_use]
pub fn available_presets() -> Vec<String> {
    list_preset_names(&default_presets_dir())
}

#[must_use]
pub fn build_preset_apply_request(name: &str) -> IpcRequest {
    IpcRequest::ApplyProfile {
        path: Some(resolve_preset_path(name)),
        mode: SyncMode::SoftPickup,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_state_reports_offline_badge_without_panicking() {
        let mut ui = UiState::new(PathBuf::from("/tmp/nonexistent-goxlr-mini-test.sock"));
        assert!(ui.refresh_from_daemon());
        assert!(!ui.refresh_from_daemon());
        let (label, tone) = ui.connection_badge();
        assert_eq!(tone, ConnectionBadgeTone::Offline);
        assert_eq!(label, "DAEMON OFFLINE");
        assert!(ui.banner.contains("Daemon offline"));
        assert_eq!(ui.faders().len(), 4);
    }

    #[test]
    fn formats_soft_pickup_badges_and_clamps_steps() {
        assert_eq!(
            pickup_badge(PickupStatus::Latched),
            (String::from("Latched"), true)
        );
        let (up_txt, up_ok) = pickup_badge(PickupStatus::WaitingMoveUp {
            hardware: 40,
            target: 200,
        });
        assert!(!up_ok);
        assert_eq!(up_txt, "Move Pot ^ (40->200)");

        assert_eq!(step_volume(250, 12), 255);
        assert_eq!(step_volume(4, -12), 0);
        assert_eq!(step_eq_gain(8, 3), 9);
        assert_eq!(step_eq_gain(-8, -3), -9);

        assert_eq!(
            build_route_toggle_request(InputDevice::System, OutputDevice::Mix2, false),
            IpcRequest::SetRoute {
                input: InputDevice::System,
                output: OutputDevice::Mix2,
                enabled: true,
            }
        );
        assert_eq!(
            build_preset_apply_request("jam-discord"),
            IpcRequest::ApplyProfile {
                path: Some(default_presets_dir().join("jam-discord.toml")),
                mode: SyncMode::SoftPickup,
            }
        );
        let _ = available_presets();
    }
}
