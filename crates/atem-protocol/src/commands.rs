//! First command subset, ported from upstream `sofie-atem-connection`
//! command definitions (MIT): video mode (`VidM`/`CVdM`), preview/program
//! input (`PrvI`/`CPvI`, `PrgI`/`CPgI`), tally by source (`TlSr`), and
//! input properties (`InPr`/`CInL`). Layouts are byte-exact per upstream
//! serialize/deserialize; oracle captures against the Mini Pro remain
//! the Phase 0 confirmation gate.

use protokit::{Error, Result};

use crate::frame::RawCommand;
use crate::{SwitcherState, VideoMode};

fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}
fn put_be16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_be_bytes());
}

fn need(payload: &[u8], min: usize, what: &str) -> Result<()> {
    if payload.len() < min {
        Err(Error::Protocol(format!("{what} payload too short: {} < {min}", payload.len())))
    } else {
        Ok(())
    }
}

/// Upstream `bufToNullTerminatedString`: bytes until first NUL (or end).
pub fn buf_to_null_terminated(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

// ---------------------------------------------------------------- VidM

/// `VidM` update (deserialize) / `CVdM` set (serialize): payload u8 mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoModeCommand {
    pub mode: VideoMode,
}

impl VideoModeCommand {
    pub fn serialize(mode: VideoMode) -> RawCommand {
        let mut payload = vec![0u8; 4];
        payload[0] = mode.wire();
        RawCommand { name: *b"CVdM", payload }
    }
    pub fn deserialize(payload: &[u8]) -> Result<Self> {
        need(payload, 1, "VidM")?;
        Ok(Self { mode: VideoMode::from_wire(payload[0]) })
    }
    pub fn apply_to_state(&self, state: &mut SwitcherState) {
        state.video_mode = Some(self.mode);
    }
}

// ------------------------------------------------------- Preview/Program

/// Shared `[mixEffect u8, 0, source u16BE]` layout.
fn bus_payload(mix_effect: u8, source: u16) -> Vec<u8> {
    let mut p = vec![0u8; 4];
    p[0] = mix_effect;
    put_be16(&mut p, 2, source);
    p
}
fn bus_parse(payload: &[u8], what: &str) -> Result<(u8, u16)> {
    need(payload, 4, what)?;
    Ok((payload[0], be16(payload, 2)))
}

/// `CPvI` set-preview / `PrvI` preview-changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewInputCommand {
    pub mix_effect: u8,
    pub source: u16,
}
impl PreviewInputCommand {
    pub fn serialize(&self) -> RawCommand {
        RawCommand { name: *b"CPvI", payload: bus_payload(self.mix_effect, self.source) }
    }
    pub fn deserialize(payload: &[u8]) -> Result<Self> {
        let (mix_effect, source) = bus_parse(payload, "PrvI")?;
        Ok(Self { mix_effect, source })
    }
    /// Single-ME state model: applies only for mix effect 0.
    pub fn apply_to_state(&self, state: &mut SwitcherState) -> bool {
        if self.mix_effect == 0 {
            state.preview_input = Some(self.source);
            true
        } else {
            false
        }
    }
}

/// `CPgI` set-program / `PrgI` program-changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramInputCommand {
    pub mix_effect: u8,
    pub source: u16,
}
impl ProgramInputCommand {
    pub fn serialize(&self) -> RawCommand {
        RawCommand { name: *b"CPgI", payload: bus_payload(self.mix_effect, self.source) }
    }
    pub fn deserialize(payload: &[u8]) -> Result<Self> {
        let (mix_effect, source) = bus_parse(payload, "PrgI")?;
        Ok(Self { mix_effect, source })
    }
    pub fn apply_to_state(&self, state: &mut SwitcherState) -> bool {
        if self.mix_effect == 0 {
            state.program_input = Some(self.source);
            true
        } else {
            false
        }
    }
}

// ----------------------------------------------------------------- TlSr

