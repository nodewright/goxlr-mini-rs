//! Clean-room pure-Rust GoXLR Mini daemon library & Unix domain socket controller.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use goxlr_mini_proto::ipc::ConnectionState;
use goxlr_mini_proto::{
    ChannelId, DaemonStatus, FaderId, FaderPickupState, FaderStatusSnapshot, HardwareInfo,
    InputDevice, IpcRequest, IpcResponse, MiniButton, MiniProfile, SyncMode,
    build_mini_button_states,
};
use goxlr_mini_usb::{
    CapturedDcpCommand, DcpSession, MockConfig, MockUsbTransport, NusbTransport, UsbError,
};

enum SessionBackend {
    Disconnected,
    Usb(Box<DcpSession<NusbTransport>>),
    Mock(Box<DcpSession<MockUsbTransport>>),
}

impl SessionBackend {
    fn connection_state(&self) -> ConnectionState {
        match self {
            Self::Disconnected => ConnectionState::Disconnected,
            Self::Usb(_) => ConnectionState::UsbConnected,
            Self::Mock(_) => ConnectionState::MockConnected,
        }
    }
}

/// Runtime options for `goxlr-minid`.
#[derive(Debug, Clone)]
pub struct DaemonConfig {
    pub socket_path: PathBuf,
    pub profile_path: PathBuf,
    pub mock: bool,
    pub mock_zero_pacing: bool,
    pub poll_interval: Duration,
}

/// Synchronized state machine coordinating hardware USB/Mock sessions, soft-pickup
/// faders, and declarative `MiniProfile` state.
pub struct DaemonController {
    backend: SessionBackend,
    hardware: HardwareInfo,
    profile: MiniProfile,
    profile_path: PathBuf,
    pickups: [FaderPickupState; 4],
    prev_button_mask: u32,
    bleep_pressed: bool,
    mic_level_raw: u16,
    command_count: u64,
    last_error: Option<String>,
    mock_mode: bool,
    mock_zero_pacing: bool,
}

impl DaemonController {
    /// Creates a new controller in USB or deterministic `--mock` mode.
    #[must_use]
    pub fn new(config: &DaemonConfig) -> Self {
        let profile = MiniProfile::load_or_default(&config.profile_path).unwrap_or_default();
        let pickups = std::array::from_fn(|i| {
            let ch = profile.faders[i];
            let target = profile.channel_volume(ch);
            FaderPickupState::new(target, matches!(profile.sync_mode, SyncMode::ForceApply))
        });

        let mut controller = Self {
            backend: SessionBackend::Disconnected,
            hardware: HardwareInfo::default(),
            profile,
            profile_path: config.profile_path.clone(),
            pickups,
            prev_button_mask: 0,
            bleep_pressed: false,
            mic_level_raw: 0,
            command_count: 0,
            last_error: None,
            mock_mode: config.mock,
            mock_zero_pacing: config.mock_zero_pacing,
        };
        let _ = controller.try_connect();
        controller
    }

    pub fn try_connect(&mut self) -> bool {
        let res: Result<(SessionBackend, HardwareInfo), UsbError> = if self.mock_mode {
            let mock = MockUsbTransport::new(MockConfig::default());
            let mut session = DcpSession::new(mock);
            if self.mock_zero_pacing {
                session = session.with_pacing(Duration::ZERO);
            }
            session
                .initialize()
                .map(|hw| (SessionBackend::Mock(Box::new(session)), hw))
        } else {
            NusbTransport::open_first().and_then(|tr| {
                let mut session = DcpSession::new(tr);
                session
                    .initialize()
                    .map(|hw| (SessionBackend::Usb(Box::new(session)), hw))
            })
        };

        match res {
            Ok((backend, hw)) => {
                self.backend = backend;
                self.hardware = hw;
                self.last_error = None;
                let sync_mode = self.profile.sync_mode;
                if let Err(err) = self.push_full_profile(sync_mode) {
                    self.handle_io_error(&err);
                    return false;
                }
                eprintln!(
                    "goxlr-minid: connected ({:?}) FW {} serial {}",
                    self.backend.connection_state(),
                    self.hardware.firmware,
                    self.hardware.serial_number
                );
                true
            }
            Err(err) => {
                let msg = err.to_string();
                if self.last_error.as_deref() != Some(msg.as_str()) {
                    eprintln!("goxlr-minid: connect failed: {msg}");
                }
                self.backend = SessionBackend::Disconnected;
                self.last_error = Some(msg);
                false
            }
        }
    }

