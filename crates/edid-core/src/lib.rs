//! EDID override generator — Rust port of `obs/tools/edid_override.ts`
//! (led-l2-protocols), which is verified byte-for-byte against CRU 1.5.3.
//!
//! Behaviour (ARCH §9.1): porches copied from the preferred timing
//! (descriptor 0) with vBack derived from its vBlank and polarities forced
//! +/+; pixel clock = ceil(milliHz * HTotal * VTotal / 10^7) in 10 kHz
//! units; first timing placed in the first non-timing, non-name descriptor
//! slot; dummy descriptors normalised 0x11 -> 0x10; extension count
//! incremented; original extension blocks verbatim; one new CTA-861 block
//! (header `02 03 04 00`) carrying all timings; checksums fixed per block.

use protokit::{Error, Result};

/// One custom timing to offer via EDID_OVERRIDE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimingSpec {
    pub width: u32,
    pub height: u32,
    /// Refresh in milli-Hz (60000 = 60 Hz).
    pub refresh_milli_hz: u32,
}

#[derive(Debug, Clone, Copy)]
struct Porches {
    h_front: u32,
    h_sync: u32,
    h_back: u32,
    v_front: u32,
    v_sync: u32,
    v_back: u32,
    h_polarity: bool,
    v_polarity: bool,
}

fn unpack_porches(d: &[u8]) -> Porches {
    // d is an 18-byte detailed timing descriptor.
    let h_front = d[8] as u32 | (((d[11] as u32) << 2) & 768);
    let h_sync = d[9] as u32 | (((d[11] as u32) << 4) & 768);
    let h_total_from_desc = d[3] as u32 | (((d[4] as u32) & 0x0f) << 8);
    Porches {
        h_front,
        h_sync,
        h_back: h_total_from_desc.wrapping_sub(h_front + h_sync),
        v_front: ((d[10] as u32) >> 4) | (((d[11] as u32) << 2) & 48),
        v_sync: (d[10] as u32) & 15,
        v_back: 0, // filled from vBlank by caller
        h_polarity: (d[17] & 2) != 0,
        v_polarity: (d[17] & 4) != 0,
    }
}

/// Build one 18-byte EDID detailed timing descriptor (Type 0, non-interlaced).
pub(crate) fn build_timing_descriptor(spec: &TimingSpec, porches: &Porches) -> [u8; 18] {
    let h_blank = porches.h_front + porches.h_sync + porches.h_back;
    let v_blank = porches.v_front + porches.v_sync + porches.v_back;
    let h_total = spec.width + h_blank;
    let v_total = spec.height + v_blank;
    let clock10k = ((spec.refresh_milli_hz as u64 * h_total as u64 * v_total as u64) + 9_999_999) / 10_000_000;
    let (w, h) = (spec.width, spec.height);
    let mut d = [0u8; 18];
    d[0] = (clock10k & 255) as u8;
    d[1] = ((clock10k >> 8) & 255) as u8;
    d[2] = (w & 255) as u8;
    d[3] = (h_blank & 255) as u8;
    d[4] = (((w & 3840) >> 4) | ((h_blank & 3840) >> 8)) as u8;
    d[5] = (h & 255) as u8;
    d[6] = (v_blank & 255) as u8;
    d[7] = (((h & 3840) >> 4) | ((v_blank & 3840) >> 8)) as u8;
    d[8] = (porches.h_front & 255) as u8;
    d[9] = (porches.h_sync & 255) as u8;
    d[10] = (((porches.v_front & 15) << 4) | (porches.v_sync & 15)) as u8;
    d[11] = (((porches.h_front & 768) >> 2)
        | ((porches.h_sync & 768) >> 4)
        | ((porches.v_front & 48) >> 2)
        | ((porches.v_sync & 48) >> 4)) as u8;
    d[12] = ((w >> 2) & 255) as u8;
    d[13] = ((h >> 2) & 255) as u8;
    d[14] = ((((w >> 2) & 3840) >> 4) | (((h >> 2) & 3840) >> 8)) as u8;
    d[15] = 0; // HBorder
    d[16] = 0; // VBorder
    d[17] = ((if porches.h_polarity { 2 } else { 0 }) | (if porches.v_polarity { 4 } else { 0 }) | 8 | 16) as u8;
    d
}

fn fix_checksum(block: &mut [u8; 128]) {
    let sum: u32 = block[..127].iter().map(|&b| b as u32).sum::<u32>() & 0xff;
    block[127] = ((256 - sum) & 0xff) as u8;
}