/// `TlSr` tally by source: u16BE count, then per source
/// u16BE source id + u8 flags (bit0 program, bit1 preview).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TallyBySource {
    /// (source, program, preview)
    pub entries: Vec<(u16, bool, bool)>,
}

impl TallyBySource {
    pub fn deserialize(payload: &[u8]) -> Result<Self> {
        need(payload, 2, "TlSr")?;
        let count = be16(payload, 0) as usize;
        need(payload, 2 + count * 3, "TlSr entries")?;
        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            let at = 2 + i * 3;
            let source = be16(payload, at);
            let value = payload[at + 2];
            entries.push((source, value & 0x01 > 0, value & 0x02 > 0));
        }
        Ok(Self { entries })
    }

    pub fn apply_to_state(&self, state: &mut SwitcherState) {
        for &(source, program, preview) in &self.entries {
            if source > u8::MAX as u16 {
                continue;
            }
            state.apply_tally(source as u8, preview, program);
        }
    }
}

// ----------------------------------------------------------------- InPr

/// `InPr` input-properties update (deserialize): layout per upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputProperties {
    pub input_id: u16,
    pub long_name: String,
    pub short_name: String,
    pub are_names_default: bool,
    /// Set bit values of the external-ports mask (upstream `getComponents`).
    pub external_ports: Vec<u16>,
    pub external_port_type: u16,
    pub internal_port_type: u8,
    pub source_availability: u8,
    pub me_availability: u8,
}

impl InputProperties {
    pub fn deserialize(payload: &[u8]) -> Result<Self> {
        need(payload, 36, "InPr")?;
        let mask = be16(payload, 28);
        let mut external_ports = Vec::new();
        let mut bit: u32 = 1;
        while bit <= mask as u32 {
            if mask as u32 & bit > 0 {
                external_ports.push(bit as u16);
            }
            bit <<= 1;
        }
        Ok(Self {
            input_id: be16(payload, 0),
            long_name: buf_to_null_terminated(&payload[2..22]),
            short_name: buf_to_null_terminated(&payload[22..26]),
            are_names_default: payload[26] == 1,
            external_ports,
            external_port_type: be16(payload, 30),
            internal_port_type: payload[32],
            source_availability: payload[34],
            me_availability: payload[35],
        })
    }
}

/// `CInL` set input properties: flag u8, id u16BE, long name (20B @4),
/// short name (4B @24), external port type u16BE @28. Total 32 bytes.
pub fn serialize_input_properties(
    flag: u8,
    input_id: u16,
    long_name: &str,
    short_name: &str,
    external_port_type: u16,
) -> RawCommand {
    let mut payload = vec![0u8; 32];
    payload[0] = flag;
    put_be16(&mut payload, 2, input_id);
    let lb = long_name.as_bytes();
    payload[4..4 + lb.len().min(20)].copy_from_slice(&lb[..lb.len().min(20)]);
    let sb = short_name.as_bytes();
    payload[24..24 + sb.len().min(4)].copy_from_slice(&sb[..sb.len().min(4)]);
    put_be16(&mut payload, 28, external_port_type);
    RawCommand { name: *b"CInL", payload }
}

// ------------------------------------------------- Transitions / DSK on-air

fn me_payload(mix_effect: u8) -> Vec<u8> {
    let mut p = vec![0u8; 4];
    p[0] = mix_effect;
    p
}

/// `DAut` auto transition (write-only upstream).
pub fn serialize_auto_transition(mix_effect: u8) -> RawCommand {
    RawCommand { name: *b"DAut", payload: me_payload(mix_effect) }
}

/// `DCut` cut transition (write-only upstream).
pub fn serialize_cut(mix_effect: u8) -> RawCommand {
    RawCommand { name: *b"DCut", payload: me_payload(mix_effect) }
}

