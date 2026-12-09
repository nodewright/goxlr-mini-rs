//! `UsbTransport` abstraction and pure-Rust `nusb` Linux `usbfs` implementation.

use std::time::Duration;

use goxlr_mini_proto::constants::{
    DCP_REQ_COLD_BOOT_MAGIC, GOXLR_MINI_PID, GOXLR_MINI_VID, UAC_SET_CUR_48KHZ, UAC_SET_CUR_INDEX,
    UAC_SET_CUR_REQUEST, UAC_SET_CUR_VALUE,
};
use goxlr_mini_proto::{ProtoError, validate_cold_boot_activation};
use nusb::transfer::{
    ControlIn, ControlOut, ControlType as NusbControlType, Recipient as NusbRecipient,
    TransferError,
};
use nusb::{Device, MaybeFuture};
use thiserror::Error;

/// USB control transfer type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlType {
    Standard,
    Class,
    Vendor,
}

/// USB control transfer recipient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlRecipient {
    Device,
    Interface,
}

#[derive(Debug, Error)]
pub enum UsbError {
    #[error("GoXLR Mini (1220:8fe4) not attached")]
    DeviceNotFound,
    #[error("USB pipe stall")]
    PipeStall,
    #[error("USB timeout or cancelled transfer")]
    Timeout,
    #[error("USB device disconnected")]
    Disconnected,
    #[error("USB transport error: {0}")]
    Transport(String),
    #[error("protocol validation error: {0}")]
    Protocol(#[from] ProtoError),
}

/// USB control transfer SETUP header fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlSetup {
    pub control_type: ControlType,
    pub recipient: ControlRecipient,
    pub request: u8,
    pub value: u16,
    pub index: u16,
}

/// Injectable USB Endpoint 0 control + cold-boot transport boundary.
///
/// Steady-state `control_out` and `control_in` transfers run directly against the
/// open USB device on Linux WITHOUT claiming Interface `0` so `snd-usb-audio` /
/// PipeWire audio streams remain uninterrupted. Only `cold_boot_activate_and_reset`
/// temporarily detaches/claims Interface `0` when the device stalls on initial boot.
pub trait UsbTransport: Send {
    fn control_out(
        &mut self,
        setup: ControlSetup,
        data: &[u8],
        timeout: Duration,
    ) -> Result<(), UsbError>;

    fn control_in(
        &mut self,
        setup: ControlSetup,
        length: u16,
        timeout: Duration,
    ) -> Result<Vec<u8>, UsbError>;

    fn cold_boot_activate_and_reset(&mut self) -> Result<(), UsbError>;
}

/// Pure-Rust `nusb` transport targeting `VID 0x1220`, `PID 0x8fe4`.
pub struct NusbTransport {
    device: Option<Device>,
    serial: Option<String>,
}

impl NusbTransport {
    /// Opens the first attached TC-Helicon GoXLR Mini (`1220:8fe4`).
    pub fn open_first() -> Result<Self, UsbError> {
        let (device, serial) = open_goxlr_mini_handle(None)?;
        Ok(Self {
            device: Some(device),
            serial,
        })
    }

    fn device(&self) -> Result<&Device, UsbError> {
        self.device.as_ref().ok_or(UsbError::Disconnected)
    }

    fn reopen(&mut self) -> Result<(), UsbError> {
        let mut last_err = UsbError::DeviceNotFound;
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(150));
            match open_goxlr_mini_handle(self.serial.as_deref()) {
                Ok((dev, serial)) => {
                    self.device = Some(dev);
                    if serial.is_some() {
                        self.serial = serial;
                    }
                    return Ok(());
                }
                Err(err) => last_err = err,
            }
        }
        Err(last_err)
    }
}

