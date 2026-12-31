//! ATEM packet/command framing — port of the `sofie-atem-connection`
//! framing layer (MIT, Sofie-Automation; ARCH §10 / App. E.3), verified
//! against the upstream constants and rules.
//!
//! Transport is **UDP** (daemon port 9990) — earlier notes here said
//! TCP; the upstream socket child uses `dgram` udp4, and the switcher
//! speaks this packet protocol over UDP datagrams.
//!
//! Packet = 12-byte big-endian header + payload:
//! - u16 @0: flags (5 bits) << 11 | total length (11 bits, incl. header)
//! - u16 @2 session id · u16 @4 ack packet id · u16 @6 retransmit-from id
//! - u16 @8 reserved · u16 @10 packet id (15-bit wrap space)
//!
//! Command (inside payloads): u16BE total length (incl. 8-byte command
//! header), u16 reserved, 4-char ASCII name, payload bytes.

use protokit::{Error, Result};

/// Daemon UDP port.
pub const ATEM_PORT: u16 = 9990;
/// Packet header size in bytes.
pub const HEADER_SIZE: usize = 12;
/// Max payload in one packet (11-bit length incl. header).
pub const MAX_PACKET_PAYLOAD_SIZE: usize = 0x7FF - HEADER_SIZE;
/// Packet ids live in a 15-bit space (wrap at 32768).
pub const MAX_PACKET_ID: u16 = 1 << 15;

/// Connection hello datagram (upstream `COMMAND_CONNECT_HELLO` constant).
pub const HELLO_PACKET: [u8; 20] = [
    0x10, 0x14, 0x53, 0xAB, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3A, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00,
];

/// Packet flag bits (stored in the top 5 bits of the first u16).
pub mod flags {
    pub const ACK_REQUEST: u16 = 0x01;
    pub const NEW_SESSION_ID: u16 = 0x02;
    pub const IS_RETRANSMIT: u16 = 0x04;
    pub const RETRANSMIT_REQUEST: u16 = 0x08;
    pub const ACK_REPLY: u16 = 0x10;
}

fn u16be(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}
fn put_u16be(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_be_bytes());
}

/// Decoded 12-byte packet header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketHeader {
    pub flags: u16,
    pub length: u16,
    pub session_id: u16,
    pub ack_packet_id: u16,
    pub retransmit_from: u16,
    pub reserved8: u16,
    pub packet_id: u16,
}

impl PacketHeader {
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < HEADER_SIZE {
            return Err(Error::Protocol("atem packet shorter than header".into()));
        }
        let word0 = u16be(bytes, 0);
        Ok(Self {
            flags: word0 >> 11,
            length: word0 & 0x07FF,
            session_id: u16be(bytes, 2),
            ack_packet_id: u16be(bytes, 4),
            retransmit_from: u16be(bytes, 6),
            reserved8: u16be(bytes, 8),
            packet_id: u16be(bytes, 10),
        })
    }

    pub fn encode(&self, out: &mut [u8; HEADER_SIZE]) {
        put_u16be(out, 0, (self.flags << 11) | (self.length & 0x07FF));
        put_u16be(out, 2, self.session_id);
        put_u16be(out, 4, self.ack_packet_id);
        put_u16be(out, 6, self.retransmit_from);
        put_u16be(out, 8, self.reserved8);
        put_u16be(out, 10, self.packet_id);
    }

    pub fn has_flag(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
}

/// Build a full packet: header (length filled from payload) + payload.
/// Payloads larger than [`MAX_PACKET_PAYLOAD_SIZE`] are rejected.
pub fn build_packet(flags: u16, session_id: u16, ack_packet_id: u16, packet_id: u16, payload: &[u8]) -> Result<Vec<u8>> {
    if payload.len() > MAX_PACKET_PAYLOAD_SIZE {
        return Err(Error::Validation(format!(
            "atem payload {} exceeds max {}",
            payload.len(),
            MAX_PACKET_PAYLOAD_SIZE
        )));
    }
    let mut out = vec![0u8; HEADER_SIZE + payload.len()];
    let header = PacketHeader {
        flags,
        length: (HEADER_SIZE + payload.len()) as u16,
        session_id,
        ack_packet_id,
        retransmit_from: 0,
        reserved8: 0,
        packet_id,
    };
    let mut h = [0u8; HEADER_SIZE];
    header.encode(&mut h);
    out[..HEADER_SIZE].copy_from_slice(&h);
    out[HEADER_SIZE..].copy_from_slice(payload);
    Ok(out)
}