/// `CDsL` downstream-key on-air set.
pub fn serialize_dsk_on_air(downstream_keyer_id: u8, on_air: bool) -> RawCommand {
    let mut payload = vec![0u8; 4];
    payload[0] = downstream_keyer_id;
    payload[1] = u8::from(on_air);
    RawCommand { name: *b"CDsL", payload }
}

/// `DskS` downstream-keyer state update (V8 layout, protocol >= 8.0.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownstreamKeyState {
    pub downstream_keyer_id: u8,
    pub on_air: bool,
    pub in_transition: bool,
    pub is_auto: bool,
    pub is_towards_on_air: bool,
    pub remaining_frames: u8,
}

impl DownstreamKeyState {
    pub fn deserialize(payload: &[u8]) -> Result<Self> {
        need(payload, 6, "DskS")?;
        Ok(Self {
            downstream_keyer_id: payload[0],
            on_air: payload[1] == 1,
            in_transition: payload[2] == 1,
            is_auto: payload[3] == 1,
            is_towards_on_air: payload[4] == 1,
            remaining_frames: payload[5],
        })
    }
    pub fn apply_to_state(&self, state: &mut SwitcherState) -> bool {
        match state.dsk.get_mut(self.downstream_keyer_id as usize) {
            Some(dsk) => {
                dsk.on_air = self.on_air;
                dsk.in_transition = self.in_transition;
                dsk.is_auto = self.is_auto;
                dsk.is_towards_on_air = self.is_towards_on_air;
                dsk.remaining_frames = self.remaining_frames;
                true
            }
            None => false,
        }
    }
}

// ---------------------------------------------------------------- Streaming

/// `StrR` streaming start/stop (write-only upstream).
pub fn serialize_streaming(on: bool) -> RawCommand {
    let mut payload = vec![0u8; 4];
    payload[0] = u8::from(on);
    RawCommand { name: *b"StrR", payload }
}

/// `SRSS` streaming stats update: u32BE encoding bitrate, u16BE cache used.
pub fn deserialize_streaming_stats(payload: &[u8]) -> Result<(u32, u32)> {
    need(payload, 6, "SRSS")?;
    let bitrate = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
    let cache = be16(payload, 4) as u32;
    Ok((bitrate, cache))
}

/// `StRS` streaming status update with upstream's exact bitfield decode:
/// error = first set enum value (InvalidState 1<<4, Unknown 1<<15);
/// status loop breaks on everything except Streaming (so Stopping
/// overrides Streaming when both bits ride along).
pub fn deserialize_streaming_status(payload: &[u8]) -> Result<(crate::StreamingState, crate::StreamingError)> {
    use crate::{StreamingError, StreamingState};
    need(payload, 2, "StRS")?;
    let raw = be16(payload, 0);
    let error = if raw & (1u16 << 4) == (1u16 << 4) {
        StreamingError::InvalidState
    } else if raw & (1u16 << 15) == (1u16 << 15) {
        StreamingError::Unknown
    } else if raw == 0 {
        StreamingError::None
    } else {
        StreamingError::Other(raw & ((1u16 << 4) | (1u16 << 15)))
    };
    // Upstream loop order: Idle(1), Connecting(2), Streaming(4), Stopping(32).
    let mut state = StreamingState::Idle;
    for (value, variant) in [
        (1u16, StreamingState::Idle),
        (2, StreamingState::Connecting),
        (4, StreamingState::Streaming),
        (32, StreamingState::Stopping),
    ] {
        if raw & value == value {
            state = variant;
            if variant != StreamingState::Streaming {
                break;
            }
        }
    }
    if state == StreamingState::Idle && raw & !0b100111 != 0 {
        state = StreamingState::Other(raw);
    }
    Ok((state, error))
}

/// `SRST` streaming duration (timecode): h/m/s/f/drop bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamingDuration {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u8,
    pub drop_frame: bool,
}

