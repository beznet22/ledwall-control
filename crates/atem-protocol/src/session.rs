//! ATEM session state machine over a datagram transport (ARCH §10.2).
//!
//! Mirrors upstream `atemSocketChild` session semantics, simplified for
//! a poll-driven core: hello handshake, 15-bit packet-id space,
//! ack-window tracking, in-order delivery with out-of-order buffering
//! (bounded), and ack generation. Retransmit *timers* belong to the
//! real UDP transport slice; this layer owns session logic only.

use std::collections::{BTreeMap, VecDeque};

use protokit::{Error, Result};

use crate::frame::{
    build_packet, build_packet_payloads, decode_commands, flags, split_packet, RawCommand, HELLO_PACKET,
    MAX_PACKET_ID,
};

/// Datagram transport (UDP socket in production, scripted fake in tests).
/// `recv` returns an empty vec when no datagram is currently available.
pub trait DatagramTransport {
    fn send(&mut self, bytes: &[u8]) -> Result<()>;
    fn recv(&mut self) -> Result<Vec<u8>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Closed,
    SynSent,
    Established,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Established,
    Commands(Vec<RawCommand>),
    Acked(Vec<u16>),
}

struct InFlight {
    packet_id: u16,
    bytes: Vec<u8>,
}

pub struct Session<T: DatagramTransport> {
    transport: T,
    state: SessionState,
    session_id: u16,
    next_packet_id: u16,
    last_received_packet_id: u16,
    in_flight: VecDeque<InFlight>,
    out_of_order: BTreeMap<u16, Vec<u8>>,
}

/// Upstream `_isPacketCoveredByAck`: is `packet_id` covered by `ack_id`
/// under 15-bit wrap arithmetic (ack covers itself and everything
/// "before" it within half the space)?
fn covered_by_ack(ack_id: u16, packet_id: u16) -> bool {
    let tolerance = MAX_PACKET_ID / 2;
    let shortly_before = packet_id < ack_id && packet_id + tolerance > ack_id;
    let shortly_after = packet_id > ack_id && packet_id < ack_id + tolerance;
    let before_wrap = packet_id > ack_id + tolerance;
    packet_id == ack_id || ((shortly_before || before_wrap) && !shortly_after)
}