/// Split a received datagram into (header, payload). Length must match
/// the datagram size exactly (upstream drops mismatches).
pub fn split_packet(bytes: &[u8]) -> Result<(PacketHeader, &[u8])> {
    let header = PacketHeader::decode(bytes)?;
    if header.length as usize != bytes.len() {
        return Err(Error::Protocol(format!(
            "atem packet length {} != datagram size {}",
            header.length,
            bytes.len()
        )));
    }
    Ok((header, &bytes[HEADER_SIZE..]))
}

/// One raw command inside a packet payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCommand {
    pub name: [u8; 4],
    pub payload: Vec<u8>,
}

impl RawCommand {
    pub fn name_str(&self) -> String {
        String::from_utf8_lossy(&self.name).into_owned()
    }

    pub fn encode(&self) -> Vec<u8> {
        let total = self.payload.len() + 8;
        let mut out = vec![0u8; total];
        put_u16be(&mut out, 0, total as u16);
        out[4..8].copy_from_slice(&self.name);
        out[8..].copy_from_slice(&self.payload);
        out
    }
}

/// Parse all commands in a packet payload (upstream stops at the first
/// malformed command; we surface it as an error instead of dropping
/// silently — state-sync code must notice corruption).
pub fn decode_commands(payload: &[u8]) -> Result<Vec<RawCommand>> {
    let mut out = Vec::new();
    let mut rest = payload;
    while rest.len() > 8 {
        let length = u16be(rest, 0) as usize;
        if length < 8 {
            return Err(Error::Protocol(format!("atem command length {length} < 8")));
        }
        if length > rest.len() {
            return Err(Error::Protocol(format!(
                "atem command length {length} exceeds remaining {}",
                rest.len()
            )));
        }
        let mut name = [0u8; 4];
        name.copy_from_slice(&rest[4..8]);
        out.push(RawCommand { name, payload: rest[8..length].to_vec() });
        rest = &rest[length..];
    }
    if !rest.is_empty() && rest.len() <= 8 {
        // Trailing stub bytes: upstream leaves them unparsed (loop exits).
        // Surface as error so captures stay honest.
        return Err(Error::Protocol(format!("atem payload has {} trailing stub bytes", rest.len())));
    }
    Ok(out)
}

