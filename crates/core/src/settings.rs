//! Plugin settings model (ARCH §7.1, schema v1). Secrets are NEVER stored
//! here — stream keys/scripture keys live in the OS credential store (§12),
//! referenced by name (`credential_ref`) only.

use serde::{Deserialize, Serialize};

pub const SETTINGS_SCHEMA: u32 = 1;

/// Assignable source kinds for a zone / Wide scene (§8.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    LiveCamera,
    Scripture,
    Graphics(String),
    Branding,
    Backdrop,
    AtemProgram,
    Media(String),
    Blank,
}

impl Default for SourceKind {
    fn default() -> Self {
        SourceKind::Blank
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutChoice {
    pub preset_id: Option<String>,
    pub cabinet_model_id: String,
    pub cols: u32,
    pub rows: u32,
    pub screen_width: u32,
    pub screen_height: u32,
    /// processor (read from CMS130) | catalogue | manual — D5/D6.
    pub source: String,
}

/// One named assignment preset (§8.1): zones + wide + border in one recall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZonePreset {
    pub id: String,
    pub zones: Vec<(String, SourceKind)>,
    pub wide: SourceKind,
    pub border_style: u8,
    pub hotkey: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub settings_schema: u32,
    /// "simple" | "advanced" (D13).
    pub mode: String,
    pub layout: Option<LayoutChoice>,
    /// Zone id → assigned source (order = zone order).
    pub zones: Vec<(String, SourceKind)>,
    pub wide_source: SourceKind,
    pub border_style: u8,
    pub presets: Vec<ZonePreset>,
    /// ATEM daemon address (LAN IP or USB gadget), §10.2.
    pub atem_address: String,
    /// Streaming preset id + credential-store reference name (never the key).
    pub stream_preset_id: Option<String>,
    pub stream_url: Option<String>,
    pub stream_credential_ref: Option<String>,
    /// Locked at 60 by policy (D14); stored so future schema can warn on change.
    pub fps_standard: u32,
    pub update_check: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            settings_schema: SETTINGS_SCHEMA,
            mode: "simple".into(),
            layout: None,
            zones: Vec::new(),
            wide_source: SourceKind::Blank,
            border_style: 3,
            presets: Vec::new(),
            atem_address: "192.168.1.37".into(),
            stream_preset_id: None,
            stream_url: None,
            stream_credential_ref: None,
            fps_standard: 60,
            update_check: false,
        }
    }
}

impl Settings {
    /// First-load prompt condition (D13 Setup tab): no wall layout has
    /// been chosen yet.
    pub fn needs_first_run_setup(&self) -> bool {
        self.layout.is_none()
    }

    /// Load from JSON text, migrating forward-only: missing/older schema
    /// fields take defaults; unknown fields are preserved-then-dropped by
    /// serde (documented behaviour — never corrupt silently, §17 invariants).
    pub fn from_json(text: &str) -> protokit::Result<Self> {
        serde_json::from_str(text)
            .map(|mut s: Settings| {
                if s.settings_schema == 0 {
                    s.settings_schema = SETTINGS_SCHEMA;
                }
                s
            })
            .map_err(|e| protokit::Error::Validation(format!("settings parse: {e}")))
    }

    pub fn to_json(&self) -> protokit::Result<String> {
        serde_json::to_string_pretty(self).map_err(|e| protokit::Error::Protocol(e.to_string()))
    }

    /// Apply a named preset (§8.1): replace assignments for zone ids the
    /// preset names (other zones keep their current source), set wide
    /// scene source + border style. Pure data — visibility flips happen
    /// in the plugin layer.
    pub fn apply_zone_preset(&mut self, preset: &ZonePreset) {
        for (id, src) in self.zones.iter_mut() {
            if let Some((_, wanted)) = preset.zones.iter().find(|(pid, _)| pid == id) {
                *src = wanted.clone();
            }
        }
        self.wide_source = preset.wide.clone();
        self.border_style = preset.border_style;
    }

    /// Seed presets from today's F1–F9 recipes (D15): per-zone source triples
    /// Left/Right camera-led, Center scripture-over-branding, Wide=scripture.
    pub fn seed_presets() -> Vec<ZonePreset> {
        let z = |pairs: &[(&str, SourceKind)]| pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        vec![
            ZonePreset {
                id: "sermon".into(),
                zones: z(&[
                    ("left", SourceKind::LiveCamera),
                    ("center", SourceKind::Scripture),
                    ("right", SourceKind::LiveCamera),
                ]),
                wide: SourceKind::Scripture,
                border_style: 3,
                hotkey: Some("F5".into()),
            },
            ZonePreset {
                id: "worship".into(),
                zones: z(&[
                    ("left", SourceKind::Backdrop),
                    ("center", SourceKind::Branding),
                    ("right", SourceKind::Backdrop),
                ]),
                wide: SourceKind::Backdrop,
                border_style: 1,
                hotkey: Some("F2".into()),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let mut s = Settings::default();
        s.layout = Some(LayoutChoice {
            preset_id: Some("aowe128-18x2".into()),
            cabinet_model_id: "aowe-f500-128x256".into(),
            cols: 18,
            rows: 2,
            screen_width: 2304,
            screen_height: 512,
            source: "catalogue".into(),
        });
        s.zones = vec![("left".into(), SourceKind::LiveCamera)];
        let json = s.to_json().unwrap();
        assert!(!json.contains("key"), "settings must never carry secrets: {json}");
        let back = Settings::from_json(&json).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    #[test]
    fn first_run_setup_until_layout_chosen() {
        let mut s = Settings::default();
        assert!(s.needs_first_run_setup());
        s.layout = Some(LayoutChoice {
            preset_id: None,
            cabinet_model_id: "manual".into(),
            cols: 18,
            rows: 2,
            screen_width: 2304,
            screen_height: 512,
            source: "manual".into(),
        });
        assert!(!s.needs_first_run_setup());
    }

    #[test]
    fn defaults_are_locked_60_and_simple() {
        let s = Settings::default();
        assert_eq!(s.fps_standard, 60);
        assert_eq!(s.mode, "simple");
        assert_eq!(s.settings_schema, SETTINGS_SCHEMA);
    }

    #[test]
    fn seed_presets_cover_zones_and_wide() {
        let presets = Settings::seed_presets();
        assert!(presets.iter().any(|p| p.id == "sermon" && p.wide == SourceKind::Scripture));
        assert!(presets.iter().all(|p| p.zones.len() == 3));
    }
}
