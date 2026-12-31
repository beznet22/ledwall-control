//! ATEM daemon-protocol client core — port of `sofie-atem-connection`
//! (MIT, Sofie-Automation) per ARCH §10 / Appendix E.3.
//!
//! STATUS (M0): packet/command framing implemented in the `frame`
//! module (12-byte BE header, 11-bit length, command = u16BE len + name
//! + payload; hello constant) ported from upstream framing sources.
//! Per-command serialization freezes against oracle captures from the
//! real ATEM Mini Pro (Phase 0 harness, non-service window); until then
//! typed command ops return `NotImplemented` rather than guessing bytes.
//! Types below mirror the upstream state model's surface (video mode,
//! inputs, transition, keyers, media pool, streaming).

pub mod commands;
pub mod frame;
pub mod session;
pub mod udp;
pub mod upload;

pub use upload::{run_upload, still_upload_init, UploadDriver, UploadState};

pub use commands::{
    deserialize_data_transfer_ack, deserialize_data_transfer_data, deserialize_data_transfer_upload_continue,
    deserialize_lock_obtained, deserialize_lock_state_update, deserialize_streaming_service_redacted,
    deserialize_streaming_stats, deserialize_streaming_status, serialize_auto_transition, serialize_cut,
    serialize_data_transfer_ack, serialize_data_transfer_data, serialize_data_transfer_file_description,
    serialize_data_transfer_upload_request, serialize_dsk_on_air, serialize_input_properties, serialize_lock_state,
    serialize_media_pool_capture_still, serialize_media_pool_clear_still, serialize_media_pool_set_clip,
    serialize_streaming, serialize_streaming_service, DownstreamKeyState, InputProperties, PreviewInputCommand,
    ProgramInputCommand,
    StreamingDuration, TallyBySource, VideoModeCommand,
};

pub use session::{DatagramTransport, Event as AtemEvent, Session as AtemSession, SessionState};

pub use frame::{RawCommand, HELLO_PACKET, MAX_PACKET_ID, MAX_PACKET_PAYLOAD_SIZE};

use protokit::{Error, Result};

/// Default ATEM daemon UDP port (upstream `atem-connection`; the daemon
/// protocol runs over UDP datagrams, not TCP).
pub const ATEM_PORT: u16 = 9990;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionParams {
    pub host: String,
    pub port: u16,
}

impl Default for ConnectionParams {
    fn default() -> Self {
        ConnectionParams { host: "192.168.1.37".into(), port: ATEM_PORT }
    }
}

/// Switcher video standard. Names mirror ATEM Software Control values;
/// wire encoding lands with the Phase 0 oracle freeze (not assumed here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoMode {
    P1080p60,
    P1080p5994,
    P1080p50,
    P1080p30,
    P1080p25,
    Other(u8),
}

impl VideoMode {
    pub fn fps(self) -> Option<f32> {
        Some(match self {
            VideoMode::P1080p60 => 60.0,
            VideoMode::P1080p5994 => 59.94,
            VideoMode::P1080p50 => 50.0,
            VideoMode::P1080p30 => 30.0,
            VideoMode::P1080p25 => 25.0,
            VideoMode::Other(_) => return None,
        })
    }

    /// 60p lock (D14): true only for exact 60.00.
    pub fn is_60p(self) -> bool {
        self.fps() == Some(60.0)
    }

    /// Wire value (upstream `VideoMode` enum): 1080p60=27, 1080p5994=13,
    /// 1080p50=12, 1080p30=26, 1080p25=10; Other carries its raw value.
    pub fn wire(self) -> u8 {
        match self {
            VideoMode::P1080p60 => 27,
            VideoMode::P1080p5994 => 13,
            VideoMode::P1080p50 => 12,
            VideoMode::P1080p30 => 26,
            VideoMode::P1080p25 => 10,
            VideoMode::Other(v) => v,
        }
    }

    pub fn from_wire(v: u8) -> Self {
        match v {
            27 => VideoMode::P1080p60,
            13 => VideoMode::P1080p5994,
            12 => VideoMode::P1080p50,
            26 => VideoMode::P1080p30,
            10 => VideoMode::P1080p25,
            other => VideoMode::Other(other),
        }
    }
}

/// Streaming encoder state as reported by the switcher (§10.5).
/// Streaming service configuration as last reported by the switcher,
/// with the stream key REDACTED at decode time (never stored/logged).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RedactedStreamingService {
    pub service_name: String,
    pub url: String,
    /// True when the switcher reports a key present (value discarded).
    pub has_key: bool,
    pub bitrates: [u32; 2],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamingStats {
    pub active: bool,
    pub bitrate_kbps: u32,
    /// Raw `cacheUsed` value from SRSS as reported by the device
    /// (upstream treats it as the cache percentage figure).
    pub cache_used_percent: u32,
    pub uptime_secs: u64,
    /// Matched status from StRS (upstream StreamingStatus value).
    pub state: StreamingState,
    /// Matched error from StRS (upstream StreamingError value).
    pub error: StreamingError,
}

