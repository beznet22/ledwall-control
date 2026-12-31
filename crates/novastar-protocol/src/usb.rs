//! CMS130 USB bulk transport (ARCH §11.2): VID 0x0483 / PID 0x5720,
//! vendor interface (class FF, alt 0), bulk OUT 0x01 / IN 0x81 preferred,
//! FF/06/50 (SCSI subclass, bulk-only protocol) pair preferred per
//! NovaLCT's UsbController.FindOurIntfNum. Every frame is preceded by
//! the 31-byte `USBC` command block (SEND_PACKET 0xA2, 1 packet), and
//! exact-multiple frames are terminated with a zero-length packet —
//! mirroring NovaLCT's UsbCmdMaker/UsbController.Write.
//!
//! OPENING THIS TRANSPORT CLAIMS THE USB INTERFACE (exclusive — NovaLCT
//! must be closed). Nothing here opens a device until `open_first()` is
//! called explicitly by supervised session code.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nusb::transfer::{Bulk, In, Out, TransferError};
use nusb::{Device, Endpoint, Interface, MaybeFuture};
use protokit::{Error, Result};

use crate::session::Transport;

pub const VENDOR_ID: u16 = 0x0483;
pub const PRODUCT_ID: u16 = 0x5720;
const SCSI_SUBCLASS: u8 = 0x06;
const BULK_ONLY_PROTOCOL: u8 = 0x50;
const COMMAND_BYTES: usize = 31;
const SEND_PACKET: u8 = 0xA2;
const OUT_TIMEOUT: Duration = Duration::from_secs(1);
const RECV_REQUEST: usize = 4096;

fn io_err(e: nusb::Error) -> Error {
    Error::Io(std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))
}
fn transfer_err(e: TransferError) -> Error {
    Error::Protocol(format!("novastar usb transfer: {e:?}"))
}

fn command_block(frame_len: usize) -> Vec<u8> {
    let mut data = vec![0u8; COMMAND_BYTES];
    data[0..4].copy_from_slice(b"USBC");
    let nonce = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0))
        ^ (std::process::id() << 16);
    data[4..8].copy_from_slice(&(nonce & 0x7FFF_FFFF).to_le_bytes());
    data[8..12].copy_from_slice(&(frame_len as u32).to_le_bytes());
    data[14] = 16;
    data[15] = SEND_PACKET;
    data[22] = 1;
    data
}

pub struct UsbTransport {
    _device: Device,
    _interface: Interface,
    ep_out: Endpoint<Bulk, Out>,
    ep_in: Endpoint<Bulk, In>,
    out_max_packet: usize,
}

/// (interface_number, in_addr, out_addr, is_standard_ff0650)
fn select_interface(device: &Device) -> Option<(u8, u8, u8, bool)> {
    let mut fallback: Option<(u8, u8, u8, bool)> = None;
    for config in device.configurations() {
        for group in config.interfaces() {
            // first_alt_setting is guaranteed present; check all alts.
            for alt in group.alt_settings() {
                if alt.class() != 0xFF || alt.alternate_setting() != 0 {
                    continue;
                }
                let standard = alt.subclass() == SCSI_SUBCLASS && alt.protocol() == BULK_ONLY_PROTOCOL;
                let mut input: Option<u8> = None;
                let mut output: Option<u8> = None;
                for ep in alt.endpoints() {
                    if ep.transfer_type() != nusb::descriptors::TransferType::Bulk || ep.max_packet_size() == 0 {
                        continue;
                    }
                    let addr = ep.address();
                    if addr & 0x80 != 0 {
                        if standard || addr == 0x81 {
                            input = Some(addr);
                        }
                    } else if standard || addr == 0x01 {
                        output = Some(addr);
                    }
                }
                if let (Some(i), Some(o)) = (input, output) {
                    let found = (alt.interface_number(), i, o, standard);
                    if standard {
                        return Some(found);
                    }
                    fallback = fallback.or(Some(found));
                }
            }
        }
    }
    fallback
}

/// Open the first NovaStar USB device and claim its control interface.
/// Caller is responsible for the supervised/hardware gates (NovaLCT
/// closed, non-service window).
pub fn open_first() -> Result<UsbTransport> {
    let mut devices = nusb::list_devices().wait().map_err(io_err)?;
    let info = devices
        .find(|d| d.vendor_id() == VENDOR_ID && d.product_id() == PRODUCT_ID)
        .ok_or_else(|| Error::NotFound("no NovaStar USB device (0483:5720) found".into()))?;
    let device = info.open().wait().map_err(io_err)?;
    let (interface_number, in_addr, out_addr, _standard) = select_interface(&device)
        .ok_or_else(|| Error::NotFound("no vendor bulk interface on NovaStar device".into()))?;
    let interface = device.claim_interface(interface_number).wait().map_err(io_err)?;
    let ep_out = interface.endpoint::<Bulk, Out>(out_addr).map_err(io_err)?;
    let ep_in = interface.endpoint::<Bulk, In>(in_addr).map_err(io_err)?;
    let out_max_packet = ep_out.max_packet_size();
    Ok(UsbTransport { _device: device, _interface: interface, ep_out, ep_in, out_max_packet })
}

impl Transport for UsbTransport {
    fn send_frame(&mut self, frame: &[u8]) -> Result<()> {
        let cmd = command_block(frame.len());
        let completion = self.ep_out.transfer_blocking(cmd.into(), OUT_TIMEOUT);
        completion.status.map_err(transfer_err)?;
        let completion = self.ep_out.transfer_blocking(frame.to_vec().into(), OUT_TIMEOUT);
        completion.status.map_err(transfer_err)?;
        if frame.len() % self.out_max_packet.max(1) == 0 {
            let completion = self.ep_out.transfer_blocking(Vec::<u8>::new().into(), OUT_TIMEOUT);
            completion.status.map_err(transfer_err)?;
        }
        Ok(())
    }

    fn recv_chunk(&mut self) -> Result<Vec<u8>> {
        if self.ep_in.pending() == 0 {
            let max_packet = self.ep_in.max_packet_size().max(1);
            let requested = ((RECV_REQUEST + max_packet - 1) / max_packet) * max_packet;
            self.ep_in.submit(nusb::transfer::Buffer::new(requested));
        }
        match self.ep_in.wait_next_complete(Duration::ZERO) {
            Some(completion) => {
                completion.status.map_err(transfer_err)?;
                Ok(completion.buffer[..completion.actual_len].to_vec())
            }
            None => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_block_shape() {
        let b = command_block(20);
        assert_eq!(b.len(), 31);
        assert_eq!(&b[0..4], b"USBC");
        assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()), 20);
        assert_eq!(b[14], 16);
        assert_eq!(b[15], SEND_PACKET);
        assert_eq!(b[22], 1);
    }

    #[test]
    fn ids_match_oracle() {
        assert_eq!((VENDOR_ID, PRODUCT_ID), (0x0483, 0x5720));
    }
}