    fn handle_io_error(&mut self, err: &UsbError) {
        let msg = err.to_string();
        eprintln!("goxlr-minid: usb error: {msg}");
        self.last_error = Some(msg);
        if matches!(
            err,
            UsbError::Disconnected | UsbError::DeviceNotFound | UsbError::Timeout
        ) {
            self.backend = SessionBackend::Disconnected;
        }
    }

    fn with_session<F>(&mut self, mut op: F) -> Result<(), UsbError>
    where
        F: FnMut(&mut dyn DynDcpSession) -> Result<(), UsbError>,
    {
        match &mut self.backend {
            SessionBackend::Disconnected => Ok(()),
            SessionBackend::Usb(s) => {
                let res = op(s.as_mut());
                if res.is_ok() {
                    self.command_count += 1;
                }
                res
            }
            SessionBackend::Mock(s) => {
                let res = op(s.as_mut());
                if res.is_ok() {
                    self.command_count += 1;
                }
                res
            }
        }
    }

    fn sync_button_leds(&mut self) -> Result<(), UsbError> {
        let fader_muted =
            std::array::from_fn(|i| self.profile.channel_muted(self.profile.faders[i]));
        let cough_muted = self.profile.channel_muted(ChannelId::Mic);
        let states = build_mini_button_states(fader_muted, self.bleep_pressed, cough_muted);
        self.with_session(|s| s.set_button_states(&states))
    }

    fn push_full_profile(&mut self, mode: SyncMode) -> Result<(), UsbError> {
        let profile = self.profile.clone();

        // Read current physical sliders before applying so SoftPickup preserves pots.
        let mut hw_faders = None;
        match &mut self.backend {
            SessionBackend::Usb(s) => {
                if let Ok(st) = s.get_button_states() {
                    self.command_count += 1;
                    hw_faders = Some(st.faders);
                }
            }
            SessionBackend::Mock(s) => {
                if let Ok(st) = s.get_button_states() {
                    self.command_count += 1;
                    hw_faders = Some(st.faders);
                }
            }
            SessionBackend::Disconnected => {}
        }

        for (i, pickup) in self.pickups.iter_mut().enumerate() {
            if let Some(faders) = hw_faders {
                pickup.last_hardware = Some(faders[i]);
            }
            let target = profile.channel_volume(profile.faders[i]);
            pickup.apply_software_target(target, mode);
        }

        if matches!(self.backend, SessionBackend::Disconnected) {
            return Ok(());
        }

        for (i, &ch) in profile.faders.iter().enumerate() {
            let fader = FaderId::ALL[i];
            self.with_session(|s| s.set_fader_channel(fader, ch))?;
        }

        for &ch in &ChannelId::ALL {
            let fader_idx = profile.faders.iter().position(|&fc| fc == ch);
            let vol = profile.channel_volume(ch);
            if let Some(idx) = fader_idx {
                if self.pickups[idx].latched {
                    self.with_session(|s| s.set_channel_volume(ch, vol))?;
                }
            } else {
                self.with_session(|s| s.set_channel_volume(ch, vol))?;
            }
            let muted = profile.channel_muted(ch);
            self.with_session(|s| s.set_channel_mute(ch, muted))?;
        }

        for &input in &InputDevice::ALL {
            let row = *profile.routing.row(input);
            self.with_session(|s| s.set_routing_row(input, &row))?;
        }

        self.with_session(|s| s.set_submixes(&profile.submixes))?;
        self.with_session(|s| s.set_monitored_mix(profile.monitored_mix))?;
        self.with_session(|s| s.set_mic_params(&profile.mic))?;
        self.with_session(|s| s.set_colour_map(&profile.colours))?;
        self.sync_button_leds()?;
        Ok(())
    }