impl<T: DatagramTransport> Session<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            state: SessionState::Closed,
            session_id: 0,
            next_packet_id: 1,
            last_received_packet_id: 0,
            in_flight: VecDeque::new(),
            out_of_order: BTreeMap::new(),
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }
    pub fn session_id(&self) -> u16 {
        self.session_id
    }
    pub fn in_flight_count(&self) -> usize {
        self.in_flight.len()
    }
    pub fn transport(&self) -> &T {
        &self.transport
    }
    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Send the connect hello and enter SynSent.
    pub fn connect(&mut self) -> Result<()> {
        self.state = SessionState::SynSent;
        self.next_packet_id = 1;
        self.session_id = 0;
        self.in_flight.clear();
        self.out_of_order.clear();
        self.transport.send(&HELLO_PACKET)
    }

    /// Queue commands for sending (Established only). Each built packet
    /// joins the in-flight window until acked.
    pub fn send_commands(&mut self, commands: &[RawCommand], max_packet_size: usize) -> Result<Vec<u16>> {
        if self.state != SessionState::Established {
            return Err(Error::Protocol("atem session not established".into()));
        }
        let payloads = build_packet_payloads(commands, max_packet_size)?;
        let mut ids = Vec::new();
        for payload in payloads {
            let packet_id = self.next_packet_id;
            self.next_packet_id += 1;
            if self.next_packet_id >= MAX_PACKET_ID {
                self.next_packet_id = 0;
            }
            let bytes = build_packet(flags::ACK_REQUEST, self.session_id, 0, packet_id, &payload)?;
            self.transport.send(&bytes)?;
            self.in_flight.push_back(InFlight { packet_id, bytes });
            ids.push(packet_id);
        }
        Ok(ids)
    }

    /// Poll once: drain available datagrams, return session events.
    pub fn poll(&mut self) -> Result<Vec<Event>> {
        let mut events = Vec::new();
        for _ in 0..1024 {
            let datagram = self.transport.recv()?;
            if datagram.is_empty() {
                break;
            }
            self.handle_datagram(&datagram, &mut events)?;
        }
        Ok(events)
    }

    fn send_ack(&mut self, ack_packet_id: u16) -> Result<()> {
        let bytes = build_packet(flags::ACK_REPLY, self.session_id, ack_packet_id, 0, &[])?;
        self.transport.send(&bytes)
    }

    fn handle_datagram(&mut self, datagram: &[u8], events: &mut Vec<Event>) -> Result<()> {
        let (header, payload) = split_packet(datagram)?;
        // Handshake reply.
        if header.has_flag(flags::NEW_SESSION_ID) {
            if self.state == SessionState::SynSent {
                self.state = SessionState::Established;
                self.session_id = header.session_id;
                self.last_received_packet_id = header.packet_id;
                self.out_of_order.clear();
                self.send_ack(header.packet_id)?;
                events.push(Event::Established);
            }
            return Ok(());
        }
        if self.state != SessionState::Established {
            return Ok(());
        }
        if header.has_flag(flags::ACK_REPLY) {
            let ack_id = header.ack_packet_id;
            let mut acked = Vec::new();
            self.in_flight.retain(|pkt| {
                if covered_by_ack(ack_id, pkt.packet_id) {
                    acked.push(pkt.packet_id);
                    false
                } else {
                    true
                }
            });
            if !acked.is_empty() {
                events.push(Event::Acked(acked));
            }
        }
        if header.has_flag(flags::ACK_REQUEST) && header.packet_id < MAX_PACKET_ID {
            let remote = header.packet_id;
            let distance = (remote as i32 - self.last_received_packet_id as i32).rem_euclid(MAX_PACKET_ID as i32);
            if distance == 1 {
                self.last_received_packet_id = remote;
                let mut all_payloads: Vec<RawCommand> = Vec::new();
                if !payload.is_empty() {
                    all_payloads.extend(decode_commands(payload)?);
                }
                loop {
                    let next = ((self.last_received_packet_id as u32 + 1) % MAX_PACKET_ID as u32) as u16;
                    match self.out_of_order.remove(&next) {
                        Some(buffered) => {
                            self.last_received_packet_id = next;
                            if !buffered.is_empty() {
                                all_payloads.extend(decode_commands(&buffered)?);
                            }
                        }
                        None => break,
                    }
                }
                if !all_payloads.is_empty() {
                    events.push(Event::Commands(all_payloads));
                }
                self.send_ack(self.last_received_packet_id)?;
            } else if distance > 1 && distance <= 256 {
                self.out_of_order.entry(remote).or_insert_with(|| payload.to_vec());
            } else if covered_by_ack(self.last_received_packet_id, remote) {
                self.send_ack(self.last_received_packet_id)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeTransport {
        sent: Vec<Vec<u8>>,
        inbox: VecDeque<Vec<u8>>,
    }

    impl FakeTransport {
        fn new(inbox: Vec<Vec<u8>>) -> Self {
            Self { sent: Vec::new(), inbox: inbox.into() }
        }
    }

    impl DatagramTransport for FakeTransport {
        fn send(&mut self, bytes: &[u8]) -> Result<()> {
            self.sent.push(bytes.to_vec());
            Ok(())
        }
        fn recv(&mut self) -> Result<Vec<u8>> {
            Ok(self.inbox.pop_front().unwrap_or_default())
        }
    }

    fn datagram(flags: u16, session: u16, ack: u16, packet_id: u16, payload: &[u8]) -> Vec<u8> {
        build_packet(flags, session, ack, packet_id, payload).unwrap()
    }

    fn established_session(extra_inbox: Vec<Vec<u8>>) -> Session<FakeTransport> {
        // Hello reply: NewSessionId, session 0xBEEF, packet id 7.
        let hello_reply = datagram(flags::NEW_SESSION_ID, 0xBEEF, 0, 7, &[]);
        let mut s = Session::new(FakeTransport::new(vec![hello_reply]));
        s.connect().unwrap();
        let events = s.poll().unwrap();
        assert_eq!(events, vec![Event::Established]);
        assert_eq!(s.state(), SessionState::Established);
        assert_eq!(s.session_id(), 0xBEEF);
        s.transport_mut().inbox.extend(extra_inbox);
        s
    }

    #[test]
    fn handshake_sends_hello_and_acks_with_session() {
        let s = established_session(vec![]);
        let sent = &s.transport().sent;
        assert_eq!(sent[0], HELLO_PACKET.to_vec());
        // Second datagram is our ack for packet 7 under the new session.
        let (header, payload) = split_packet(&sent[1]).unwrap();
        assert!(header.has_flag(flags::ACK_REPLY));
        assert_eq!((header.session_id, header.ack_packet_id), (0xBEEF, 7));
        assert!(payload.is_empty());
    }

    #[test]
    fn send_before_established_is_rejected() {
        let mut s = Session::new(FakeTransport::new(vec![]));
        let cmd = RawCommand { name: *b"InPr", payload: vec![0, 1] };
        assert!(s.send_commands(&[cmd], 1400).is_err());
    }

    #[test]
    fn send_command_then_ack_clears_in_flight() {
        let ack = datagram(flags::ACK_REPLY, 0xBEEF, 1, 0, &[]);
        let mut s = established_session(vec![ack]);
        let cmd = RawCommand { name: *b"InPr", payload: vec![0, 1] };
        let ids = s.send_commands(std::slice::from_ref(&cmd), 1400).unwrap();
        assert_eq!(ids, vec![1]);
        assert_eq!(s.in_flight_count(), 1);
        // Wire check: header + decodable command payload.
        let wire = s.transport().sent.last().unwrap().clone();
        let (header, payload) = split_packet(&wire).unwrap();
        assert!(header.has_flag(flags::ACK_REQUEST));
        assert_eq!(decode_commands(payload).unwrap(), vec![cmd]);
        let events = s.poll().unwrap();
        assert_eq!(events, vec![Event::Acked(vec![1])]);
        assert_eq!(s.in_flight_count(), 0);
    }

    #[test]
    fn inbound_commands_in_order_with_ack() {
        let cmd = RawCommand { name: *b"TlIn", payload: vec![9] };
        let inbound = datagram(flags::ACK_REQUEST, 0xBEEF, 0, 8, &cmd.encode());
        let mut s = established_session(vec![inbound]);
        let events = s.poll().unwrap();
        assert_eq!(events, vec![Event::Commands(vec![cmd])]);
        let (header, _) = split_packet(s.transport().sent.last().unwrap()).unwrap();
        assert_eq!(header.ack_packet_id, 8);
    }

    #[test]
    fn out_of_order_buffered_until_gap_fills() {
        let mk = |id: u16, byte: u8| {
            let cmd = RawCommand { name: *b"InPr", payload: vec![byte] };
            datagram(flags::ACK_REQUEST, 0xBEEF, 0, id, &cmd.encode())
        };
        // 10 arrives before 8 and 9 (last_received = 7 from handshake).
        let mut s = established_session(vec![mk(10, 3), mk(8, 1)]);
        let events = s.poll().unwrap();
        match &events[0] {
            Event::Commands(cmds) => assert_eq!(cmds.len(), 1),
            other => panic!("expected first packet delivered, got {other:?}"),
        }
        assert_eq!(s.out_of_order.len(), 1);
        s.transport_mut().inbox.push_back(mk(9, 2));
        let events = s.poll().unwrap();
        match &events[0] {
            Event::Commands(cmds) => {
                assert_eq!(cmds.iter().map(|c| c.payload[0]).collect::<Vec<_>>(), vec![2, 3]);
            }
            other => panic!("expected buffered delivery, got {other:?}"),
        }
        assert!(s.out_of_order.is_empty());
    }

    #[test]
    fn ack_coverage_wraps() {
        assert!(covered_by_ack(5, 5));
        assert!(covered_by_ack(5, 4));
        assert!(covered_by_ack(5, 0));
        assert!(!covered_by_ack(5, 6));
        // Wrap: ack 2 covers 32767 and 0, not 3.
        assert!(covered_by_ack(2, 0));
        assert!(covered_by_ack(2, 32767));
        assert!(!covered_by_ack(2, 3));
    }
}