/// Build EDID_OVERRIDE blocks (array of 128-byte blocks, index = registry
/// value name) adding `specs` to a monitor's original EDID. Mirrors the TS
/// generator / CRU layout exactly (parity test below pins the bytes).
pub fn build_override_blocks(orig_edid: &[u8], specs: &[TimingSpec]) -> Result<Vec<[u8; 128]>> {
    if orig_edid.len() < 128 || orig_edid.len() % 128 != 0 {
        return Err(Error::Validation(format!(
            "EDID length must be a multiple of 128 (got {})",
            orig_edid.len()
        )));
    }
    let mut base = [0u8; 128];
    base.copy_from_slice(&orig_edid[..128]);
    let mut orig_exts: Vec<[u8; 128]> = Vec::new();
    for chunk in orig_edid[128..].chunks_exact(128) {
        let mut b = [0u8; 128];
        b.copy_from_slice(chunk);
        orig_exts.push(b);
    }

    let pref: Vec<u8> = base[54..72].to_vec();
    let mut porches = unpack_porches(&pref);
    let pref_v_blank = pref[6] as u32 | (((pref[7] as u32) & 0x0f) << 8);
    porches.v_back = pref_v_blank.wrapping_sub(porches.v_front + porches.v_sync);
    porches.h_polarity = true;
    porches.v_polarity = true;

    let descriptors: Vec<[u8; 18]> = specs.iter().map(|s| build_timing_descriptor(s, &porches)).collect();

    // Place first timings into first non-timing, non-name descriptor slots.
    let mut placed = 0usize;
    for slot in 0..4 {
        if placed >= descriptors.len() {
            break;
        }
        let off = 54 + slot * 18;
        let head = [base[off], base[off + 1], base[off + 2], base[off + 3]];
        let is_timing = (head[0] as u32 | ((head[1] as u32) << 8)) != 0;
        let is_name = head[0] == 0 && head[1] == 0 && head[2] == 0 && (head[3] == 0xfc || head[3] == 0xff);
        if !is_timing && !is_name {
            base[off..off + 18].copy_from_slice(&descriptors[placed]);
            placed += 1;
        }
    }
    // Normalise dummy descriptors (CRU writes tag 0x10 instead of 0x11).
    for slot in 0..4 {
        let off = 54 + slot * 18;
        if base[off] == 0 && base[off + 1] == 0 && base[off + 2] == 0 && base[off + 3] == 0x11 {
            base[off + 3] = 0x10;
        }
    }

    // New CTA block carrying all custom timings (header only, no data blocks).
    let mut cta = [0u8; 128];
    cta[0] = 0x02;
    cta[1] = 0x03;
    cta[2] = 0x04;
    cta[3] = 0x00;
    for (i, d) in descriptors.iter().enumerate() {
        let off = 4 + i * 18;
        if off + 18 > 128 {
            return Err(Error::Validation("too many timings for one CTA block".into()));
        }
        cta[off..off + 18].copy_from_slice(d);
    }

    base[126] = base[126].wrapping_add(1);
    fix_checksum(&mut base);
    fix_checksum(&mut cta);

    let mut out = vec![base];
    out.extend(orig_exts);
    out.push(cta);
    Ok(out)
}

fn hex_list(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(",")
}

/// Render the Windows `.reg` fragment for the EDID_OVERRIDE key
/// (byte-identical line format to the TS `emit-reg` CLI output).
pub fn emit_reg(orig_edid: &[u8], enum_key_path: &str, specs: &[TimingSpec]) -> Result<String> {
    let blocks = build_override_blocks(orig_edid, specs)?;
    let mut lines = vec![
        "Windows Registry Editor Version 5.00".to_string(),
        String::new(),
        format!("[{enum_key_path}]"),
    ];
    for (i, b) in blocks.iter().enumerate() {
        lines.push(format!("\"{i}\"=hex:{}", hex_list(b)));
    }
    Ok(lines.join("\n") + "\n")
}