    /// Polls physical Mini faders/buttons & mic telemetry once.
    pub fn poll_once(&mut self) {
        if matches!(self.backend, SessionBackend::Disconnected) {
            return;
        }
        let poll_res = match &mut self.backend {
            SessionBackend::Usb(s) => s
                .get_button_states()
                .and_then(|btns| Ok((btns, s.get_microphone_level()?))),
            SessionBackend::Mock(s) => s
                .get_button_states()
                .and_then(|btns| Ok((btns, s.get_microphone_level()?))),
            SessionBackend::Disconnected => return,
        };

        let (hw, mic_lvl) = match poll_res {
            Ok(v) => v,
            Err(err) => {
                self.handle_io_error(&err);
                return;
            }
        };
        self.mic_level_raw = mic_lvl;

        for (i, &pot) in hw.faders.iter().enumerate() {
            if let Some(new_vol) = self.pickups[i].on_hardware_sample(pot) {
                let ch = self.profile.faders[i];
                self.profile.set_channel_volume(ch, new_vol);
                if let Err(err) = self.with_session(|s| s.set_channel_volume(ch, new_vol)) {
                    self.handle_io_error(&err);
                    return;
                }
            }
        }

        let mut leds_dirty = false;
        let rising = hw.button_mask & !self.prev_button_mask;
        self.prev_button_mask = hw.button_mask;
        let mute_buttons = [
            (MiniButton::FaderAMute, 0usize),
            (MiniButton::FaderBMute, 1),
            (MiniButton::FaderCMute, 2),
            (MiniButton::FaderDMute, 3),
        ];
        for (btn, idx) in mute_buttons {
            if (rising & (1_u32 << (btn as u8))) != 0 {
                let ch = self.profile.faders[idx];
                let next_mute = !self.profile.channel_muted(ch);
                self.profile.set_channel_muted(ch, next_mute);
                if let Err(err) = self.with_session(|s| s.set_channel_mute(ch, next_mute)) {
                    self.handle_io_error(&err);
                    return;
                }
                leds_dirty = true;
            }
        }
        if (rising & (1_u32 << (MiniButton::Cough as u8))) != 0 {
            let next_mute = !self.profile.channel_muted(ChannelId::Mic);
            self.profile.set_channel_muted(ChannelId::Mic, next_mute);
            if let Err(err) = self.with_session(|s| s.set_channel_mute(ChannelId::Mic, next_mute)) {
                self.handle_io_error(&err);
                return;
            }
            leds_dirty = true;
        }
        let bleep_now = hw.is_pressed(MiniButton::Bleep);
        if bleep_now != self.bleep_pressed {
            self.bleep_pressed = bleep_now;
            leds_dirty = true;
        }
        if leds_dirty && let Err(err) = self.sync_button_leds() {
            self.handle_io_error(&err);
        }
    }

    #[must_use]
    pub fn status(&self) -> DaemonStatus {
        let faders = std::array::from_fn(|i| {
            let fader = FaderId::ALL[i];
            let channel = self.profile.faders[i];
            FaderStatusSnapshot {
                fader,
                channel,
                target_volume: self.pickups[i].target,
                muted: self.profile.channel_muted(channel),
                pickup: self.pickups[i].status(),
            }
        });

        DaemonStatus {
            connection: self.backend.connection_state(),
            hardware: self.hardware.clone(),
            profile: self.profile.clone(),
            faders,
            mic_level_raw: self.mic_level_raw,
            profile_path: self.profile_path.clone(),
            command_count: self.command_count,
            last_error: self.last_error.clone(),
        }
    }

    /// Returns recorded USB commands when running in `--mock` mode (primarily for tests).
    #[must_use]
    pub fn mock_recorded_commands(&self) -> Vec<CapturedDcpCommand> {
        match &self.backend {
            SessionBackend::Mock(s) => s.transport().recorded_commands.clone(),
            _ => Vec::new(),
        }
    }

