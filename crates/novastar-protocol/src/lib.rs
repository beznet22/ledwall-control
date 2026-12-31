//! NovaStar CMS130 control-link protocol — clean-room reimplementation
//! (ARCH §11, Appendix E.4) from golden vectors frozen out of the TS
//! `@novastar/*` paths in led-l2-protocols (`test_topology.ts`, `core/*`).
//!
//! STATUS (M0): layout model + offline plan computation implemented and
//! unit-tested (cabinet addressing mirrors `getScreenCabinets` semantics:
//! zero-based sender/port/card with grid column/row + absolute pixels).
//! Wire encoding (`encodeScreenConfig` byte parity) lands when the
//! `.scr` golden vectors are frozen against the TS codec — no bytes are
//! guessed here.

use protokit::{Error, Result};

/// One physical cabinet address in a layout (mirrors TS `ScreenCabinet`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenCabinet {
    pub sender: u8,
    pub port: u8,
    pub card: u8,
    pub column: u32,
    pub row: u32,
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// A simple rectangular screen: `cols × rows` cabinets on one sender/port
/// chain (the M0 test layouts in `test_topology.ts` are all of this form).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridLayout {
    pub cols: u32,
    pub rows: u32,
    pub cabinet_width: u32,
    pub cabinet_height: u32,
    pub sender: u8,
    pub port: u8,
}

impl GridLayout {
    pub fn screen_size(&self) -> (u32, u32) {
        (self.cols * self.cabinet_width, self.rows * self.cabinet_height)
    }

    /// Cabinets in layout order (row-major from top-left), card index
    /// sequential along the chain — the addressing `plan` uses offline.
    pub fn cabinets(&self) -> Vec<ScreenCabinet> {
        let mut out = Vec::with_capacity((self.cols * self.rows) as usize);
        let mut card = 0u8;
        for row in 0..self.rows {
            for col in 0..self.cols {
                out.push(ScreenCabinet {
                    sender: self.sender,
                    port: self.port,
                    card,
                    column: col,
                    row,
                    left: col * self.cabinet_width,
                    top: row * self.cabinet_height,
                    width: self.cabinet_width,
                    height: self.cabinet_height,
                });
                card = card.wrapping_add(1);
            }
        }
        out
    }

    /// Offline topology plan (mirrors `test_topology.ts plan --layout chain`):
    /// describes the layout without touching USB hardware. `.scr` byte
    /// encoding is the pending codec port (returns empty + flag until then).
    pub fn plan(&self, name: &str) -> TopologyPlan {
        let cabinets = self.cabinets();
        TopologyPlan {
            name: name.to_string(),
            layout: *self,
            cabinets,
            scr_bytes: Vec::new(),
            scr_bytes_frozen: false,
        }
    }
}

/// Result of an offline plan. `scr_bytes_frozen=false` until the codec
/// port lands — callers must not treat empty bytes as a real `.scr`.
#[derive(Debug, Clone, PartialEq)]
pub struct TopologyPlan {
    pub name: String,
    pub layout: GridLayout,
    pub cabinets: Vec<ScreenCabinet>,
    pub scr_bytes: Vec<u8>,
    pub scr_bytes_frozen: bool,
}

/// chain layout: `n` cards left-to-right on sender0:port0, 128×256 each
/// (the AOWE F500 test shape from `test_topology.ts`).
pub fn chain_layout(n: u32) -> GridLayout {
    GridLayout { cols: n, rows: 1, cabinet_width: 128, cabinet_height: 256, sender: 0, port: 0 }
}

/// offset probe layout: a single 128×256 card placed at (x, y) on a 1×1
/// screen — mirrors `test_topology.ts` offset-x (x=128) / offset-y (y=256)
/// canvas-position probes. Returns the one cabinet + screen size.
pub fn offset_layout(x: u32, y: u32) -> (GridLayout, ScreenCabinet) {
    let layout = GridLayout { cols: 1, rows: 1, cabinet_width: 128, cabinet_height: 256, sender: 0, port: 0 };
    let cab = ScreenCabinet {
        sender: 0,
        port: 0,
        card: 0,
        column: 0,
        row: 0,
        left: x,
        top: y,
        width: 128,
        height: 256,
    };
    (layout, cab)
}

/// Control-link session placeholder: live read/write lands with the
/// Phase 0 codec freeze + supervised hardware tests (§11.2).
#[derive(Debug)]
pub struct NovaStarSession;

impl NovaStarSession {
    pub fn read_screen_config(&mut self) -> Result<GridLayout> {
        Err(Error::NotImplemented("novastar screen-config read (awaiting codec freeze)"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_wall_layout_is_36_cards_2304x512() {
        let l = GridLayout { cols: 18, rows: 2, cabinet_width: 128, cabinet_height: 256, sender: 0, port: 0 };
        assert_eq!(l.screen_size(), (2304, 512));
        let cabs = l.cabinets();
        assert_eq!(cabs.len(), 36);
        assert_eq!(cabs[0], ScreenCabinet { sender: 0, port: 0, card: 0, column: 0, row: 0, left: 0, top: 0, width: 128, height: 256 });
        assert_eq!(cabs[35].column, 17);
        assert_eq!(cabs[35].row, 1);
        assert_eq!(cabs[35].left, 17 * 128);
        assert_eq!(cabs[35].top, 256);
    }

    #[test]
    fn chain_plan_matches_oracle_shape() {
        // Oracle: test_topology.ts plan --layout chain --n 1 →
        // "1 card(s) on sender0:port0; grid 1x1; k0@x0,y0", 587-byte .scr
        // (bytes pending codec port; geometry must match now).
        let plan = chain_layout(1).plan("p0_chain_n1");
        assert_eq!(plan.cabinets.len(), 1);
        assert_eq!(plan.cabinets[0].left, 0);
        assert_eq!(plan.cabinets[0].top, 0);
        assert!(!plan.scr_bytes_frozen);
        let plan3 = chain_layout(3).plan("p0_chain_n3");
        assert_eq!(plan3.cabinets.len(), 3);
        assert_eq!(plan3.cabinets[2].left, 256);
    }

    #[test]
    fn offset_probes_match_oracle_shapes() {
        // Oracle: test_topology.ts offset-x = one card at X=128 on 1x1 screen;
        // offset-y = one card at Y=256. Geometry only (bytes pending codec).
        let (_, cabx) = offset_layout(128, 0);
        assert_eq!((cabx.left, cabx.top, cabx.card), (128, 0, 0));
        let (_, ceny) = offset_layout(0, 256);
        assert_eq!((ceny.left, ceny.top), (0, 256));
    }

    #[test]
    fn live_ops_are_honestly_unimplemented() {
        let mut s = NovaStarSession;
        assert!(matches!(s.read_screen_config(), Err(Error::NotImplemented(_))));
    }
}