/// Parse a helper timing list `w:h:Hz[,w:h:Hz...]` with the §9.2 ranges.
pub fn parse_timings(spec: &str) -> Result<Vec<TimingSpec>> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let f: Vec<&str> = part.split(':').collect();
        if f.len() != 3 {
            return Err(Error::Validation(format!("timing '{part}' must be w:h:Hz")));
        }
        let num = |s: &str| s.trim().parse::<u32>().map_err(|_| Error::Validation(format!("bad number '{s}'")));
        let (w, h, hz) = (num(f[0])?, num(f[1])?, num(f[2])?);
        if !(64..=16384).contains(&w) || !(64..=16384).contains(&h) || !(24..=240).contains(&hz) {
            return Err(Error::Validation(format!("timing {w}x{h}@{hz} out of range")));
        }
        out.push(TimingSpec { width: w, height: h, refresh_milli_hz: hz * 1000 });
    }
    if out.len() > 4 {
        return Err(Error::Validation("at most 4 timings".into()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth_base() -> Vec<u8> {
        // Mirrors the oracle script: preferred timing + dummy/name/range slots.
        let mut base = vec![0u8; 128];
        base[..8].copy_from_slice(&[0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00]);
        let porches = Porches {
            h_front: 88, h_sync: 44, h_back: 148,
            v_front: 4, v_sync: 5, v_back: 36,
            h_polarity: true, v_polarity: true,
        };
        let pref = build_timing_descriptor(
            &TimingSpec { width: 1920, height: 1080, refresh_milli_hz: 60000 },
            &porches,
        );
        base[54..72].copy_from_slice(&pref);
        base[54 + 18 + 3] = 0x11; // dummy slot
        base[54 + 36..54 + 40].copy_from_slice(&[0x00, 0x00, 0x00, 0xfc]); // name slot
        base[54 + 40..54 + 47].copy_from_slice(b"LEDWALL");
        base[54 + 54..54 + 58].copy_from_slice(&[0x00, 0x00, 0x00, 0xfd]); // range slot
        base
    }

    fn unhex(s: &str) -> Vec<u8> {
        s.split(',').map(|x| u8::from_str_radix(x, 16).unwrap()).collect()
    }

    /// Golden parity vs TS oracle (edid_override.ts) frozen 2026-12-31:
    /// synthetic EDID + timings {1152x256@60, 2304x512@60}.
    #[test]
    fn golden_parity_with_ts_oracle() {
        let expected0 = unhex("00,ff,ff,ff,ff,ff,ff,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,02,3a,80,18,71,38,2d,40,58,2c,45,00,e0,0e,11,00,00,1e,1b,0a,80,18,41,00,2d,10,58,2c,45,00,20,40,10,00,00,1e,00,00,00,fc,4c,45,44,57,41,4c,4c,00,00,00,00,00,00,00,bc,21,00,18,91,00,2d,20,58,2c,45,00,40,80,20,00,00,1e,01,08");
        let expected1 = unhex("02,03,04,00,1b,0a,80,18,41,00,2d,10,58,2c,45,00,20,40,10,00,00,1e,bc,21,00,18,91,00,2d,20,58,2c,45,00,40,80,20,00,00,1e,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,cb");
        assert_eq!(expected0.len(), 128);
        assert_eq!(expected1.len(), 128);
        let specs = [
            TimingSpec { width: 1152, height: 256, refresh_milli_hz: 60000 },
            TimingSpec { width: 2304, height: 512, refresh_milli_hz: 60000 },
        ];
        let blocks = build_override_blocks(&synth_base(), &specs).unwrap();
        assert_eq!(blocks.len(), 2);
        for (i, (actual, expected)) in blocks.iter().zip([&expected0, &expected1].iter()).enumerate() {
            if actual[..] != expected[..] {
                let pos = actual.iter().zip(expected.iter()).position(|(x, y)| x != y);
                panic!(
                    "golden block{i} mismatch (expected len {}, actual len {}), first diff at {pos:?}\nactual:   {}\nexpected: {}",
                    expected.len(),
                    actual.len(),
                    super::hex_list(actual),
                    super::hex_list(expected)
                );
            }
        }
    }

    #[test]
    fn checksums_are_zero_sum() {
        let specs = parse_timings("2304:512:60").unwrap();
        for b in build_override_blocks(&synth_base(), &specs).unwrap() {
            assert_eq!(b.iter().map(|&x| x as u32).sum::<u32>() & 0xff, 0);
        }
    }

    #[test]
    fn emit_reg_shape() {
        let specs = parse_timings("1152:256:60,2304:512:60").unwrap();
        let reg = emit_reg(&synth_base(), r"HKEY_LOCAL_MACHINE\SYSTEM\X\EDID_OVERRIDE", &specs).unwrap();
        assert!(reg.starts_with("Windows Registry Editor Version 5.00\n\n[HKEY_LOCAL_MACHINE\\SYSTEM\\X\\EDID_OVERRIDE]\n\"0\"=hex:"));
        assert!(reg.contains("\n\"1\"=hex:02,03,04,00,"));
    }

    #[test]
    fn timing_parse_ranges() {
        assert!(parse_timings("2304:512:60").is_ok());
        assert!(parse_timings("10:512:60").is_err());
        assert!(parse_timings("2304:512:999").is_err());
        assert!(parse_timings("a:b:c").is_err());
        assert!(parse_timings("1:2:3,4:5:6,7:8:9,10:11:12,13:14:15").is_err());
    }

    #[test]
    fn rejects_bad_edid_length() {
        assert!(build_override_blocks(&vec![0u8; 100], &[]).is_err());
    }
}