    pub fn handle_request(&mut self, req: IpcRequest, stop_flag: &AtomicBool) -> IpcResponse {
        match req {
            IpcRequest::GetStatus => IpcResponse::Status(Box::new(self.status())),
            IpcRequest::SetFaderChannel { fader, channel } => {
                self.profile.faders[fader.index()] = channel;
                let target = self.profile.channel_volume(channel);
                self.pickups[fader.index()].apply_software_target(target, self.profile.sync_mode);
                match self
                    .with_session(|s| s.set_fader_channel(fader, channel))
                    .and_then(|()| self.sync_button_leds())
                {
                    Ok(()) => IpcResponse::Ack {
                        command_count: self.command_count,
                    },
                    Err(e) => {
                        self.handle_io_error(&e);
                        IpcResponse::Error(e.to_string())
                    }
                }
            }
            IpcRequest::SetVolume { channel, volume } => {
                self.profile.set_channel_volume(channel, volume);
                for (i, &assigned) in self.profile.faders.iter().enumerate() {
                    if assigned == channel {
                        self.pickups[i].apply_software_target(volume, SyncMode::ForceApply);
                    }
                }
                match self.with_session(|s| s.set_channel_volume(channel, volume)) {
                    Ok(()) => IpcResponse::Ack {
                        command_count: self.command_count,
                    },
                    Err(e) => {
                        self.handle_io_error(&e);
                        IpcResponse::Error(e.to_string())
                    }
                }
            }
            IpcRequest::SetMute { channel, muted } => {
                self.profile.set_channel_muted(channel, muted);
                match self
                    .with_session(|s| s.set_channel_mute(channel, muted))
                    .and_then(|()| self.sync_button_leds())
                {
                    Ok(()) => IpcResponse::Ack {
                        command_count: self.command_count,
                    },
                    Err(e) => {
                        self.handle_io_error(&e);
                        IpcResponse::Error(e.to_string())
                    }
                }
            }
            IpcRequest::SetRoute {
                input,
                output,
                enabled,
            } => {
                let row = self.profile.routing.row_mut(input);
                row.set(output, enabled);
                let updated = *row;
                match self.with_session(|s| s.set_routing_row(input, &updated)) {
                    Ok(()) => IpcResponse::Ack {
                        command_count: self.command_count,
                    },
                    Err(e) => {
                        self.handle_io_error(&e);
                        IpcResponse::Error(e.to_string())
                    }
                }
            }
            IpcRequest::SetSubmix { channel, mix } => {
                if let Some(pos) = ChannelId::MIXABLE.iter().position(|&c| c == channel) {
                    self.profile.submixes[pos] = mix;
                    let submixes = self.profile.submixes;
                    match self.with_session(|s| s.set_submixes(&submixes)) {
                        Ok(()) => IpcResponse::Ack {
                            command_count: self.command_count,
                        },
                        Err(e) => {
                            self.handle_io_error(&e);
                            IpcResponse::Error(e.to_string())
                        }
                    }
                } else {
                    IpcResponse::Error(String::from("channel does not support submix assignment"))
                }
            }
            IpcRequest::SetMonitoredMix { mix } => {
                self.profile.monitored_mix = mix;
                match self.with_session(|s| s.set_monitored_mix(mix)) {
                    Ok(()) => IpcResponse::Ack {
                        command_count: self.command_count,
                    },
                    Err(e) => {
                        self.handle_io_error(&e);
                        IpcResponse::Error(e.to_string())
                    }
                }
            }
            IpcRequest::SetMicEq { band, gain_db } => {
                self.profile.mic.eq.set_gain_db(band, gain_db);
                let mic = self.profile.mic;
                match self.with_session(|s| s.set_mic_params(&mic)) {
                    Ok(()) => IpcResponse::Ack {
                        command_count: self.command_count,
                    },
                    Err(e) => {
                        self.handle_io_error(&e);
                        IpcResponse::Error(e.to_string())
                    }
                }
            }
            IpcRequest::SetMicInput { mic_type, gain_db } => {
                self.profile.mic.mic_type = mic_type;
                self.profile.mic.gain_db = gain_db.clamp(0, 72);
                let mic = self.profile.mic;
                match self.with_session(|s| s.set_mic_params(&mic)) {
                    Ok(()) => IpcResponse::Ack {
                        command_count: self.command_count,
                    },
                    Err(e) => {
                        self.handle_io_error(&e);
                        IpcResponse::Error(e.to_string())
                    }
                }
            }
            IpcRequest::SetGate(gate) => {
                self.profile.mic.gate = gate;
                let mic = self.profile.mic;
                match self.with_session(|s| s.set_mic_params(&mic)) {
                    Ok(()) => IpcResponse::Ack {
                        command_count: self.command_count,
                    },
                    Err(e) => {
                        self.handle_io_error(&e);
                        IpcResponse::Error(e.to_string())
                    }
                }
            }
            IpcRequest::SetCompressor(comp) => {
                self.profile.mic.comp = comp;
                let mic = self.profile.mic;
                match self.with_session(|s| s.set_mic_params(&mic)) {
                    Ok(()) => IpcResponse::Ack {
                        command_count: self.command_count,
                    },
                    Err(e) => {
                        self.handle_io_error(&e);
                        IpcResponse::Error(e.to_string())
                    }
                }
            }
            IpcRequest::ApplyProfile { path, mode } => {
                let target_path = path.unwrap_or_else(|| self.profile_path.clone());
                match MiniProfile::load_or_default(&target_path) {
                    Ok(loaded) => {
                        self.profile = loaded;
                        self.profile_path = target_path;
                        match self.push_full_profile(mode) {
                            Ok(()) => IpcResponse::Ack {
                                command_count: self.command_count,
                            },
                            Err(e) => {
                                self.handle_io_error(&e);
                                IpcResponse::Error(e.to_string())
                            }
                        }
                    }
                    Err(e) => IpcResponse::Error(e.to_string()),
                }
            }
            IpcRequest::SaveProfile { path } => {
                let target_path = path.unwrap_or_else(|| self.profile_path.clone());
                match self.profile.save_to_file(&target_path) {
                    Ok(()) => {
                        self.profile_path = target_path;
                        IpcResponse::Ack {
                            command_count: self.command_count,
                        }
                    }
                    Err(e) => IpcResponse::Error(e.to_string()),
                }
            }
            IpcRequest::SimulateHardwarePot { fader, position } => {
                if let SessionBackend::Mock(ref mut s) = self.backend {
                    s.transport_mut()
                        .set_physical_fader(fader.index(), position);
                    self.poll_once();
                    IpcResponse::Ack {
                        command_count: self.command_count,
                    }
                } else {
                    IpcResponse::Error(String::from(
                        "SimulateHardwarePot is only supported in --mock mode",
                    ))
                }
            }
            IpcRequest::Shutdown => {
                stop_flag.store(true, Ordering::Release);
                IpcResponse::Ack {
                    command_count: self.command_count,
                }
            }
        }
    }
}

