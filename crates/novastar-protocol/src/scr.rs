//! `.scr` (DSCI) screen-configuration codec — clean-room reimplementation
//! of the NovaLCT DSCI container format (hardware wire format; verified
//! byte-for-byte against golden files produced by the TS `@novastar/screen`
//! oracle in led-l2-protocols, see `fixtures/novastar/`).
//!
//! Container layout (little-endian throughout):
//! - 54-byte header: `"DSCI"`, u16 checksum (simple byte-sum of
//!   `bytes[6..54+dvi+screen]`, & 0xFFFF), u32 dvi length @6, u32 screen
//!   length @10, u16 adjust length @14.
//! - DVI section (opaque here; preserved verbatim from the base file).
//! - Screen section: u16 version @0, u16 checksum @2 (byte-sum of
//!   `bytes[4..]`), screen-count u8 @132, u32 record-length table @133,
//!   then screen records. Version 1006 screens carry a trailing
//!   DVI-extension block (u16 length + JSON) whose offset is a u32 @28;
//!   the extension bytes are preserved verbatim (layout transforms here
//!   never change DVI offsets).
//! - Adjust section + tail (modulation/trailing): opaque, preserved.
//!
//! Standard screen record (Type 1): 10-byte header (type u8, virtual-mode
//! u8, x/y/cols/rows u16) followed by `cols*rows` 17-byte regions
//! (16 bytes for other versions — same fields minus the trailing
//! DVI-index byte). Any bytes after the regions inside the record are a
//! preserved suffix. Non-standard records are kept opaque-verbatim.

use protokit::{Error, Result};

const HEADER_SIZE: usize = 54;
const DSCI_FLAG: &[u8; 4] = b"DSCI";
const SCREEN_COUNT_OFFSET: usize = 132;
const LENGTH_TABLE_OFFSET: usize = 133;
const EXTENSION_POINTER_OFFSET: usize = 28;
const CURRENT_VERSION: u16 = 1006;

/// NovaStar checksum: plain byte sum (mod 2^16), not a CRC polynomial.
fn byte_sum(data: &[u8]) -> u16 {
    data.iter().fold(0u32, |acc, &b| acc + b as u32) as u16
}

fn u16le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn put_u16le(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}
fn put_u32le(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// One scanner region (17-byte wire form; 16-byte form drops `dvi_index`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrRegion {
    pub sender: u8,
    pub port: u8,
    pub connect: u16,
    pub x: u16,
    pub y: u16,
    pub x_in_port: u16,
    pub y_in_port: u16,
    pub width: u16,
    pub height: u16,
    pub dvi_index: u8,
}

impl ScrRegion {
    fn decode(b: &[u8], wide: bool) -> Self {
        Self {
            sender: b[0],
            port: b[1],
            connect: u16le(b, 2),
            x: u16le(b, 4),
            y: u16le(b, 6),
            x_in_port: u16le(b, 8),
            y_in_port: u16le(b, 10),
            width: u16le(b, 12),
            height: u16le(b, 14),
            dvi_index: if wide { b[16] } else { 0xFF },
        }
    }
    fn encode(&self, wide: bool) -> [u8; 17] {
        let mut b = [0u8; 17];
        b[0] = self.sender;
        b[1] = self.port;
        put_u16le(&mut b, 2, self.connect);
        put_u16le(&mut b, 4, self.x);
        put_u16le(&mut b, 6, self.y);
        put_u16le(&mut b, 8, self.x_in_port);
        put_u16le(&mut b, 10, self.y_in_port);
        put_u16le(&mut b, 12, self.width);
        put_u16le(&mut b, 14, self.height);
        if wide {
            b[16] = self.dvi_index;
        }
        b
    }
}

/// A Type-1 (standard) screen record, decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardScreen {
    pub virtual_mode: u8,
    pub x: u16,
    pub y: u16,
    pub cols: u16,
    pub rows: u16,
    pub regions: Vec<ScrRegion>,
    /// Bytes inside the record after the regions (preserved verbatim).
    pub suffix: Vec<u8>,
}

/// One screen record: standard screens are decoded, anything else is
/// kept as opaque verbatim bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenRecord {
    Standard(StandardScreen),
    Opaque(Vec<u8>),
}