/// Upstream `StreamingStatus` enum values (StRS bitfield decode).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StreamingState {
    #[default]
    Idle,
    Connecting,
    Streaming,
    Stopping,
    Other(u16),
}

/// Upstream `StreamingError` enum values (StRS bitfield decode).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StreamingError {
    #[default]
    None,
    InvalidState,
    Unknown,
    Other(u16),
}

/// One switcher input (upstream: InPr/TlIn surface — names/tally only;
/// wire decoding lands with the oracle freeze).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputInfo {
    pub index: u8,
    pub short_name: String,
    pub long_name: String,
    pub is_external: bool,
    pub tally_preview: bool,
    pub tally_program: bool,
}

/// Downstream keyer state (upstream DownstreamKey* command set).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DskState {
    pub on_air: bool,
    pub source_input: u8,
    pub rate: u16,
    pub tie: bool,
    /// DskS live fields (V8 layout): transition in progress / by auto /
    /// heading on-air, and frames remaining in the transition.
    pub in_transition: bool,
    pub is_auto: bool,
    pub is_towards_on_air: bool,
    pub remaining_frames: u8,
}

impl Default for DskState {
    fn default() -> Self {
        DskState {
            on_air: false,
            source_input: 0,
            rate: 25,
            tie: true,
            in_transition: false,
            is_auto: false,
            is_towards_on_air: false,
            remaining_frames: 0,
        }
    }
}

/// Switcher state model subset (ARCH §10.1). Pure data + tally logic —
/// no wire format assumed; populated from protocol events after freeze.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SwitcherState {
    pub video_mode: Option<VideoMode>,
    pub inputs: Vec<InputInfo>,
    pub preview_input: Option<u16>,
    pub program_input: Option<u16>,
    pub in_transition: bool,
    pub transition_rate: u16,
    pub dsk: [DskState; 2],
    pub streaming: StreamingStats,
    /// Last SRSU service report (key redacted at decode).
    pub streaming_service: Option<RedactedStreamingService>,
}

impl SwitcherState {
    /// Apply a tally update for one input (upstream TlIn semantics):
    /// preview/program are exclusive buses — setting one moves the bus.
    pub fn apply_tally(&mut self, input: u8, preview: bool, program: bool) {
        for i in self.inputs.iter_mut() {
            if i.index == input {
                i.tally_preview = preview;
                i.tally_program = program;
            } else {
                if preview {
                    i.tally_preview = false;
                }
                if program {
                    i.tally_program = false;
                }
            }
        }
        if preview {
            self.preview_input = Some(input as u16);
        }
        if program {
            self.program_input = Some(input as u16);
        }
    }

    pub fn input(&self, index: u8) -> Option<&InputInfo> {
        self.inputs.iter().find(|i| i.index == index)
    }
}

/// Apply one decoded command to the state model. Unknown commands are
/// ignored (forward-compatible with switcher firmware revisions).
pub fn apply_command(state: &mut SwitcherState, raw: &frame::RawCommand) {
    use commands::*;
    match raw.name_str().as_str() {
        "VidM" => {
            if let Ok(c) = VideoModeCommand::deserialize(&raw.payload) {
                c.apply_to_state(state);
            }
        }
        "PrvI" => {
            if let Ok(c) = PreviewInputCommand::deserialize(&raw.payload) {
                c.apply_to_state(state);
            }
        }
        "PrgI" => {
            if let Ok(c) = ProgramInputCommand::deserialize(&raw.payload) {
                c.apply_to_state(state);
            }
        }
        "TlSr" => {
            if let Ok(c) = TallyBySource::deserialize(&raw.payload) {
                c.apply_to_state(state);
            }
        }
        "InPr" => {
            if let Ok(p) = InputProperties::deserialize(&raw.payload) {
                if p.input_id <= u8::MAX as u16 {
                    if !state.inputs.iter().any(|i| i.index as u16 == p.input_id) {
                        state.inputs.push(InputInfo { index: p.input_id as u8, ..Default::default() });
                    }
                    let entry = state.inputs.iter_mut().find(|i| i.index as u16 == p.input_id).unwrap();
                    entry.long_name = p.long_name;
                    entry.short_name = p.short_name;
                }
            }
        }
        "DskS" => {
            if let Ok(c) = DownstreamKeyState::deserialize(&raw.payload) {
                c.apply_to_state(state);
            }
        }
        "SRSS" => {
            if let Ok((bitrate, cache)) = deserialize_streaming_stats(&raw.payload) {
                state.streaming.bitrate_kbps = bitrate;
                state.streaming.cache_used_percent = cache;
            }
        }
        "StRS" => {
            if let Ok((st, err)) = deserialize_streaming_status(&raw.payload) {
                state.streaming.state = st;
                state.streaming.error = err;
                state.streaming.active = matches!(st, StreamingState::Streaming | StreamingState::Stopping);
            }
        }
        "SRST" => {
            if let Ok(d) = StreamingDuration::deserialize(&raw.payload) {
                d.apply_to_state(state);
            }
        }
        "SRSU" => {
            if let Ok(svc) = deserialize_streaming_service_redacted(&raw.payload) {
                state.streaming_service = Some(svc);
            }
        }
        _ => {}
    }
}