trait DynDcpSession {
    fn set_fader_channel(&mut self, fader: FaderId, channel: ChannelId) -> Result<(), UsbError>;
    fn set_channel_volume(&mut self, channel: ChannelId, volume: u8) -> Result<(), UsbError>;
    fn set_channel_mute(&mut self, channel: ChannelId, muted: bool) -> Result<(), UsbError>;
    fn set_routing_row(
        &mut self,
        input: InputDevice,
        row: &goxlr_mini_proto::RoutingRow,
    ) -> Result<(), UsbError>;
    fn set_submixes(&mut self, assignments: &[goxlr_mini_proto::Submix; 8])
    -> Result<(), UsbError>;
    fn set_monitored_mix(&mut self, mix: goxlr_mini_proto::Submix) -> Result<(), UsbError>;
    fn set_mic_params(&mut self, params: &goxlr_mini_proto::MicParams) -> Result<(), UsbError>;
    fn set_colour_map(
        &mut self,
        scheme: &goxlr_mini_proto::MiniColourScheme,
    ) -> Result<(), UsbError>;
    fn set_button_states(&mut self, states: &[u8; 24]) -> Result<(), UsbError>;
}

impl<T: goxlr_mini_usb::UsbTransport> DynDcpSession for DcpSession<T> {
    fn set_fader_channel(&mut self, fader: FaderId, channel: ChannelId) -> Result<(), UsbError> {
        DcpSession::set_fader_channel(self, fader, channel)
    }
    fn set_channel_volume(&mut self, channel: ChannelId, volume: u8) -> Result<(), UsbError> {
        DcpSession::set_channel_volume(self, channel, volume)
    }
    fn set_channel_mute(&mut self, channel: ChannelId, muted: bool) -> Result<(), UsbError> {
        DcpSession::set_channel_mute(self, channel, muted)
    }
    fn set_routing_row(
        &mut self,
        input: InputDevice,
        row: &goxlr_mini_proto::RoutingRow,
    ) -> Result<(), UsbError> {
        DcpSession::set_routing_row(self, input, row)
    }
    fn set_submixes(
        &mut self,
        assignments: &[goxlr_mini_proto::Submix; 8],
    ) -> Result<(), UsbError> {
        DcpSession::set_submixes(self, assignments)
    }
    fn set_monitored_mix(&mut self, mix: goxlr_mini_proto::Submix) -> Result<(), UsbError> {
        DcpSession::set_monitored_mix(self, mix)
    }
    fn set_mic_params(&mut self, params: &goxlr_mini_proto::MicParams) -> Result<(), UsbError> {
        DcpSession::set_mic_params(self, params)
    }
    fn set_colour_map(
        &mut self,
        scheme: &goxlr_mini_proto::MiniColourScheme,
    ) -> Result<(), UsbError> {
        DcpSession::set_colour_map(self, scheme)
    }
    fn set_button_states(&mut self, states: &[u8; 24]) -> Result<(), UsbError> {
        DcpSession::set_button_states(self, states)
    }
}