/// A decoded `.scr` file. Sections this codec does not model (DVI,
/// adjust, modulation/trailing tail, DVI extension) are preserved
/// byte-for-byte from the base file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrConfig {
    header: Vec<u8>,
    dvi: Vec<u8>,
    version: u16,
    screen_header: Vec<u8>,
    pub screens: Vec<ScreenRecord>,
    before_extension: Vec<u8>,
    extension: Vec<u8>,
    after_extension: Vec<u8>,
    adjust: Vec<u8>,
    tail: Vec<u8>,
}

impl ScrConfig {
    /// Region wire size: 17 bytes for versions 1003/1006, else 16.
    fn region_size(&self) -> usize {
        if self.version == 1003 || self.version == CURRENT_VERSION { 17 } else { 16 }
    }

    pub fn version(&self) -> u16 {
        self.version
    }

    /// Decode a `.scr` byte string, verifying the DSCI flag and both
    /// byte-sum checksums.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < HEADER_SIZE {
            return Err(Error::Protocol("truncated DSCI header".into()));
        }
        if &bytes[0..4] != DSCI_FLAG {
            return Err(Error::Protocol("invalid DSCI header".into()));
        }
        let dvi_len = u32le(bytes, 6) as usize;
        let screen_len = u32le(bytes, 10) as usize;
        let adjust_len = u16le(bytes, 14) as usize;
        let screen_start = HEADER_SIZE + dvi_len;
        let adjust_start = screen_start + screen_len;
        let tail_start = adjust_start + adjust_len;
        if tail_start > bytes.len() {
            return Err(Error::Protocol("invalid DSCI section length".into()));
        }
        let stored_crc = u16le(bytes, 4);
        if byte_sum(&bytes[6..adjust_start]) != stored_crc {
            return Err(Error::Protocol("invalid DSCI checksum".into()));
        }
        let dvi = bytes[HEADER_SIZE..screen_start].to_vec();
        let screen = &bytes[screen_start..adjust_start];
        let adjust = bytes[adjust_start..tail_start].to_vec();
        let tail = bytes[tail_start..].to_vec();

        if screen.len() < LENGTH_TABLE_OFFSET {
            return Err(Error::Protocol("truncated screen header".into()));
        }
        let version = u16le(screen, 0);
        if byte_sum(&screen[4..]) != u16le(screen, 2) {
            return Err(Error::Protocol("invalid screen-info checksum".into()));
        }
        let count = screen[SCREEN_COUNT_OFFSET] as usize;
        let records_start = LENGTH_TABLE_OFFSET + 4 * count;
        if records_start > screen.len() {
            return Err(Error::Protocol("truncated screen length table".into()));
        }
        let region_size = if version == 1003 || version == CURRENT_VERSION { 17 } else { 16 };
        let mut screens = Vec::with_capacity(count);
        let mut pos = records_start;
        for i in 0..count {
            let len = u32le(screen, LENGTH_TABLE_OFFSET + 4 * i) as usize;
            if len == 0 || pos + len > screen.len() {
                return Err(Error::Protocol("invalid screen record length".into()));
            }
            let rec = &screen[pos..pos + len];
            screens.push(Self::decode_record(rec, region_size)?);
            pos += len;
        }
        let (before_extension, extension, after_extension) = if version == CURRENT_VERSION {
            let ptr = u32le(screen, EXTENSION_POINTER_OFFSET) as usize;
            if ptr < pos || ptr + 2 > screen.len() {
                return Err(Error::Protocol("invalid DVI extension position".into()));
            }
            let ext_len = u16le(screen, ptr) as usize;
            let end = ptr + 2 + ext_len;
            if end > screen.len() {
                return Err(Error::Protocol("truncated DVI extension".into()));
            }
            (
                screen[pos..ptr].to_vec(),
                screen[ptr..end].to_vec(),
                screen[end..].to_vec(),
            )
        } else {
            (screen[pos..].to_vec(), Vec::new(), Vec::new())
        };

        Ok(Self {
            header: bytes[0..HEADER_SIZE].to_vec(),
            dvi,
            version,
            screen_header: screen[0..LENGTH_TABLE_OFFSET].to_vec(),
            screens,
            before_extension,
            extension,
            after_extension,
            adjust,
            tail,
        })
    }

    fn decode_record(rec: &[u8], region_size: usize) -> Result<ScreenRecord> {
        if rec.is_empty() {
            return Err(Error::Protocol("empty screen record".into()));
        }
        if rec[0] != 1 {
            return Ok(ScreenRecord::Opaque(rec.to_vec()));
        }
        if rec.len() < 10 {
            return Err(Error::Protocol("truncated standard screen".into()));
        }
        let cols = u16le(rec, 6);
        let rows = u16le(rec, 8);
        let n = cols as usize * rows as usize;
        let regions_end = 10 + n * region_size;
        if rec.len() < regions_end {
            return Err(Error::Protocol("truncated standard screen regions".into()));
        }
        let mut regions = Vec::with_capacity(n);
        for i in 0..n {
            let start = 10 + i * region_size;
            regions.push(ScrRegion::decode(&rec[start..start + region_size], region_size == 17));
        }
        Ok(ScreenRecord::Standard(StandardScreen {
            virtual_mode: rec[1],
            x: u16le(rec, 2),
            y: u16le(rec, 4),
            cols,
            rows,
            regions,
            suffix: rec[regions_end..].to_vec(),
        }))
    }

    fn encode_record(&self, rec: &ScreenRecord) -> Vec<u8> {
        match rec {
            ScreenRecord::Opaque(bytes) => bytes.clone(),
            ScreenRecord::Standard(s) => {
                let wide = self.region_size() == 17;
                let mut out = Vec::with_capacity(10 + s.regions.len() * self.region_size() + s.suffix.len());
                out.push(1);
                out.push(s.virtual_mode);
                let mut tmp = [0u8; 2];
                for v in [s.x, s.y, s.cols, s.rows] {
                    tmp.copy_from_slice(&v.to_le_bytes());
                    out.extend_from_slice(&tmp);
                }
                for r in &s.regions {
                    let enc = r.encode(wide);
                    out.extend_from_slice(&enc[..self.region_size()]);
                }
                out.extend_from_slice(&s.suffix);
                out
            }
        }
    }

    /// Encode back to `.scr` bytes, recomputing section lengths and
    /// both byte-sum checksums. Unchanged sections round-trip
    /// byte-identically (see golden tests).
    pub fn encode(&self) -> Vec<u8> {
        let records: Vec<Vec<u8>> = self.screens.iter().map(|r| self.encode_record(r)).collect();
        let header_len = LENGTH_TABLE_OFFSET + 4 * records.len();
        let mut screen = self.screen_header.clone();
        screen.resize(header_len, 0);
        put_u16le(&mut screen, 0, self.version);
        screen[SCREEN_COUNT_OFFSET] = records.len() as u8;
        let mut offset = header_len;
        for (i, rec) in records.iter().enumerate() {
            put_u32le(&mut screen, LENGTH_TABLE_OFFSET + 4 * i, rec.len() as u32);
            offset += rec.len();
        }
        // Extension pointer (version 1006): after records + beforeExtension.
        let ext_ptr = (offset + self.before_extension.len()) as u32;
        let mut body: Vec<u8> = records.concat();
        body.extend_from_slice(&self.before_extension);
        if self.version == CURRENT_VERSION {
            put_u32le(&mut screen, EXTENSION_POINTER_OFFSET, ext_ptr);
            body.extend_from_slice(&self.extension);
            body.extend_from_slice(&self.after_extension);
        }
        screen.extend_from_slice(&body);
        let crc = byte_sum(&screen[4..]);
        put_u16le(&mut screen, 2, crc);

        let mut out = self.header.clone();
        out[0..4].copy_from_slice(DSCI_FLAG);
        put_u32le(&mut out, 6, self.dvi.len() as u32);
        put_u32le(&mut out, 10, screen.len() as u32);
        put_u16le(&mut out, 14, self.adjust.len() as u16);
        out.extend_from_slice(&self.dvi);
        out.extend_from_slice(&screen);
        out.extend_from_slice(&self.adjust);
        out.extend_from_slice(&self.tail);
        let crc = byte_sum(&out[6..HEADER_SIZE + self.dvi.len() + screen.len()]);
        put_u16le(&mut out, 4, crc);
        out
    }

    /// First screen as a standard screen, if it is one.
    pub fn standard_screen(&self) -> Option<&StandardScreen> {
        match self.screens.first() {
            Some(ScreenRecord::Standard(s)) => Some(s),
            _ => None,
        }
    }

    pub fn standard_screen_mut(&mut self) -> Result<&mut StandardScreen> {
        match self.screens.first_mut() {
            Some(ScreenRecord::Standard(s)) => Ok(s),
            _ => Err(Error::NotFound("first screen is not a standard (Type 1) screen".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALL: &[u8] = include_bytes!("../../../fixtures/novastar/aowe_f500_screen.scr");

    #[test]
    fn wall_fixture_roundtrips_byte_identical() {
        let scr = ScrConfig::decode(WALL).expect("decode wall");
        assert_eq!(scr.version(), 1006);
        let s = scr.standard_screen().expect("standard screen");
        assert_eq!((s.cols, s.rows, s.regions.len()), (18, 2, 36));
        assert_eq!(scr.encode(), WALL.to_vec());
    }

    #[test]
    fn decode_rejects_bad_magic_and_checksum() {
        let mut bad = WALL.to_vec();
        bad[0] = b'X';
        assert!(ScrConfig::decode(&bad).is_err());
        let mut bad2 = WALL.to_vec();
        bad2[100] ^= 0xFF;
        assert!(ScrConfig::decode(&bad2).is_err());
        assert!(ScrConfig::decode(&WALL[..40]).is_err());
    }

    /// Replace screen 1's grid with `regions` over `cols`×`rows`
    /// (mirrors the TS oracle's test-layout construction).
    fn relayout(scr: &mut ScrConfig, cols: u16, rows: u16, regions: Vec<ScrRegion>) {
        let s = scr.standard_screen_mut().unwrap();
        s.cols = cols;
        s.rows = rows;
        s.regions = regions;
    }

    fn template_region(scr: &ScrConfig) -> ScrRegion {
        scr.standard_screen().unwrap().regions[0]
    }

    #[test]
    fn golden_chain_layouts_match_oracle_bytes() {
        for (n, fixture) in [
            (1u16, include_bytes!("../../../fixtures/novastar/p0_chain_n1.scr").as_slice()),
            (2u16, include_bytes!("../../../fixtures/novastar/p0_chain_n2.scr").as_slice()),
            (3u16, include_bytes!("../../../fixtures/novastar/p0_chain_n3.scr").as_slice()),
        ] {
            let mut scr = ScrConfig::decode(WALL).unwrap();
            let t = template_region(&scr);
            let regions: Vec<ScrRegion> = (0..n)
                .map(|i| ScrRegion { connect: i, x: i * 128, y: 0, x_in_port: i, y_in_port: 0, ..t })
                .collect();
            relayout(&mut scr, n, 1, regions);
            assert_eq!(scr.encode(), fixture.to_vec(), "chain n={n}");
        }
    }

    #[test]
    fn golden_offset_probes_match_oracle_bytes() {
        // Oracle encodes grid indices (Col/RowIndexInScreen = 0) into the
        // XInPort/YInPort bytes; the canvas displacement lives in X/Y only.
        for (fixture, x, y, xip, yip) in [
            (include_bytes!("../../../fixtures/novastar/p0_offset-x.scr").as_slice(), 128u16, 0u16, 0u16, 0u16),
            (include_bytes!("../../../fixtures/novastar/p0_offset-y.scr").as_slice(), 0u16, 256u16, 0u16, 0u16),
        ] {
            let mut scr = ScrConfig::decode(WALL).unwrap();
            let t = template_region(&scr);
            let region = ScrRegion { connect: 0, x, y, x_in_port: xip, y_in_port: yip, ..t };
            relayout(&mut scr, 1, 1, vec![region]);
            assert_eq!(scr.encode(), fixture.to_vec(), "offset ({x},{y})");
        }
    }
}
