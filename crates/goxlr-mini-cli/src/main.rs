//! CLI client (`goxlrctl`) communicating with `goxlr-minid` over Unix domain sockets.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use goxlr_mini_proto::{
    ChannelId, FaderId, InputDevice, IpcRequest, IpcResponse, MicEqBand, MicType, OutputDevice,
    PickupStatus, Submix, SyncMode, default_presets_dir, default_socket_path, list_preset_names,
    resolve_preset_path, send_ipc_request,
};

#[derive(Parser, Debug)]
#[command(
    name = "goxlrctl",
    about = "CLI control surface for GoXLR Mini (1220:8fe4)"
)]
struct Cli {
    #[arg(long, help = "Override goxlr-minid Unix socket path")]
    socket: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FaderArg {
    A,
    B,
    C,
    D,
}

impl From<FaderArg> for FaderId {
    fn from(v: FaderArg) -> Self {
        match v {
            FaderArg::A => Self::A,
            FaderArg::B => Self::B,
            FaderArg::C => Self::C,
            FaderArg::D => Self::D,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ChannelArg {
    Mic,
    LineIn,
    Console,
    System,
    Game,
    Chat,
    Sample,
    Music,
    Headphones,
    MicMonitor,
    LineOut,
}

impl From<ChannelArg> for ChannelId {
    fn from(v: ChannelArg) -> Self {
        match v {
            ChannelArg::Mic => Self::Mic,
            ChannelArg::LineIn => Self::LineIn,
            ChannelArg::Console => Self::Console,
            ChannelArg::System => Self::System,
            ChannelArg::Game => Self::Game,
            ChannelArg::Chat => Self::Chat,
            ChannelArg::Sample => Self::Sample,
            ChannelArg::Music => Self::Music,
            ChannelArg::Headphones => Self::Headphones,
            ChannelArg::MicMonitor => Self::MicMonitor,
            ChannelArg::LineOut => Self::LineOut,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum InputArg {
    Mic,
    Music,
    Game,
    Chat,
    Console,
    LineIn,
    System,
    Samples,
}

impl From<InputArg> for InputDevice {
    fn from(v: InputArg) -> Self {
        match v {
            InputArg::Mic => Self::Microphone,
            InputArg::Music => Self::Music,
            InputArg::Game => Self::Game,
            InputArg::Chat => Self::Chat,
            InputArg::Console => Self::Console,
            InputArg::LineIn => Self::LineIn,
            InputArg::System => Self::System,
            InputArg::Samples => Self::Samples,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OutputArg {
    Headphones,
    BroadcastMix,
    LineOut,
    ChatMic,
    Sampler,
    Mix2,
}

impl From<OutputArg> for OutputDevice {
    fn from(v: OutputArg) -> Self {
        match v {
            OutputArg::Headphones => Self::Headphones,
            OutputArg::BroadcastMix => Self::BroadcastMix,
            OutputArg::LineOut => Self::LineOut,
            OutputArg::ChatMic => Self::ChatMic,
            OutputArg::Sampler => Self::Sampler,
            OutputArg::Mix2 => Self::Mix2,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum SubmixArg {
    A,
    B,
}

impl From<SubmixArg> for Submix {
    fn from(v: SubmixArg) -> Self {
        match v {
            SubmixArg::A => Self::MixA,
            SubmixArg::B => Self::MixB,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum EqBandArg {
    Hz90,
    Hz250,
    Hz500,
    Khz1,
    Khz3,
    Khz8,
}

impl From<EqBandArg> for MicEqBand {
    fn from(v: EqBandArg) -> Self {
        match v {
            EqBandArg::Hz90 => Self::Hz90,
            EqBandArg::Hz250 => Self::Hz250,
            EqBandArg::Hz500 => Self::Hz500,
            EqBandArg::Khz1 => Self::Khz1,
            EqBandArg::Khz3 => Self::Khz3,
            EqBandArg::Khz8 => Self::Khz8,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum MicTypeArg {
    Dynamic,
    Condenser,
    Jack,
}

impl From<MicTypeArg> for MicType {
    fn from(v: MicTypeArg) -> Self {
        match v {
            MicTypeArg::Dynamic => Self::Dynamic,
            MicTypeArg::Condenser => Self::Condenser,
            MicTypeArg::Jack => Self::Jack,
        }
    }
}

#[derive(Subcommand, Debug)]
enum PresetAction {
    List,
    Apply {
        name: String,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand, Debug)]
enum Command {
    Status {
        #[arg(long)]
        json: bool,
    },
    Apply {
        #[arg(long)]
        force: bool,
        path: Option<PathBuf>,
    },
    Save {
        path: Option<PathBuf>,
    },
    Fader {
        fader: FaderArg,
        channel: ChannelArg,
    },
    Volume {
        channel: ChannelArg,
        volume: u8,
    },
    Mute {
        channel: ChannelArg,
        #[arg(action = clap::ArgAction::Set)]
        muted: bool,
    },
    Route {
        input: InputArg,
        output: OutputArg,
        #[arg(action = clap::ArgAction::Set)]
        enabled: bool,
    },
    Submix {
        channel: ChannelArg,
        mix: SubmixArg,
    },
    Monitor {
        mix: SubmixArg,
    },
    Eq {
        band: EqBandArg,
        gain_db: i8,
    },
    Mic {
        mic_type: MicTypeArg,
        gain_db: u8,
    },
    Preset {
        #[command(subcommand)]
        action: PresetAction,
    },
    Shutdown,
}

fn main() {
    let cli = Cli::parse();
    let sock = cli.socket.unwrap_or_else(default_socket_path);
    let json_mode = matches!(cli.command, Command::Status { json: true });

    let req = match cli.command {
        Command::Status { .. } => IpcRequest::GetStatus,
        Command::Apply { force, path } => IpcRequest::ApplyProfile {
            path,
            mode: if force {
                SyncMode::ForceApply
            } else {
                SyncMode::SoftPickup
            },
        },
        Command::Save { path } => IpcRequest::SaveProfile { path },
        Command::Fader { fader, channel } => IpcRequest::SetFaderChannel {
            fader: fader.into(),
            channel: channel.into(),
        },
        Command::Volume { channel, volume } => IpcRequest::SetVolume {
            channel: channel.into(),
            volume,
        },
        Command::Mute { channel, muted } => IpcRequest::SetMute {
            channel: channel.into(),
            muted,
        },
        Command::Route {
            input,
            output,
            enabled,
        } => IpcRequest::SetRoute {
            input: input.into(),
            output: output.into(),
            enabled,
        },
        Command::Submix { channel, mix } => IpcRequest::SetSubmix {
            channel: channel.into(),
            mix: mix.into(),
        },
        Command::Monitor { mix } => IpcRequest::SetMonitoredMix { mix: mix.into() },
        Command::Eq { band, gain_db } => IpcRequest::SetMicEq {
            band: band.into(),
            gain_db,
        },
        Command::Mic { mic_type, gain_db } => IpcRequest::SetMicInput {
            mic_type: mic_type.into(),
            gain_db,
        },
        Command::Preset {
            action: PresetAction::List,
        } => {
            for name in list_preset_names(&default_presets_dir()) {
                println!("{name}");
            }
            return;
        }
        Command::Preset {
            action: PresetAction::Apply { name, force },
        } => IpcRequest::ApplyProfile {
            path: Some(resolve_preset_path(&name)),
            mode: if force {
                SyncMode::ForceApply
            } else {
                SyncMode::SoftPickup
            },
        },
        Command::Shutdown => IpcRequest::Shutdown,
    };

    let resp = match send_ipc_request(&sock, &req) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(1);
        }
    };

    match resp {
        IpcResponse::Status(st) => {
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&st).unwrap_or_else(|_| String::from("{}"))
                );
            } else {
                println!(
                    "GoXLR Mini [{:?}] FW {} Serial {}",
                    st.connection, st.hardware.firmware, st.hardware.serial_number
                );
                if let Some(ref err) = st.last_error {
                    println!("Last error: {err}");
                }
                println!(
                    "Mic: {:?} (+48V={}) gain={} dB",
                    st.profile.mic.mic_type,
                    st.profile.mic.mic_type.has_phantom_power(),
                    st.profile.mic.gain_db
                );
                println!("Monitored Mix: {:?}", st.profile.monitored_mix);
                for f in &st.faders {
                    let pickup = match f.pickup {
                        PickupStatus::Latched => String::from("Latched"),
                        PickupStatus::WaitingMoveUp { hardware, target } => {
                            format!("Pickup ↑ ({hardware} -> {target})")
                        }
                        PickupStatus::WaitingMoveDown { hardware, target } => {
                            format!("Pickup ↓ ({hardware} -> {target})")
                        }
                    };
                    println!(
                        "  {:?}: {:?} vol={} muted={} [{}]",
                        f.fader, f.channel, f.target_volume, f.muted, pickup
                    );
                }
            }
        }
        IpcResponse::Ack { command_count } => {
            println!("ok (commands={command_count})");
        }
        IpcResponse::Error(msg) => {
            eprintln!("daemon error: {msg}");
            std::process::exit(1);
        }
    }
}
