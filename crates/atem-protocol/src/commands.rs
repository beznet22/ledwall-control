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
