//! Formal Kani proofs for `goxlr-mini-proto` wire invariants and soft-pickup safety.

use crate::constants::DCP_MAX_BODY_LEN;
use crate::dcp::{DcpCategory, DcpHeader, ProtoError, validate_raw_category};
use crate::firmware::{FirmwareVersion, HardwareInfo};
use crate::lighting::{MiniAnimationMode, decode_wire_animation_mode, encode_animation_mode};
use crate::mic::{
    CompressorConfig, GateConfig, MicEqConfig, MicParams, MicType, encode_mic_param_pairs_fixed,
};
use crate::mixer::{RoutingRow, encode_routing_row_lr_fixed};
use crate::soft_pickup::{FaderPickupState, PICKUP_DEADBAND};

#[kani::proof]
fn proof_dcp_header_roundtrip_and_body_bounds() {
    let command_id: u32 = kani::any();
    let body_len: u16 = kani::any();
    let command_index: u16 = kani::any();
    let status: u32 = kani::any();

    let hdr = DcpHeader {
        command_id,
        body_len,
        command_index,
        status,
    };
    let wire = hdr.encode();
    let decoded = DcpHeader::decode(&wire);

    if usize::from(body_len) > DCP_MAX_BODY_LEN {
        assert!(matches!(decoded, Err(ProtoError::BodyTooLarge(n)) if n == usize::from(body_len)));
    } else {
        assert!(matches!(decoded, Ok(h) if h == hdr));
    }
}

#[kani::proof]
fn proof_opcode_allowlist_rejects_full_and_flash() {
    let raw: u16 = kani::any();
    let res = validate_raw_category(raw);
    if matches!(raw, 0x802 | 0x80a | 0x811 | 0x814) {
        assert!(matches!(res, Err(ProtoError::FullOnlyOpcodeRejected(r)) if r == raw));
    }
    if matches!(raw, 0x004 | 0x810) {
        assert!(matches!(res, Err(ProtoError::FlashOpcodeRejected(r)) if r == raw));
    }
    if let Ok(cat) = res {
        assert_eq!(cat.as_u16(), raw);
        let _: DcpCategory = cat;
    }
}

#[kani::proof]
fn proof_routing_payload_length_invariant() {
    let major: u16 = kani::any();
    let minor: u16 = kani::any();
    let patch: u16 = kani::any();
    let build: u16 = kani::any();
    let fw = FirmwareVersion::new(major, minor, patch, build);

    let row = RoutingRow {
        headphones: kani::any(),
        broadcast_mix: kani::any(),
        line_out: kani::any(),
        chat_mic: kani::any(),
        sampler: kani::any(),
        mix2: kani::any(),
    };
    let (left, right, len) = encode_routing_row_lr_fixed(&fw, &row);
    if fw.supports_mix2_routing() {
        assert_eq!(len, 26);
        assert!(left.len() >= len);
        assert!(right.len() >= len);
    } else {
        assert_eq!(len, 22);
        assert!(left.len() >= len);
        assert!(right.len() >= len);
        assert_eq!(&left[22..26], &[0, 0, 0, 0]);
        assert_eq!(&right[22..26], &[0, 0, 0, 0]);
    }
}

#[kani::proof]
fn proof_hardware_info_24b_roundtrip() {
    let fw_major: u16 = kani::any();
    let fw_minor: u16 = kani::any();
    let fw_patch: u16 = kani::any();
    let fw_build: u16 = kani::any();
    kani::assume(fw_minor < 16);
    kani::assume(fw_patch < 256);

    let dice_major: u16 = kani::any();
    let dice_minor: u16 = kani::any();
    let dice_patch: u16 = kani::any();
    let dice_build: u16 = kani::any();
    kani::assume(dice_major < 16);
    kani::assume(dice_minor < 256);
    kani::assume(dice_patch < 4096);

    let fpga_count: u32 = kani::any();

    let fw = FirmwareVersion::new(fw_major, fw_minor, fw_patch, fw_build);
    let dice = FirmwareVersion::new(dice_major, dice_minor, dice_patch, dice_build);
    let bytes = HardwareInfo::encode_sub0_versions(fw, fpga_count, dice);
    let decoded = HardwareInfo::decode_sub0_versions(&bytes);
    assert!(
        matches!(decoded, Ok((dfw, dfpga, ddice)) if dfw == fw && dfpga == fpga_count && ddice == dice)
    );

    let raw: [u8; 24] = kani::any();
    assert!(HardwareInfo::decode_sub0_versions(&raw).is_ok());
}