/// Starts the Unix socket IPC listener + USB/mock polling loop cleanly until `stop` becomes true.
pub fn run_daemon(
    config: &DaemonConfig,
    stop: Arc<AtomicBool>,
    ready_tx: Option<std::sync::mpsc::Sender<()>>,
) -> std::io::Result<()> {
    if let Some(parent) = config.socket_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let _ = std::fs::remove_file(&config.socket_path);

    let listener = UnixListener::bind(&config.socket_path)?;
    let _ = std::fs::set_permissions(&config.socket_path, std::fs::Permissions::from_mode(0o600));
    listener.set_nonblocking(true)?;

    let controller = Arc::new(Mutex::new(DaemonController::new(config)));
    let poll_controller = Arc::clone(&controller);
    let poll_stop = Arc::clone(&stop);
    let poll_interval = config.poll_interval;

    let poller = thread::Builder::new()
        .name(String::from("goxlr-mini-poll"))
        .spawn(move || {
            let mut reconnect_ticks = 0u32;
            while !poll_stop.load(Ordering::Acquire) {
                if let Ok(mut guard) = poll_controller.lock() {
                    if matches!(guard.backend, SessionBackend::Disconnected) {
                        reconnect_ticks += 1;
                        if reconnect_ticks >= 30 {
                            reconnect_ticks = 0;
                            let _ = guard.try_connect();
                        }
                    } else {
                        reconnect_ticks = 0;
                        guard.poll_once();
                    }
                }
                thread::sleep(poll_interval);
            }
        })?;

    if let Some(tx) = ready_tx {
        let _ = tx.send(());
    }

    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                handle_client_connection(stream, &controller, &stop);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(20));
            }
        }
    }

    let _ = poller.join();
    let _ = std::fs::remove_file(&config.socket_path);
    Ok(())
}

