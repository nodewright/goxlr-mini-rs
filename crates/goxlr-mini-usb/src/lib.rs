//! Pure-Rust USB and DCP session layer for TC-Helicon GoXLR Mini (`1220:8fe4`).

pub mod mock;
pub mod session;
pub mod transport;

pub use mock::{CapturedDcpCommand, MockConfig, MockUsbTransport};
pub use session::DcpSession;
pub use transport::{
    ControlRecipient, ControlSetup, ControlType, NusbTransport, UsbError, UsbTransport,
};
