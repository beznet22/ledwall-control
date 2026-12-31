//! Cabinet catalogue (ARCH §7.2, D6): verified seed + flagged market sizes,
//! generated arrangement presets, resolution always computed — never assumed.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CabinetModel {
    pub id: String,
    pub name: String,
    pub width_px: u32,
    pub height_px: u32,
    /// False = seeded market size, unconfirmed against the user's cabinets.
    pub verified: bool,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutPreset {
    pub id: String,
    pub cabinet_model_id: String,
    pub cols: u32,
    pub rows: u32,
    #[serde(default)]
    pub favourite: bool,
}

impl LayoutPreset {
    /// Screen pixels = arrangement × cabinet size (D5: the processor's
    /// stored calculator, mirrored).
    pub fn screen_size(&self, model: &CabinetModel) -> (u32, u32) {
        (self.cols * model.width_px, self.rows * model.height_px)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Catalogue {
    pub cabinet_models: Vec<CabinetModel>,
    pub presets: Vec<LayoutPreset>,
}

/// Generate arrangement presets for a cabinet model from cols×rows grids
/// (ARCH §7.2 generated grids; favourites pinned by the caller via ids).
pub fn generate_presets(model: &CabinetModel, grids: &[(u32, u32)]) -> Vec<LayoutPreset> {
    grids
        .iter()
        .map(|&(cols, rows)| LayoutPreset {
            id: format!("{}-{cols}x{rows}", model.id),
            cabinet_model_id: model.id.clone(),
            cols,
            rows,
            favourite: false,
        })
        .collect()
}

impl Catalogue {
    pub fn model(&self, id: &str) -> Option<&CabinetModel> {
        self.cabinet_models.iter().find(|m| m.id == id)
    }

    pub fn preset(&self, id: &str) -> Option<&LayoutPreset> {
        self.presets.iter().find(|p| p.id == id)
    }

    /// (preset, model, screen w/h) for a preset id.
    pub fn resolve(&self, preset_id: &str) -> Option<(&LayoutPreset, &CabinetModel, (u32, u32))> {
        let p = self.preset(preset_id)?;
        let m = self.model(&p.cabinet_model_id)?;
        Some((p, m, p.screen_size(m)))
    }

    /// Seed catalogue: the verified 128×256 cabinet behind every layout run
    /// so far (18×2 = 2304×512, 9×1 = 1152×256), generated arrangement
    /// favourites, plus common market sizes flagged unverified (D6).
    pub fn seed() -> Self {
        let verified = CabinetModel {
            id: "aowe-f500-128x256".into(),
            name: "AOWE F500 class (128×256)".into(),
            width_px: 128,
            height_px: 256,
            verified: true,
            source: "led-l2-protocols: 18x2=2304x512, 9x1=1152x256 (setup custom-grid formula)".into(),
        };
        let market = [
            ("market-128x128", 128, 128),
            ("market-256x256", 256, 256),
            ("market-256x128", 256, 128),
            ("market-192x192", 192, 192),
        ];
        let mut models = vec![verified];
        for (id, w, h) in market {
            models.push(CabinetModel {
                id: id.into(),
                name: format!("Market {w}×{h} (unverified)"),
                width_px: w,
                height_px: h,
                verified: false,
                source: "common market cabinet size — confirm against cabinet/NovaLCT before use".into(),
            });
        }
        let mut presets = Vec::new();
        for (suffix, cols, rows, fav) in [
            ("1x1", 1, 1, true),
            ("9x1", 9, 1, true),
            ("18x1", 18, 1, true),
            ("9x2", 9, 2, true),
            ("18x2", 18, 2, true),
        ] {
            presets.push(LayoutPreset {
                id: format!("aowe128-{suffix}"),
                cabinet_model_id: "aowe-f500-128x256".into(),
                cols,
                rows,
                favourite: fav,
            });
        }
        Catalogue { cabinet_models: models, presets }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_resolves_known_layouts() {
        let c = Catalogue::seed();
        let (_, _, wh) = c.resolve("aowe128-18x2").unwrap();
        assert_eq!(wh, (2304, 512));
        let (_, _, wh) = c.resolve("aowe128-9x1").unwrap();
        assert_eq!(wh, (1152, 256));
        let (_, _, wh) = c.resolve("aowe128-1x1").unwrap();
        assert_eq!(wh, (128, 256));
    }

    #[test]
    fn market_models_are_flagged_unverified() {
        let c = Catalogue::seed();
        let m = c.model("market-256x256").unwrap();
        assert!(!m.verified);
        assert!(m.source.contains("confirm"));
        assert!(c.model("aowe-f500-128x256").unwrap().verified);
    }

    #[test]
    fn generated_preset_calculates() {
        let c = Catalogue::seed();
        let model = c.model("aowe-f500-128x256").unwrap().clone();
        let p = LayoutPreset { id: "custom".into(), cabinet_model_id: model.id.clone(), cols: 4, rows: 3, favourite: false };
        assert_eq!(p.screen_size(&model), (512, 768));
    }
}