impl StreamingDuration {
    pub fn deserialize(payload: &[u8]) -> Result<Self> {
        need(payload, 5, "SRST")?;
        Ok(Self {
            hours: payload[0],
            minutes: payload[1],
            seconds: payload[2],
            frames: payload[3],
            drop_frame: payload[4] != 0,
        })
    }
    pub fn total_secs(&self) -> u64 {
        self.hours as u64 * 3600 + self.minutes as u64 * 60 + self.seconds as u64
    }
    pub fn apply_to_state(&self, state: &mut SwitcherState) {
        state.streaming.uptime_secs = self.total_secs();
    }
}

// ------------------------------------------------------- Media / DataTransfer

fn put_u32be(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}
fn put_str_trunc(b: &mut [u8], at: usize, max: usize, s: &str) {
    let bytes = s.as_bytes();
    let n = bytes.len().min(max);
    b[at..at + n].copy_from_slice(&bytes[..n]);
}

/// `FTSD` data-transfer upload request (16B).
pub fn serialize_data_transfer_upload_request(
    transfer_id: u16,
    transfer_store_id: u16,
    transfer_index: u16,
    size: u32,
    mode: u16,
) -> RawCommand {
    let mut payload = vec![0u8; 16];
    put_be16(&mut payload, 0, transfer_id);
    put_be16(&mut payload, 2, transfer_store_id);
    put_be16(&mut payload, 6, transfer_index);
    put_u32be(&mut payload, 8, size);
    put_be16(&mut payload, 12, mode);
    RawCommand { name: *b"FTSD", payload }
}

/// `FTFD` data-transfer file description (212B): id, name (64B @2),
/// description (128B @66), 16-byte file hash (@194; upstream passes a
/// base64 string — we take the raw digest bytes).
pub fn serialize_data_transfer_file_description(
    transfer_id: u16,
    name: &str,
    description: &str,
    file_hash: &[u8; 16],
) -> RawCommand {
    let mut payload = vec![0u8; 212];
    put_be16(&mut payload, 0, transfer_id);
    put_str_trunc(&mut payload, 2, 64, name);
    put_str_trunc(&mut payload, 66, 128, description);
    payload[194..210].copy_from_slice(file_hash);
    RawCommand { name: *b"FTFD", payload }
}

/// `FTDa` data-transfer data chunk: header id u16 + body-length u16, body.
pub fn serialize_data_transfer_data(transfer_id: u16, body: &[u8]) -> RawCommand {
    let mut payload = Vec::with_capacity(4 + body.len());
    let mut h = [0u8; 4];
    put_be16(&mut h, 0, transfer_id);
    put_be16(&mut h, 2, body.len() as u16);
    payload.extend_from_slice(&h);
    payload.extend_from_slice(body);
    RawCommand { name: *b"FTDa", payload }
}

pub fn deserialize_data_transfer_data(payload: &[u8]) -> Result<(u16, Vec<u8>)> {
    need(payload, 4, "FTDa")?;
    let transfer_id = be16(payload, 0);
    let size = be16(payload, 2) as usize;
    need(payload, 4 + size, "FTDa body")?;
    Ok((transfer_id, payload[4..4 + size].to_vec()))
}

/// `FTUA` data-transfer ack (symmetrical): id u16 + index u8.
pub fn serialize_data_transfer_ack(transfer_id: u16, transfer_index: u8) -> RawCommand {
    let mut payload = vec![0u8; 4];
    put_be16(&mut payload, 0, transfer_id);
    payload[2] = transfer_index;
    RawCommand { name: *b"FTUA", payload }
}

pub fn deserialize_data_transfer_ack(payload: &[u8]) -> Result<(u16, u8)> {
    need(payload, 3, "FTUA")?;
    Ok((be16(payload, 0), payload[2]))
}

/// `FTCD` upload-continue (device → client): id, chunk size @6, count @8.
pub fn deserialize_data_transfer_upload_continue(payload: &[u8]) -> Result<(u16, u16, u16)> {
    need(payload, 10, "FTCD")?;
    Ok((be16(payload, 0), be16(payload, 6), be16(payload, 8)))
}

