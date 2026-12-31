//! Zone partitioning (ARCH §7.3): tile screen width into ~768 px zones.

/// One horizontal span of the canvas belonging to a zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneSpan {
    pub index: usize,
    pub x: u32,
    pub width: u32,
}

/// Partition `width` into equal zones targeting ~768 px each:
/// `count = max(1, round(width/768))`, remainder absorbed by the last zone
/// (2304 → 3×768 exactly; other widths split as evenly as possible).
pub fn partition_zones(width: u32) -> Vec<ZoneSpan> {
    if width == 0 {
        return Vec::new();
    }
    let count = ((width as f64 / 768.0).round() as usize).max(1);
    let base = width / count as u32;
    let mut spans = Vec::with_capacity(count);
    let mut x = 0u32;
    for i in 0..count {
        let w = if i + 1 == count { width - x } else { base };
        spans.push(ZoneSpan { index: i, x, width: w });
        x += w;
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_wall_is_three_768_zones() {
        assert_eq!(
            partition_zones(2304),
            vec![
                ZoneSpan { index: 0, x: 0, width: 768 },
                ZoneSpan { index: 1, x: 768, width: 768 },
                ZoneSpan { index: 2, x: 1536, width: 768 },
            ]
        );
    }

    #[test]
    fn covers_width_exactly() {
        for w in [128u32, 1152, 1920, 2500, 3840] {
            let spans = partition_zones(w);
            let total: u32 = spans.iter().map(|s| s.width).sum();
            assert_eq!(total, w, "width {w}");
            assert_eq!(spans.first().unwrap().x, 0);
            for pair in spans.windows(2) {
                assert_eq!(pair[0].x + pair[0].width, pair[1].x);
            }
        }
    }

    #[test]
    fn zero_width_is_empty() {
        assert!(partition_zones(0).is_empty());
    }
}