/// One switcher connection: UDP transport + session + state model.
/// `connect()` sends the hello datagram; callers poll for events and
/// drive state via [`AtemConnection::poll`]. No traffic happens until
/// `connect()` is called.
pub struct AtemConnection {
    pub params: ConnectionParams,
    session: Option<session::Session<udp::UdpTransport>>,
    pub state: SwitcherState,
}

impl AtemConnection {
    pub fn new(params: ConnectionParams) -> Self {
        Self { params, session: None, state: SwitcherState::default() }
    }

    pub fn is_connected(&self) -> bool {
        self.session.as_ref().map(|s| s.state() == session::SessionState::Established).unwrap_or(false)
    }

    pub fn connect(&mut self) -> Result<()> {
        let target = format!("{}:{}", self.params.host, self.params.port);
        let transport = udp::UdpTransport::connect_target(&target)?;
        let mut session = session::Session::new(transport);
        session.connect()?;
        self.session = Some(session);
        Ok(())
    }

    /// Poll the socket once, applying inbound commands to state.
    pub fn poll(&mut self) -> Result<Vec<session::Event>> {
        let Some(session) = self.session.as_mut() else {
            return Err(Error::Protocol("atem not connected".into()));
        };
        let events = session.poll()?;
        for event in &events {
            if let session::Event::Commands(raws) = event {
                for raw in raws {
                    apply_command(&mut self.state, raw);
                }
            }
        }
        Ok(events)
    }

    pub fn set_preview(&mut self, input: u16) -> Result<()> {
        let cmd = commands::PreviewInputCommand { mix_effect: 0, source: input }.serialize();
        self.send(&[cmd])
    }

    pub fn set_program(&mut self, input: u16) -> Result<()> {
        let cmd = commands::ProgramInputCommand { mix_effect: 0, source: input }.serialize();
        self.send(&[cmd])
    }

    /// Send already-serialized commands (transitions, DSK, media...).
    pub fn send_raw(&mut self, commands: &[frame::RawCommand]) -> Result<()> {
        self.send(commands)
    }

    fn send(&mut self, commands: &[frame::RawCommand]) -> Result<()> {
        let Some(session) = self.session.as_mut() else {
            return Err(Error::Protocol("atem not connected".into()));
        };
        session.send_commands(commands, 1400)?;
        Ok(())
    }

    /// Latest streaming state applied from SRSS/StRS/SRST (poll first
    /// for freshness).
    pub fn streaming_stats(&self) -> StreamingStats {
        self.state.streaming.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixty_p_lock_is_exact() {
        assert!(VideoMode::P1080p60.is_60p());
        assert!(!VideoMode::P1080p5994.is_60p());
        assert!(!VideoMode::P1080p50.is_60p());
    }

    #[test]
    fn tally_buses_are_exclusive() {
        let mk = |index: u8| InputInfo { index, ..Default::default() };
        let mut s = SwitcherState { inputs: vec![mk(1), mk(2)], ..Default::default() };
        s.apply_tally(1, true, false);
        s.apply_tally(2, false, true);
        assert_eq!(s.preview_input, Some(1));
        assert_eq!(s.program_input, Some(2));
        assert!(s.input(1).unwrap().tally_preview);
        assert!(!s.input(2).unwrap().tally_preview);
        // Moving program bus clears the previous program input.
        s.apply_tally(1, false, true);
        assert!(!s.input(2).unwrap().tally_program);
        assert_eq!(s.program_input, Some(1));
    }

    #[test]
    fn dsk_defaults() {
        let s = SwitcherState::default();
        assert!(!s.dsk[0].on_air && s.dsk[0].tie && s.dsk[0].rate == 25);
    }

    #[test]
    fn connection_requires_connect_first() {
        // No socket is created and no datagram is sent by `new` — ops
        // before connect() fail locally with a protocol error.
        let mut c = AtemConnection::new(ConnectionParams::default());
        assert_eq!(c.params.port, 9990);
        assert!(!c.is_connected());
        assert!(matches!(c.set_preview(1), Err(Error::Protocol(_))));
        assert!(matches!(c.poll(), Err(Error::Protocol(_))));
        assert_eq!(c.streaming_stats().bitrate_kbps, 0);
    }

    #[test]
    fn apply_command_dispatches_known_commands() {
        let mut s = SwitcherState::default();
        apply_command(&mut s, &frame::RawCommand { name: *b"VidM", payload: vec![27] });
        assert_eq!(s.video_mode, Some(VideoMode::P1080p60));
        apply_command(&mut s, &frame::RawCommand { name: *b"SRSS", payload: vec![0, 0, 0x1C, 0x40, 0, 54] });
        assert_eq!(s.streaming.bitrate_kbps, 7232);
        // Unknown command is ignored, not an error.
        apply_command(&mut s, &frame::RawCommand { name: *b"ZZZZ", payload: vec![1] });
        assert_eq!(s.video_mode, Some(VideoMode::P1080p60));
    }
}