/// Pack commands into packet payloads, greedy-fit per `max_packet_size`
/// (payload bytes per packet, mirroring upstream PacketBuilder: a
/// command larger than the limit travels alone in an oversized packet;
/// a command larger than the protocol max is rejected).
pub fn build_packet_payloads(commands: &[RawCommand], max_packet_size: usize) -> Result<Vec<Vec<u8>>> {
    let limit = max_packet_size.min(MAX_PACKET_PAYLOAD_SIZE);
    let mut packets: Vec<Vec<u8>> = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    for cmd in commands {
        let encoded = cmd.encode();
        let total = encoded.len();
        if total > MAX_PACKET_PAYLOAD_SIZE {
            return Err(Error::Validation(format!(
                "atem command {} too large ({total} > {MAX_PACKET_PAYLOAD_SIZE})",
                cmd.name_str()
            )));
        }
        if total > limit {
            if !current.is_empty() {
                packets.push(std::mem::take(&mut current));
            }
            packets.push(encoded);
            continue;
        }
        if total + current.len() > limit {
            packets.push(std::mem::take(&mut current));
        }
        current.extend_from_slice(&encoded);
    }
    if !current.is_empty() {
        packets.push(current);
    }
    Ok(packets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_packet_matches_upstream_constant() {
        assert_eq!(HELLO_PACKET.len(), 20);
        assert_eq!(HELLO_PACKET[0], 0x10);
        assert_eq!(&HELLO_PACKET[2..4], &[0x53, 0xAB]);
        let h = PacketHeader::decode(&HELLO_PACKET).unwrap();
        assert_eq!(h.length, 0x014);
        assert_eq!(h.session_id, 0x53AB);
        assert_eq!((h.reserved8, h.packet_id), (0x003A, 0));
    }

    #[test]
    fn header_roundtrip_and_flags() {
        let mut bytes = [0u8; HEADER_SIZE];
        let header = PacketHeader {
            flags: flags::ACK_REQUEST,
            length: 12,
            session_id: 0x1234,
            ack_packet_id: 0,
            retransmit_from: 0,
            reserved8: 0,
            packet_id: 42,
        };
        header.encode(&mut bytes);
        assert_eq!(u16be(&bytes, 0), (flags::ACK_REQUEST << 11) | 12);
        let decoded = PacketHeader::decode(&bytes).unwrap();
        assert_eq!(decoded, header);
        assert!(decoded.has_flag(flags::ACK_REQUEST));
        assert!(!decoded.has_flag(flags::ACK_REPLY));
    }

    #[test]
    fn packet_build_and_split() {
        let pkt = build_packet(flags::ACK_REQUEST, 7, 0, 3, &[1, 2, 3]).unwrap();
        assert_eq!(pkt.len(), 15);
        let (header, payload) = split_packet(&pkt).unwrap();
        assert_eq!((header.session_id, header.packet_id, header.length), (7, 3, 15));
        assert_eq!(payload, &[1, 2, 3]);
        assert!(split_packet(&pkt[..pkt.len() - 1]).is_err());
        assert!(build_packet(0, 0, 0, 0, &vec![0u8; MAX_PACKET_PAYLOAD_SIZE + 1]).is_err());
    }

    #[test]
    fn command_roundtrip() {
        let cmd = RawCommand { name: *b"InPr", payload: vec![0, 5] };
        let enc = cmd.encode();
        assert_eq!(u16be(&enc, 0), 10);
        assert_eq!(&enc[4..8], b"InPr");
        assert_eq!(&enc[2..4], &[0, 0]);
        let decoded = decode_commands(&enc).unwrap();
        assert_eq!(decoded, vec![cmd]);
    }

    #[test]
    fn decode_commands_walks_and_validates() {
        let a = RawCommand { name: *b"InPr", payload: vec![1] };
        let b = RawCommand { name: *b"VidM", payload: vec![2, 3, 4] };
        let mut payload = a.encode();
        payload.extend_from_slice(&b.encode());
        assert_eq!(decode_commands(&payload).unwrap(), vec![a, b]);
        // Length claims more than remains.
        let mut bad = b"InPr".to_vec();
        bad.insert(0, 0);
        bad.insert(0, 0);
        let mut bad = vec![0u8, 100];
        bad.extend_from_slice(b"XX");
        bad.extend_from_slice(b"InPr");
        assert!(decode_commands(&bad).is_err());
    }

    #[test]
    fn packet_builder_greedy_and_oversize() {
        let c = |n: u8, size: usize| RawCommand { name: *b"InPr", payload: vec![n; size] };
        // Each encoded command = size+8; limit 24 fits two 12-byte commands.
        let packets = build_packet_payloads(&[c(1, 4), c(2, 4), c(3, 4)], 24).unwrap();
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].len(), 24);
        assert_eq!(packets[1].len(), 12);
        // Oversize-for-limit command travels alone.
        let packets = build_packet_payloads(&[c(1, 4), c(2, 100)], 24).unwrap();
        assert_eq!(packets.iter().map(|p| p.len()).collect::<Vec<_>>(), vec![12, 108]);
        // Beyond protocol max is rejected.
        assert!(build_packet_payloads(&[c(1, MAX_PACKET_PAYLOAD_SIZE)], 100).is_err());
    }
}
