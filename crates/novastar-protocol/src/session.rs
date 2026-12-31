//! Control-link session over a byte transport (ARCH §11.2).
//!
//! The transport is a framed byte pipe: `send_frame` writes one encoded
//! packet, `recv_chunk` returns the next received bytes (empty = nothing
//! arrived on this poll). USB bulk and serial backends both fit this
//! shape; the Phase 0 supervised hardware pass supplies the real one.
//! Request/response matching mirrors the oracle: serno is a wrapping
//! counter starting at 1, responses are matched by serno, non-zero ack
//! codes are errors, and register reads/writes chunk at 256 bytes.

use std::collections::VecDeque;

use protokit::{Error, Result};

use crate::frame::{Decoder, DeviceType, Packet};

/// Byte transport for one NovaStar control link.
pub trait Transport {
    fn send_frame(&mut self, bytes: &[u8]) -> Result<()>;
    /// Next received chunk; empty vec means "nothing yet" (poll tick).
    fn recv_chunk(&mut self) -> Result<Vec<u8>>;
}

/// Max payload bytes per wire request (oracle `makeChunks` default).
pub const CHUNK_SIZE: usize = 256;

pub struct Session<T: Transport> {
    transport: T,
    decoder: Decoder,
    pending: VecDeque<Packet>,
    next_serno: u8,
    /// Empty polls tolerated while waiting for a response.
    pub max_empty_polls: usize,
}

impl<T: Transport> Session<T> {
    pub fn new(transport: T) -> Self {
        Self { transport, decoder: Decoder::new(), pending: VecDeque::new(), next_serno: 0, max_empty_polls: 100 }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }
    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    fn alloc_serno(&mut self) -> u8 {
        self.next_serno = self.next_serno.wrapping_add(1);
        self.next_serno
    }

    /// Send one packet and wait for its response (matched by serno).
    pub fn transact(&mut self, mut pkt: Packet) -> Result<Packet> {
        pkt.serno = self.alloc_serno();
        let serno = pkt.serno;
        let bytes = pkt.encode();
        self.transport.send_frame(&bytes)?;
        self.wait_response(serno)
    }

    fn wait_response(&mut self, serno: u8) -> Result<Packet> {
        let mut empty_polls = 0usize;
        loop {
            if let Some(pos) = self.pending.iter().position(|p| p.serno == serno) {
                let pkt = self.pending.remove(pos).expect("position checked");
                if pkt.ack != 0 {
                    return Err(Error::Protocol(format!(
                        "novastar response error ack={} for serno {}",
                        pkt.ack, serno
                    )));
                }
                return Ok(pkt);
            }
            let chunk = self.transport.recv_chunk()?;
            if chunk.is_empty() {
                empty_polls += 1;
                if empty_polls > self.max_empty_polls {
                    return Err(Error::Protocol(format!("timeout waiting for novastar response serno {serno}")));
                }
                continue;
            }
            empty_polls = 0;
            for pkt in self.decoder.push(&chunk) {
                self.pending.push_back(pkt);
            }
        }
    }

