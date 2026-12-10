//! Line-delimited JSON Unix domain socket IPC shared across daemon, CLI, and GPUI GUI.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::firmware::HardwareInfo;
use crate::mic::{CompressorConfig, GateConfig, MicEqBand, MicType};
use crate::mixer::{ChannelId, FaderId, InputDevice, OutputDevice, Submix};
use crate::profile::MiniProfile;
use crate::soft_pickup::{PickupStatus, SyncMode};

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("IPC socket I/O error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("IPC JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Connection & mode banner for CLI and GPUI status bars.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionState {
    Disconnected,
    MockConnected,
    UsbConnected,
}

/// Snapshot of one physical fader strip exposed over IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaderStatusSnapshot {
    pub fader: FaderId,
    pub channel: ChannelId,
    pub target_volume: u8,
    pub muted: bool,
    pub pickup: PickupStatus,
}

/// Complete daemon status snapshot returned by `IpcRequest::GetStatus`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub connection: ConnectionState,
    pub hardware: HardwareInfo,
    pub profile: MiniProfile,
    pub faders: [FaderStatusSnapshot; 4],
    pub mic_level_raw: u16,
    pub profile_path: PathBuf,
    pub command_count: u64,
    pub last_error: Option<String>,
}

/// Requests sent from `goxlrctl` or `goxlr-mini-ui` to `goxlr-minid`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IpcRequest {
    GetStatus,
    SetFaderChannel {
        fader: FaderId,
        channel: ChannelId,
    },
    SetVolume {
        channel: ChannelId,
        volume: u8,
    },
    SetMute {
        channel: ChannelId,
        muted: bool,
    },
    SetRoute {
        input: InputDevice,
        output: OutputDevice,
        enabled: bool,
    },
    SetSubmix {
        channel: ChannelId,
        mix: Submix,
    },
    SetMonitoredMix {
        mix: Submix,
    },
    SetMicEq {
        band: MicEqBand,
        gain_db: i8,
    },
    SetMicInput {
        mic_type: MicType,
        gain_db: u8,
    },
    SetGate(GateConfig),
    SetCompressor(CompressorConfig),
    ApplyProfile {
        path: Option<PathBuf>,
        mode: SyncMode,
    },
    SaveProfile {
        path: Option<PathBuf>,
    },
    SimulateHardwarePot {
        fader: FaderId,
        position: u8,
    },
    Shutdown,
}

/// Replies returned from `goxlr-minid`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IpcResponse {
    Status(Box<DaemonStatus>),
    Ack { command_count: u64 },
    Error(String),
}

/// Resolves standard `$XDG_RUNTIME_DIR/goxlr-mini.sock` path.
#[must_use]
pub fn default_socket_path() -> PathBuf {
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR")
        && !rt.is_empty()
    {
        return PathBuf::from(rt).join("goxlr-mini.sock");
    }
    PathBuf::from("/tmp/goxlr-mini.sock")
}

/// Sends a synchronous line-delimited JSON request over Unix socket and parses the reply.
pub fn send_ipc_request(socket_path: &Path, req: &IpcRequest) -> Result<IpcResponse, IpcError> {
    let mut stream = UnixStream::connect(socket_path).map_err(|source| IpcError::Io {
        path: socket_path.to_path_buf(),
        source,
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    let mut line = serde_json::to_string(req)?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|source| IpcError::Io {
            path: socket_path.to_path_buf(),
            source,
        })?;
    stream.flush().map_err(|source| IpcError::Io {
        path: socket_path.to_path_buf(),
        source,
    })?;

    let mut reader = BufReader::new(stream);
    let mut reply_line = String::new();
    reader
        .read_line(&mut reply_line)
        .map_err(|source| IpcError::Io {
            path: socket_path.to_path_buf(),
            source,
        })?;

    Ok(serde_json::from_str(&reply_line)?)
}