#[kani::proof]
fn proof_mic_params_phantom_guard_and_alignment() {
    let mic_tag: u8 = kani::any();
    let mic_type = match mic_tag % 3 {
        0 => MicType::Dynamic,
        1 => MicType::Condenser,
        _ => MicType::Jack,
    };

    let params = MicParams {
        mic_type,
        gain_db: kani::any(),
        bleep_level: kani::any(),
        eq: MicEqConfig {
            hz_90_db: kani::any(),
            hz_250_db: kani::any(),
            hz_500_db: kani::any(),
            khz_1_db: kani::any(),
            khz_3_db: kani::any(),
            khz_8_db: kani::any(),
        },
        gate: GateConfig {
            threshold_db: kani::any(),
            attenuation_pct: kani::any(),
            attack_ms: kani::any(),
            release_ms: kani::any(),
        },
        comp: CompressorConfig {
            threshold_db: kani::any(),
            ratio: kani::any(),
            attack_ms: kani::any(),
            release_ms: kani::any(),
            makeup_db: kani::any(),
        },
    };

    let buf = encode_mic_param_pairs_fixed(&params);
    let phantom_key = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    assert_eq!(phantom_key, 0x0000_0000);
    if matches!(mic_type, MicType::Condenser) {
        assert_eq!(&buf[4..8], &[1, 0, 0, 0]);
    } else {
        assert_eq!(&buf[4..8], &[0, 0, 0, 0]);
    }

    let gain_key = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
    let expected_gain_key = match mic_type {
        MicType::Dynamic => 0x0001,
        MicType::Condenser => 0x0002,
        MicType::Jack => 0x0003,
    };
    assert_eq!(gain_key, expected_gain_key);
    assert_eq!(buf[12], 0);
    assert_eq!(buf[13], 0);
    let encoded_gain = u16::from_le_bytes([buf[14], buf[15]]);
    assert!(encoded_gain <= 72);
}

#[kani::proof]
fn proof_animation_rejects_ripple_and_clamps_mods() {
    let wire_mode: u8 = kani::any();
    let decoded = decode_wire_animation_mode(wire_mode);
    if wire_mode >= 5 {
        assert_eq!(decoded, Err(ProtoError::RippleAnimationUnsupported));
    }

    let mode = match wire_mode % 5 {
        0 => MiniAnimationMode::None,
        1 => MiniAnimationMode::RetroRainbow,
        2 => MiniAnimationMode::RainbowDark,
        3 => MiniAnimationMode::RainbowBright,
        _ => MiniAnimationMode::Simple,
    };
    let m1: u8 = kani::any();
    let m2: u8 = kani::any();
    let waterfall: bool = kani::any();
    let out = encode_animation_mode(mode, m1, m2, waterfall);
    assert!(out[1] <= 4);
    assert!(out[2] <= 100);
    assert!(out[3] <= 100);
}

#[kani::proof]
fn proof_soft_pickup_no_sudden_jump_before_crossing() {
    let target: u8 = kani::any();
    kani::assume(target > 20 && target < 235);
    let mut state = FaderPickupState::new(target, false);

    // Move physical pot strictly below deadband twice without crossing target.
    let hw1: u8 = kani::any();
    let hw2: u8 = kani::any();
    kani::assume(hw1 < target - PICKUP_DEADBAND);
    kani::assume(hw2 < target - PICKUP_DEADBAND);

    assert_eq!(state.on_hardware_sample(hw1), None);
    assert!(!state.latched);
    assert_eq!(state.on_hardware_sample(hw2), None);
    assert!(!state.latched);
    assert_eq!(state.target, target);
}