    /// Read `len` register bytes, chunked at 256.
    pub fn read_register(
        &mut self,
        device_type: DeviceType,
        port: u8,
        rcv_index: u16,
        address: u32,
        len: u16,
    ) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len as usize);
        let mut offset: u32 = 0;
        let mut remaining = len as usize;
        while remaining > 0 {
            let chunk = remaining.min(CHUNK_SIZE) as u16;
            let req = Packet::read_request(0, device_type, port, rcv_index, address + offset, chunk);
            let resp = self.transact(req)?;
            if resp.data.len() != chunk as usize {
                return Err(Error::Protocol(format!(
                    "short read response: {} of {} bytes at 0x{:X}",
                    resp.data.len(),
                    chunk,
                    address + offset
                )));
            }
            out.extend_from_slice(&resp.data);
            offset += chunk as u32;
            remaining -= chunk as usize;
        }
        Ok(out)
    }

    /// Write register bytes, chunked at 256.
    pub fn write_register(
        &mut self,
        device_type: DeviceType,
        port: u8,
        rcv_index: u16,
        address: u32,
        data: &[u8],
    ) -> Result<()> {
        let mut offset = 0usize;
        while offset < data.len() || (data.is_empty() && offset == 0) {
            let end = (offset + CHUNK_SIZE).min(data.len());
            let slice = data[offset..end].to_vec();
            let req = Packet::write_request(0, device_type, port, rcv_index, address + offset as u32, slice);
            self.transact(req)?;
            offset = end;
            if data.is_empty() {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Io, Packet, COMPUTER, RESPONSE_HEAD};
    use std::collections::VecDeque;

    /// Scripted transport: records sent frames, replays queued chunks.
    struct FakeTransport {
        sent: Vec<Vec<u8>>,
        chunks: VecDeque<Vec<u8>>,
    }

    impl FakeTransport {
        fn new(chunks: Vec<Vec<u8>>) -> Self {
            Self { sent: Vec::new(), chunks: chunks.into() }
        }
        fn sent_packets(&self) -> Vec<Packet> {
            self.sent.iter().map(|b| Packet::decode(b).unwrap().0).collect()
        }
    }

    impl Transport for FakeTransport {
        fn send_frame(&mut self, bytes: &[u8]) -> Result<()> {
            self.sent.push(bytes.to_vec());
            Ok(())
        }
        fn recv_chunk(&mut self) -> Result<Vec<u8>> {
            Ok(self.chunks.pop_front().unwrap_or_default())
        }
    }

    fn response(serno: u8, address: u32, data: Vec<u8>) -> Vec<u8> {
        let mut p = Packet {
            head: RESPONSE_HEAD,
            ack: 0,
            serno,
            source: 0,
            destination: COMPUTER,
            device_type: 0,
            port: 0,
            rcv_index: 0,
            io: Io::Read as u8,
            reserved: 0,
            address,
            length: data.len() as u16,
            data,
        };
        p.encode()
    }

    #[test]
    fn read_register_single_chunk() {
        let resp = response(1, 0x1000, vec![1, 2, 3, 4]);
        // Split delivery: two chunks mid-frame.
        let (a, b) = resp.split_at(10);
        let mut s = Session::new(FakeTransport::new(vec![a.to_vec(), b.to_vec()]));
        let out = s.read_register(DeviceType::SendingCard, 0, 0, 0x1000, 4).unwrap();
        assert_eq!(out, vec![1, 2, 3, 4]);
        let sent = s.transport().sent_packets();
        assert_eq!(sent.len(), 1);
        assert_eq!((sent[0].serno, sent[0].io, sent[0].address, sent[0].length), (1, Io::Read as u8, 0x1000, 4));
    }

    #[test]
    fn wrong_serno_ignored_then_correct_matches() {
        let wrong = response(99, 0x1000, vec![9]);
        let right = response(1, 0x1000, vec![7, 7]);
        let mut s = Session::new(FakeTransport::new(vec![wrong, right]));
        let out = s.read_register(DeviceType::SendingCard, 0, 0, 0x1000, 2).unwrap();
        assert_eq!(out, vec![7, 7]);
    }

    #[test]
    fn ack_error_surfaces() {
        let mut p = Packet::read_request(1, DeviceType::SendingCard, 0, 0, 0x1000, 0);
        p.head = RESPONSE_HEAD;
        p.source = 0;
        p.destination = COMPUTER;
        p.ack = 3;
        let err_resp = p.encode();
        let mut s = Session::new(FakeTransport::new(vec![err_resp]));
        let r = s.read_register(DeviceType::SendingCard, 0, 0, 0x1000, 4);
        assert!(matches!(&r, Err(Error::Protocol(m)) if m.contains("ack=3")), "r={r:?}");
    }

    #[test]
    fn timeout_after_empty_polls() {
        let mut s = Session::new(FakeTransport::new(vec![]));
        s.max_empty_polls = 3;
        let r = s.read_register(DeviceType::SendingCard, 0, 0, 0x1000, 4);
        assert!(matches!(&r, Err(Error::Protocol(m)) if m.contains("timeout")), "r={r:?}");
    }

    #[test]
    fn chunked_read_600_bytes() {
        let mk = |serno, addr, n| response(serno, addr, vec![0xAB; n]);
        let chunks = vec![mk(1, 0x2000, 256), mk(2, 0x2100, 256), mk(3, 0x2200, 88)];
        let mut s = Session::new(FakeTransport::new(chunks));
        let out = s.read_register(DeviceType::ReceivingCard, 1, 5, 0x2000, 600).unwrap();
        assert_eq!(out.len(), 600);
        let sent = s.transport().sent_packets();
        let expect: [(u32, u16); 3] = [(0x2000, 256), (0x2100, 256), (0x2200, 88)];
        for (i, (addr, len)) in expect.iter().enumerate() {
            assert_eq!((sent[i].address, sent[i].length, sent[i].serno), (*addr, *len, (i + 1) as u8));
            assert_eq!((sent[i].port, sent[i].rcv_index), (1, 5));
        }
    }

    #[test]
    fn chunked_write_splits_at_256() {
        let r1 = response(1, 0x3000, vec![]);
        let r2 = response(2, 0x3100, vec![]);
        let mut s = Session::new(FakeTransport::new(vec![r1, r2]));
        s.write_register(DeviceType::ReceivingCard, 0, 2, 0x3000, &vec![0x5A; 300]).unwrap();
        let sent = s.transport().sent_packets();
        assert_eq!(sent.len(), 2);
        assert_eq!((sent[0].data.len(), sent[0].address), (256, 0x3000));
        assert_eq!((sent[1].data.len(), sent[1].address), (44, 0x3100));
        assert!(sent.iter().all(|p| p.io == Io::Write as u8));
    }
}