fn open_goxlr_mini_handle(
    expected_serial: Option<&str>,
) -> Result<(Device, Option<String>), UsbError> {
    let devices = nusb::list_devices()
        .wait()
        .map_err(|e| UsbError::Transport(e.to_string()))?;

    let mut matched = None;
    for info in devices {
        if info.vendor_id() == GOXLR_MINI_VID && info.product_id() == GOXLR_MINI_PID {
            if let Some(want) = expected_serial
                && info.serial_number() != Some(want)
            {
                continue;
            }
            matched = Some(info);
            break;
        }
    }

    let info = matched.ok_or(UsbError::DeviceNotFound)?;
    let serial = info.serial_number().map(ToOwned::to_owned);
    let device = info
        .open()
        .wait()
        .map_err(|e| UsbError::Transport(e.to_string()))?;
    Ok((device, serial))
}

fn map_control_type(t: ControlType) -> NusbControlType {
    match t {
        ControlType::Standard => NusbControlType::Standard,
        ControlType::Class => NusbControlType::Class,
        ControlType::Vendor => NusbControlType::Vendor,
    }
}

fn map_recipient(r: ControlRecipient) -> NusbRecipient {
    match r {
        ControlRecipient::Device => NusbRecipient::Device,
        ControlRecipient::Interface => NusbRecipient::Interface,
    }
}

fn map_transfer_err(err: TransferError) -> UsbError {
    match err {
        TransferError::Stall => UsbError::PipeStall,
        TransferError::Cancelled => UsbError::Timeout,
        TransferError::Disconnected => UsbError::Disconnected,
        other => UsbError::Transport(other.to_string()),
    }
}

impl UsbTransport for NusbTransport {
    fn control_out(
        &mut self,
        setup: ControlSetup,
        data: &[u8],
        timeout: Duration,
    ) -> Result<(), UsbError> {
        self.device()?
            .control_out(
                ControlOut {
                    control_type: map_control_type(setup.control_type),
                    recipient: map_recipient(setup.recipient),
                    request: setup.request,
                    value: setup.value,
                    index: setup.index,
                    data,
                },
                timeout,
            )
            .wait()
            .map_err(map_transfer_err)
    }

    fn control_in(
        &mut self,
        setup: ControlSetup,
        length: u16,
        timeout: Duration,
    ) -> Result<Vec<u8>, UsbError> {
        self.device()?
            .control_in(
                ControlIn {
                    control_type: map_control_type(setup.control_type),
                    recipient: map_recipient(setup.recipient),
                    request: setup.request,
                    value: setup.value,
                    index: setup.index,
                    length,
                },
                timeout,
            )
            .wait()
            .map_err(map_transfer_err)
    }

    fn cold_boot_activate_and_reset(&mut self) -> Result<(), UsbError> {
        let device = self.device.take().ok_or(UsbError::Disconnected)?;
        let timeout = Duration::from_millis(500);

        let iface = device
            .detach_and_claim_interface(0)
            .wait()
            .map_err(|e| UsbError::Transport(e.to_string()))?;

        // 1. Vendor activation (bRequest = 0, len = 24) + strict magic check.
        let reply = iface
            .control_in(
                ControlIn {
                    control_type: NusbControlType::Vendor,
                    recipient: NusbRecipient::Interface,
                    request: DCP_REQ_COLD_BOOT_MAGIC,
                    value: 0,
                    index: 0,
                    length: 24,
                },
                timeout,
            )
            .wait()
            .map_err(map_transfer_err)?;
        validate_cold_boot_activation(&reply)?;

        // 2. UAC SET_CUR 48000 Hz clock activation.
        iface
            .control_out(
                ControlOut {
                    control_type: NusbControlType::Class,
                    recipient: NusbRecipient::Interface,
                    request: UAC_SET_CUR_REQUEST,
                    value: UAC_SET_CUR_VALUE,
                    index: UAC_SET_CUR_INDEX,
                    data: &UAC_SET_CUR_48KHZ,
                },
                timeout,
            )
            .wait()
            .map_err(map_transfer_err)?;

        // 3. Release Interface 0 and trigger USB device reset so snd-usb-audio binds cleanly.
        iface
            .release()
            .wait()
            .map_err(|e| UsbError::Transport(e.to_string()))?;
        device
            .reset()
            .wait()
            .map_err(|e| UsbError::Transport(e.to_string()))?;
        drop(device);

        self.reopen()
    }
}