/// `SMPC` media-pool set clip: [3, index, name 64B @2, frames u16BE @66].
pub fn serialize_media_pool_set_clip(index: u8, name: &str, frames: u16) -> RawCommand {
    let mut payload = vec![0u8; 68];
    payload[0] = 3;
    payload[1] = index;
    put_str_trunc(&mut payload, 2, 64, name);
    put_be16(&mut payload, 66, frames);
    RawCommand { name: *b"SMPC", payload }
}

/// `CSTL` media-pool clear still: [index u8, 0, 0, 0].
pub fn serialize_media_pool_clear_still(index: u8) -> RawCommand {
    let mut payload = vec![0u8; 4];
    payload[0] = index;
    RawCommand { name: *b"CSTL", payload }
}

/// `Capt` media-pool capture still: empty payload.
pub fn serialize_media_pool_capture_still() -> RawCommand {
    RawCommand { name: *b"Capt", payload: Vec::new() }
}

/// `CRSS` streaming-service set (1100B): flag, name 64B @1, url 512B @65,
/// key 512B @577 (write-only path — callers must source the key from the
/// OS credential store, never from settings/logs), bitrates u32BE ×2.
/// MaskFlags: serviceName 1, url 2, key 4, bitrates 8.
pub fn serialize_streaming_service(
    flag: u8,
    service_name: &str,
    url: &str,
    key: &str,
    bitrates: [u32; 2],
) -> RawCommand {
    let mut payload = vec![0u8; 1100];
    payload[0] = flag;
    put_str_trunc(&mut payload, 1, 64, service_name);
    put_str_trunc(&mut payload, 65, 512, url);
    put_str_trunc(&mut payload, 577, 512, key);
    put_u32be(&mut payload, 1092, bitrates[0]);
    put_u32be(&mut payload, 1096, bitrates[1]);
    RawCommand { name: *b"CRSS", payload }
}

/// `SRSU` streaming-service update, key REDACTED: the key field's bytes
/// are inspected only for non-emptiness and never copied out.
pub fn deserialize_streaming_service_redacted(payload: &[u8]) -> Result<crate::RedactedStreamingService> {
    need(payload, 1096, "SRSU")?;
    let key_bytes = &payload[576..576 + 512];
    Ok(crate::RedactedStreamingService {
        service_name: buf_to_null_terminated(&payload[0..64]),
        url: buf_to_null_terminated(&payload[64..576]),
        has_key: key_bytes.iter().any(|&b| b != 0),
        bitrates: [
            u32::from_be_bytes(payload[1088..1092].try_into().unwrap()),
            u32::from_be_bytes(payload[1092..1096].try_into().unwrap()),
        ],
    })
}

/// `LOCK` lock-state set: index u16BE + locked u8 (media-pool lock
/// request/release; must precede FTSD uploads per upstream queue).
pub fn serialize_lock_state(index: u16, locked: bool) -> RawCommand {
    let mut payload = vec![0u8; 4];
    put_be16(&mut payload, 0, index);
    payload[2] = u8::from(locked);
    RawCommand { name: *b"LOCK", payload }
}

/// `LKST` lock-state update (device → all clients).
pub fn deserialize_lock_state_update(payload: &[u8]) -> Result<(u16, bool)> {
    need(payload, 3, "LKST")?;
    Ok((be16(payload, 0), payload[2] == 1))
}