fn handle_client_connection(
    mut stream: UnixStream,
    controller: &Arc<Mutex<DaemonController>>,
    stop: &AtomicBool,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }

    let resp = match serde_json::from_str::<IpcRequest>(&line) {
        Ok(req) => match controller.lock() {
            Ok(mut guard) => guard.handle_request(req, stop),
            Err(poisoned) => poisoned.into_inner().handle_request(req, stop),
        },
        Err(e) => IpcResponse::Error(format!("invalid JSON request: {e}")),
    };

    if let Ok(mut out) = serde_json::to_string(&resp) {
        out.push('\n');
        let _ = stream.write_all(out.as_bytes());
        let _ = stream.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use goxlr_mini_proto::{ButtonLedState, DcpCategory};

    #[test]
    fn emits_animation_before_colour_map_and_syncs_button_leds_on_mute_cough_bleep() {
        let tmp = std::env::temp_dir().join(format!("goxlr-daemon-leds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create tmp");

        let cfg = DaemonConfig {
            socket_path: tmp.join("goxlr.sock"),
            profile_path: tmp.join("profile.toml"),
            mock: true,
            mock_zero_pacing: true,
            poll_interval: Duration::from_millis(25),
        };
        let mut ctrl = DaemonController::new(&cfg);
        let init_cmds = ctrl.mock_recorded_commands();

        let anim_pos = init_cmds
            .iter()
            .position(|c| c.category == DcpCategory::SetAnimationMode)
            .expect("SetAnimationMode emitted");
        let colour_pos = init_cmds
            .iter()
            .position(|c| c.category == DcpCategory::SetColourMap)
            .expect("SetColourMap emitted");
        assert!(anim_pos < colour_pos);

        let init_led_cmd = init_cmds
            .iter()
            .rfind(|c| c.category == DcpCategory::SetButtonStates)
            .expect("initial SetButtonStates emitted");
        assert_eq!(init_led_cmd.body.len(), 24);
        assert_eq!(init_led_cmd.body[4], ButtonLedState::Colour2 as u8);
        assert_eq!(init_led_cmd.body[22], ButtonLedState::Colour2 as u8);
        assert_eq!(init_led_cmd.body[23], ButtonLedState::Colour2 as u8);

        let stop = AtomicBool::new(false);
        let resp = ctrl.handle_request(
            IpcRequest::SetMute {
                channel: ChannelId::Mic,
                muted: true,
            },
            &stop,
        );
        assert!(matches!(resp, IpcResponse::Ack { .. }));

        let after_mute = ctrl.mock_recorded_commands();
        let mute_led_cmd = after_mute
            .iter()
            .rfind(|c| c.category == DcpCategory::SetButtonStates)
            .expect("SetButtonStates after SetMute");
        assert_eq!(mute_led_cmd.body[4], ButtonLedState::Colour1 as u8);
        assert_eq!(mute_led_cmd.body[23], ButtonLedState::Colour1 as u8);

        // Press Cough (unmutes Mic) + Bleep simultaneously via mock USB buttons.
        if let SessionBackend::Mock(ref mut s) = ctrl.backend {
            let mask = (1_u32 << (MiniButton::Cough as u8)) | (1_u32 << (MiniButton::Bleep as u8));
            s.transport_mut().set_button_mask(mask);
        }
        ctrl.poll_once();
        assert!(!ctrl.profile.channel_muted(ChannelId::Mic));
        assert!(ctrl.bleep_pressed);

        let after_hw = ctrl.mock_recorded_commands();
        let hw_led_cmd = after_hw
            .iter()
            .rfind(|c| c.category == DcpCategory::SetButtonStates)
            .expect("SetButtonStates after Cough + Bleep");
        assert_eq!(hw_led_cmd.body[4], ButtonLedState::Colour2 as u8);
        assert_eq!(hw_led_cmd.body[22], ButtonLedState::Colour1 as u8);
        assert_eq!(hw_led_cmd.body[23], ButtonLedState::Colour2 as u8);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn set_mic_input_toggles_condenser_phantom_power_and_gain_key() {
        let tmp = std::env::temp_dir().join(format!("goxlr-daemon-mic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create tmp");

        let cfg = DaemonConfig {
            socket_path: tmp.join("goxlr.sock"),
            profile_path: tmp.join("profile.toml"),
            mock: true,
            mock_zero_pacing: true,
            poll_interval: Duration::from_millis(25),
        };
        let mut ctrl = DaemonController::new(&cfg);
        let stop = AtomicBool::new(false);

        let resp = ctrl.handle_request(
            IpcRequest::SetMicInput {
                mic_type: goxlr_mini_proto::MicType::Condenser,
                gain_db: 30,
            },
            &stop,
        );
        assert!(matches!(resp, IpcResponse::Ack { .. }));

        let cmds = ctrl.mock_recorded_commands();
        let cond_cmd = cmds
            .iter()
            .rfind(|c| c.category == DcpCategory::SetMicrophoneParameters)
            .expect("SetMicrophoneParameters for Condenser");
        assert_eq!(&cond_cmd.body[0..8], &[0, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(&cond_cmd.body[8..16], &[2, 0, 0, 0, 0, 0, 30, 0]);

        let resp2 = ctrl.handle_request(
            IpcRequest::SetMicInput {
                mic_type: goxlr_mini_proto::MicType::Dynamic,
                gain_db: 40,
            },
            &stop,
        );
        assert!(matches!(resp2, IpcResponse::Ack { .. }));

        let cmds2 = ctrl.mock_recorded_commands();
        let dyn_cmd = cmds2
            .iter()
            .rfind(|c| c.category == DcpCategory::SetMicrophoneParameters)
            .expect("SetMicrophoneParameters for Dynamic");
        assert_eq!(&dyn_cmd.body[0..8], &[0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&dyn_cmd.body[8..16], &[1, 0, 0, 0, 0, 0, 40, 0]);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
