//! Wire protocol constants for TC-Helicon GoXLR Mini (`1220:8fe4`).

/// USB Vendor ID for TC-Helicon GoXLR devices.
pub const GOXLR_MINI_VID: u16 = 0x1220;

/// USB Product ID strictly for GoXLR Mini (Full is `0x8fe0`, excluded).
pub const GOXLR_MINI_PID: u16 = 0x8fe4;

/// Cold-boot activation magic word 0 (`[0..4]` LE in 24-byte `bRequest=0` reply).
pub const COLD_BOOT_MAGIC_0: u32 = 0x0406_1973;

/// Cold-boot activation magic word 1 (`[4..8]` LE in 24-byte `bRequest=0` reply).
pub const COLD_BOOT_MAGIC_1: u32 = 0x1810_1966;

/// UAC Class OUT request (`SET_CUR`) activating 48 kHz audio clocks during cold boot.
pub const UAC_SET_CUR_REQUEST: u8 = 0x01;
pub const UAC_SET_CUR_VALUE: u16 = 0x0100;
pub const UAC_SET_CUR_INDEX: u16 = 0x2900;
pub const UAC_SET_CUR_48KHZ: [u8; 4] = [0x80, 0xbb, 0x00, 0x00];

/// USB Vendor control request numbers on Endpoint 0.
pub const DCP_REQ_COLD_BOOT_MAGIC: u8 = 0x00;
pub const DCP_REQ_RESET_COMMAND_INDEX: u8 = 0x01;
pub const DCP_REQ_SEND: u8 = 0x02;
pub const DCP_REQ_RECV: u8 = 0x03;

/// DCP framing lengths (bytes).
pub const DCP_HEADER_LEN: usize = 16;
pub const DCP_MAX_BODY_LEN: usize = 1024;
pub const DCP_MAX_FRAME_LEN: usize = DCP_HEADER_LEN + DCP_MAX_BODY_LEN;

/// Mini requires slower turnaround pacing than Full (~10 ms vs 3 ms).
pub const MINI_COMMAND_PACING_MS: u64 = 10;

/// Maximum USB `Pipe` stall retries per transaction before reporting failure.
pub const MAX_PIPE_RETRIES: u8 = 20;
