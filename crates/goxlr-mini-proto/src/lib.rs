//! Clean-room GoXLR Mini (`1220:8fe4`) wire protocol, domain types, soft-pickup
//! fader state machine, TOML profiles, and Unix-socket IPC definitions.

pub mod constants;
pub mod dcp;
pub mod firmware;
pub mod ipc;
pub mod lighting;
pub mod mic;
pub mod mixer;
pub mod profile;
pub mod soft_pickup;

#[cfg(kani)]
mod kani_proofs;

pub use constants::{
    COLD_BOOT_MAGIC_0, COLD_BOOT_MAGIC_1, DCP_HEADER_LEN, DCP_MAX_BODY_LEN, DCP_MAX_FRAME_LEN,
    GOXLR_MINI_PID, GOXLR_MINI_VID, MAX_PIPE_RETRIES, MINI_COMMAND_PACING_MS, UAC_SET_CUR_48KHZ,
};
pub use dcp::{
    DcpCategory, DcpHeader, DcpResponse, ProtoError, decode_response, encode_command_id,
    encode_request, validate_cold_boot_activation, validate_raw_category,
};
pub use firmware::{FirmwareVersion, HardwareInfo};
pub use ipc::{
    DaemonStatus, FaderStatusSnapshot, IpcError, IpcRequest, IpcResponse, default_socket_path,
    send_ipc_request,
};
pub use lighting::{
    ButtonLedState, MiniAnimationMode, MiniColourScheme, build_mini_button_states,
    decode_wire_animation_mode, encode_animation_mode, encode_colour_map,
};
pub use mic::{
    CompressorConfig, GateConfig, MicEqBand, MicEqConfig, MicParams, MicType,
    encode_mic_param_pairs, encode_mic_param_pairs_fixed,
};
pub use mixer::{
    ChannelId, FaderId, HardwareInputState, InputDevice, MiniButton, OutputDevice, RoutingMatrix,
    RoutingRow, Submix, decode_button_states, encode_button_states, encode_channel_mute,
    encode_channel_volume, encode_monitored_mix, encode_routing_row, encode_routing_row_lr,
    encode_routing_row_lr_fixed, encode_submix_assignments,
};
pub use profile::{
    MiniProfile, default_presets_dir, default_profile_path, list_preset_names, resolve_preset_path,
};
pub use soft_pickup::{FaderPickupState, PICKUP_DEADBAND, PickupStatus, SyncMode};