/// `LKOB` lock-obtained (device → requesting client only): index u16BE.
pub fn deserialize_lock_obtained(payload: &[u8]) -> Result<u16> {
    need(payload, 2, "LKOB")?;
    Ok(be16(payload, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InputInfo;

    fn state_with_inputs() -> SwitcherState {
        SwitcherState {
            inputs: (1..=3).map(|index| InputInfo { index, ..Default::default() }).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn video_mode_wire_values() {
        assert_eq!(VideoMode::P1080p60.wire(), 27);
        assert_eq!(VideoMode::from_wire(13), VideoMode::P1080p5994);
        assert_eq!(VideoMode::from_wire(99), VideoMode::Other(99));
        let raw = VideoModeCommand::serialize(VideoMode::P1080p60);
        assert_eq!(raw.name, *b"CVdM");
        assert_eq!(raw.payload, vec![27, 0, 0, 0]);
        let mut s = SwitcherState::default();
        VideoModeCommand::deserialize(&[27]).unwrap().apply_to_state(&mut s);
        assert_eq!(s.video_mode, Some(VideoMode::P1080p60));
        assert!(s.video_mode.unwrap().is_60p());
        assert!(VideoModeCommand::deserialize(&[]).is_err());
    }

    #[test]
    fn preview_program_serialize_and_apply() {
        let raw = PreviewInputCommand { mix_effect: 0, source: 5 }.serialize();
        assert_eq!(raw.name, *b"CPvI");
        assert_eq!(raw.payload, vec![0, 0, 0, 5]);
        let raw = ProgramInputCommand { mix_effect: 0, source: 2 }.serialize();
        assert_eq!(raw.name, *b"CPgI");
        assert_eq!(raw.payload, vec![0, 0, 0, 2]);

        let mut s = state_with_inputs();
        let upd = PreviewInputCommand::deserialize(&[0, 0, 0, 5]).unwrap();
        assert!(upd.apply_to_state(&mut s));
        assert_eq!(s.preview_input, Some(5));
        let upd = ProgramInputCommand::deserialize(&[1, 0, 0, 2]).unwrap();
        assert!(!upd.apply_to_state(&mut s), "ME1 not in single-ME model");
        assert_eq!(s.program_input, None);
    }

    #[test]
    fn tally_by_source_deserialize_and_apply() {
        // count=2; (src1=1, flags program), (src2=2, flags preview)
        let payload = [0, 2, 0, 1, 0x01, 0, 2, 0x02];
        let t = TallyBySource::deserialize(&payload).unwrap();
        assert_eq!(t.entries, vec![(1, true, false), (2, false, true)]);
        let mut s = state_with_inputs();
        t.apply_to_state(&mut s);
        assert_eq!(s.program_input, Some(1));
        assert_eq!(s.preview_input, Some(2));
        assert!(TallyBySource::deserialize(&[0, 3, 0, 1, 1]).is_err());
    }

    #[test]
    fn transition_and_dsk_serialize() {
        let raw = serialize_auto_transition(0);
        assert_eq!(raw.name, *b"DAut");
        assert_eq!(raw.payload, vec![0, 0, 0, 0]);
        let raw = serialize_cut(1);
        assert_eq!(raw.name, *b"DCut");
        assert_eq!(raw.payload, vec![1, 0, 0, 0]);
        let raw = serialize_dsk_on_air(1, true);
        assert_eq!(raw.name, *b"CDsL");
        assert_eq!(raw.payload, vec![1, 1, 0, 0]);

        let mut s = SwitcherState::default();
        let st = DownstreamKeyState::deserialize(&[1, 1, 0, 1, 0, 12]).unwrap();
        assert!(st.apply_to_state(&mut s));
        assert!(s.dsk[1].on_air && s.dsk[1].is_auto && s.dsk[1].remaining_frames == 12);
        assert!(!DownstreamKeyState::deserialize(&[1, 1]).unwrap_err().to_string().is_empty());
        let st9 = DownstreamKeyState::deserialize(&[9, 1, 0, 0, 0, 0]).unwrap();
        assert!(!st9.apply_to_state(&mut s));
    }

    #[test]
    fn streaming_commands_decode() {
        use crate::{StreamingError, StreamingState};
        let on = serialize_streaming(true);
        assert_eq!(on.name, *b"StrR");
        assert_eq!(on.payload, vec![1, 0, 0, 0]);

        let (bitrate, cache) = deserialize_streaming_stats(&[0, 0, 0x1C, 0x40, 0, 54]).unwrap();
        assert_eq!((bitrate, cache), (7232, 54));

        // Idle, Connecting, Streaming, Streaming+Stopping(0x24), error bit 4.
        assert_eq!(deserialize_streaming_status(&[0, 0]).unwrap().0, StreamingState::Idle);
        assert_eq!(deserialize_streaming_status(&[0, 2]).unwrap().0, StreamingState::Connecting);
        assert_eq!(deserialize_streaming_status(&[0, 4]).unwrap().0, StreamingState::Streaming);
        assert_eq!(deserialize_streaming_status(&[0, 0x24]).unwrap().0, StreamingState::Stopping);
        let (_, err) = deserialize_streaming_status(&[0, (1u16 << 4) as u8 | 4]).unwrap();
        assert_eq!(err, StreamingError::InvalidState);
        // Idle bit wins over Streaming when both set (upstream loop breaks).
        assert_eq!(deserialize_streaming_status(&[0, 5]).unwrap().0, StreamingState::Idle);

        let dur = StreamingDuration::deserialize(&[1, 30, 15, 0, 0]).unwrap();
        assert_eq!(dur.total_secs(), 5415);
        let mut s = SwitcherState::default();
        dur.apply_to_state(&mut s);
        assert_eq!(s.streaming.uptime_secs, 5415);
    }

    #[test]
    fn media_and_datatransfer_serialize() {
        let raw = serialize_data_transfer_upload_request(0x1122, 3, 5, 70000, 0);
        assert_eq!(raw.name, *b"FTSD");
        assert_eq!(raw.payload.len(), 16);
        assert_eq!(be16(&raw.payload, 0), 0x1122);
        assert_eq!(be16(&raw.payload, 2), 3);
        assert_eq!(be16(&raw.payload, 6), 5);
        assert_eq!(u32::from_be_bytes(raw.payload[8..12].try_into().unwrap()), 70000);

        let hash = [0xABu8; 16];
        let raw = serialize_data_transfer_file_description(9, "still.png", "a still", &hash);
        assert_eq!(raw.payload.len(), 212);
        assert_eq!(&raw.payload[2..11], b"still.png");
        assert_eq!(&raw.payload[66..73], b"a still");
        assert_eq!(&raw.payload[194..210], &hash);

        let raw = serialize_data_transfer_data(4, &[1, 2, 3]);
        assert_eq!(raw.name, *b"FTDa");
        assert_eq!(raw.payload, vec![0, 4, 0, 3, 1, 2, 3]);
        assert_eq!(deserialize_data_transfer_data(&raw.payload).unwrap(), (4, vec![1, 2, 3]));
        assert!(deserialize_data_transfer_data(&raw.payload[..5]).is_err());

        let raw = serialize_data_transfer_ack(0x1234, 7);
        assert_eq!(raw.payload, vec![0x12, 0x34, 7, 0]);
        assert_eq!(deserialize_data_transfer_ack(&raw.payload).unwrap(), (0x1234, 7));

        let mut cont = vec![0u8; 10];
        put_be16(&mut cont, 0, 9);
        put_be16(&mut cont, 6, 1024);
        put_be16(&mut cont, 8, 42);
        assert_eq!(deserialize_data_transfer_upload_continue(&cont).unwrap(), (9, 1024, 42));

        let raw = serialize_media_pool_set_clip(2, "bg.png", 1);
        assert_eq!(raw.name, *b"SMPC");
        assert_eq!(raw.payload.len(), 68);
        assert_eq!(raw.payload[0], 3);
        assert_eq!(raw.payload[1], 2);
        assert_eq!(&raw.payload[2..8], b"bg.png");
        assert_eq!(be16(&raw.payload, 66), 1);

        assert_eq!(serialize_media_pool_clear_still(4).payload, vec![4, 0, 0, 0]);
        let capt = serialize_media_pool_capture_still();
        assert_eq!(capt.name, *b"Capt");
        assert!(capt.payload.is_empty());
        // Encoded Capt frame still carries the 8-byte command header.
        assert_eq!(capt.encode().len(), 8);
    }

    #[test]
    fn streaming_service_key_is_redacted_on_decode() {
        let raw = serialize_streaming_service(0b1111, "YouTube", "rtmps://example/live", "SECRETKEY999", [4500000, 7000000]);
        assert_eq!(raw.name, *b"CRSS");
        assert_eq!(raw.payload.len(), 1100);
        assert_eq!(raw.payload[0], 0b1111);
        assert_eq!(&raw.payload[577..577 + 12], b"SECRETKEY999");

        // SRSU-shaped payload (offsets differ by one vs CRSS).
        let mut update = vec![0u8; 1096];
        update[0..7].copy_from_slice(b"YouTube");
        update[64..64 + 20].copy_from_slice(b"rtmps://example/live");
        update[576..576 + 12].copy_from_slice(b"SECRETKEY999");
        update[1088..1092].copy_from_slice(&4500000u32.to_be_bytes());
        update[1092..1096].copy_from_slice(&7000000u32.to_be_bytes());
        let redacted = deserialize_streaming_service_redacted(&update).unwrap();
        assert_eq!(redacted.service_name, "YouTube");
        assert_eq!(redacted.url, "rtmps://example/live");
        assert!(redacted.has_key);
        assert_eq!(redacted.bitrates, [4500000, 7000000]);
        // The secret appears nowhere in the redacted representation.
        assert!(!format!("{redacted:?}").contains("SECRETKEY999"));
        assert!(!format!("{}|{}|{:?}", redacted.service_name, redacted.url, redacted.bitrates).contains("SECRET"));
    }

    #[test]
    fn lock_commands_layout() {
        let raw = serialize_lock_state(0, true);
        assert_eq!(raw.name, *b"LOCK");
        assert_eq!(raw.payload, vec![0, 0, 1, 0]);
        assert_eq!(deserialize_lock_state_update(&[0, 2, 0]).unwrap(), (2, false));
        assert_eq!(deserialize_lock_state_update(&[0, 2, 1]).unwrap(), (2, true));
        assert_eq!(deserialize_lock_obtained(&[0, 0]).unwrap(), 0);
        assert!(deserialize_lock_obtained(&[0]).is_err());
    }

    #[test]
    fn input_properties_layout() {
        let mut payload = vec![0u8; 36];
        put_be16(&mut payload, 0, 7);
        payload[2..11].copy_from_slice(b"Camera 1\0");
        payload[22..26].copy_from_slice(b"CAM1");
        payload[26] = 1;
        put_be16(&mut payload, 28, 0b1011);
        put_be16(&mut payload, 30, 4);
        payload[32] = 9;
        payload[34] = 0xFF;
        payload[35] = 0x03;
        let p = InputProperties::deserialize(&payload).unwrap();
        assert_eq!(p.input_id, 7);
        assert_eq!(p.long_name, "Camera 1");
        assert_eq!(p.short_name, "CAM1");
        assert!(p.are_names_default);
        assert_eq!(p.external_ports, vec![1, 2, 8]);
        assert_eq!(p.external_port_type, 4);

        let raw = serialize_input_properties(0b011, 7, "Camera 1", "CAM1", 4);
        assert_eq!(raw.name, *b"CInL");
        assert_eq!(raw.payload.len(), 32);
        assert_eq!(raw.payload[0], 0b011);
        assert_eq!(be16(&raw.payload, 2), 7);
        assert_eq!(&raw.payload[4..12], b"Camera 1");
        assert_eq!(&raw.payload[24..28], b"CAM1");
        assert!(InputProperties::deserialize(&payload[..20]).is_err());
    }
}
