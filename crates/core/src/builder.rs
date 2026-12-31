//! Profile builder primitives (ARCH §8.2): render `basic.ini` from the
//! canonical template by overriding identity + video section for the
//! calculated screen size at the locked 60 fps (D14). All other sections
//! (output/audio/hotkeys seeding) pass through untouched, mirroring the
//! TS setup app's template-copy behaviour.

/// Override [General] Name and [Video] dimensions/fps in an ini template.
/// Missing keys are appended at the end of their section.
pub fn render_basic_ini(template: &str, profile_name: &str, width: u32, height: u32) -> String {
    // OBS writes basic.ini with a UTF-8 BOM; strip it or the first
    // section header ([General]) is not recognised.
    let template = template.strip_prefix('\u{FEFF}').unwrap_or(template);
    let video: [(&str, String); 7] = [
        ("BaseCX", width.to_string()),
        ("BaseCY", height.to_string()),
        ("OutputCX", width.to_string()),
        ("OutputCY", height.to_string()),
        ("FPSCommon", "60".into()),
        ("FPSNum", "60".into()),
        ("FPSDen", "1".into()),
    ];
    let mut out: Vec<String> = Vec::new();
    let mut section = String::new();
    let mut seen_video: Vec<&str> = Vec::new();
    let mut seen_name = false;

    let flush_missing_video = |out: &mut Vec<String>, seen: &Vec<&str>| {
        for (k, v) in &video {
            if !seen.contains(k) {
                out.push(format!("{k}={v}"));
            }
        }
    };

    for raw in template.lines() {
        let line = raw.trim_end();
        if line.starts_with('[') && line.ends_with(']') {
            if section == "Video" {
                flush_missing_video(&mut out, &seen_video);
            }
            section = line[1..line.len() - 1].to_string();
            out.push(line.to_string());
            continue;
        }
        let mut replaced = false;
        if let Some((k, _)) = line.split_once('=') {
            let key = k.trim();
            if section == "General" && key == "Name" {
                out.push(format!("Name={profile_name}"));
                seen_name = true;
                replaced = true;
            } else if section == "Video" {
                if let Some((_, v)) = video.iter().find(|(vk, _)| *vk == key) {
                    out.push(format!("{key}={v}"));
                    seen_video.push(video.iter().find(|(vk, _)| *vk == key).map(|x| x.0).unwrap_or(key));
                    replaced = true;
                }
            }
        }
        if !replaced {
            out.push(line.to_string());
        }
    }
    if section == "Video" {
        flush_missing_video(&mut out, &seen_video);
    }
    if !seen_name {
        // Template without [General] Name: prepend a General section.
        out.insert(0, format!("Name={profile_name}"));
        out.insert(0, "[General]".to_string());
    }
    out.join("\n") + "\n"
}

/// Pure build plan consumed by the OBS-facing generator (§8.2):
/// canvas size, zone spans + assignments, wide scene, border.
/// No OBS JSON is produced here — that layer is validated against the
/// canonical manifest in the Phase 0 builder spike (post-service).
#[derive(Debug, Clone, PartialEq)]
pub struct BuilderPlan {
    pub profile_name: String,
    pub collection_name: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub zones: Vec<PlannedZone>,
    pub wide_source: crate::settings::SourceKind,
    pub border_style: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedZone {
    pub id: String,
    pub x: u32,
    pub width: u32,
    pub source: crate::settings::SourceKind,
}

/// Zone ids by position (left/center/right…, then zone-<n> beyond three).
fn zone_id(index: usize) -> String {
    match index {
        0 => "left".into(),
        1 => "center".into(),
        2 => "right".into(),
        _ => format!("zone{}", index + 1),
    }
}

/// Build the plan for a layout + assignments. Zones are partitioned from
/// the screen width (§7.3); assignments missing for a zone default Blank.
pub fn build_plan(
    width: u32,
    height: u32,
    assignments: &[(String, crate::settings::SourceKind)],
    wide_source: crate::settings::SourceKind,
    border_style: u8,
) -> BuilderPlan {
    let spans = crate::zones::partition_zones(width);
    let zones = spans
        .iter()
        .map(|s| {
            let id = zone_id(s.index);
            let source = assignments
                .iter()
                .find(|(aid, _)| *aid == id)
                .map(|(_, src)| src.clone())
                .unwrap_or(crate::settings::SourceKind::Blank);
            PlannedZone { id, x: s.x, width: s.width, source }
        })
        .collect();
    BuilderPlan {
        profile_name: format!("LED_Wall_{width}x{height}"),
        collection_name: format!("LED_{width}x{height}_Wall"),
        width,
        height,
        fps: 60,
        zones,
        wide_source,
        border_style,
    }
}

// ---------------------------------------------------------------------------
// Collection generation (template-transform, ARCH §8.2 / App. A §12.1):
// transforms the canonical fixed manifest into a generated collection for
// an arbitrary BuilderPlan (zone count may differ from the template's 3;
// zone scenes are cloned from prototypes with fresh deterministic uuids).
// OBS load-validation of the output is the post-service spike gate — this
// layer is exercised here against the real canonical fixture.
// ---------------------------------------------------------------------------

use protokit::{Error, Result};
use serde_json::{json, Value};

/// Template source name for an assignable kind (v0.1 set).
fn template_source_name(kind: &crate::settings::SourceKind) -> Option<String> {
    use crate::settings::SourceKind as K;
    Some(match kind {
        K::LiveCamera => "Camera".into(),
        K::Scripture => "Scripture".into(),
        K::Branding => "Branding Video".into(),
        K::Backdrop => "Backdrop Video".into(),
        K::Graphics(id) | K::Media(id) => id.clone(),
        K::AtemProgram => "ATEM".into(),
        K::Blank => return None,
    })
}

/// Deterministic pseudo-uuid from a seed string (FNV-1a expanded) —
/// generated scenes only need uniqueness within the collection.
fn pseudo_uuid(seed: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in seed.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let mut bytes = [0u8; 16];
    let mut x = h;
    for i in 0..16 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        bytes[i] = (x & 0xff) as u8;
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn scene_sources_mut<'a>(root: &'a mut Value) -> Result<&'a mut Vec<Value>> {
    root.get_mut("sources")
        .and_then(|v| v.as_array_mut())
        .ok_or_else(|| Error::Validation("template has no sources array".into()))
}

fn find_scene_mut<'a>(sources: &'a mut [Value], name: &str) -> Result<&'a mut Value> {
    sources
        .iter_mut()
        .find(|s| s.get("name").and_then(|v| v.as_str()) == Some(name) && s.get("id").and_then(|v| v.as_str()) == Some("scene"))
        .ok_or_else(|| Error::NotFound(format!("scene '{name}' not in template")))
}

fn scene_items_mut(scene: &mut Value) -> Result<&mut Vec<Value>> {
    scene
        .get_mut("settings")
        .and_then(|s| s.get_mut("items"))
        .and_then(|i| i.as_array_mut())
        .ok_or_else(|| Error::Validation("scene has no settings.items".into()))
}

/// Find an item template by source name across all template scenes.
fn find_item_template(root: &Value, source_name: &str) -> Option<Value> {
    let sources = root.get("sources")?.as_array()?;
    for s in sources {
        if s.get("id").and_then(|v| v.as_str()) != Some("scene") {
            continue;
        }
        if let Some(items) = s.get("settings").and_then(|st| st.get("items")).and_then(|i| i.as_array()) {
            if let Some(it) = items.iter().find(|i| i.get("name").and_then(|v| v.as_str()) == Some(source_name)) {
                return Some(it.clone());
            }
        }
    }
    None
}

/// Generate the collection JSON for `plan` from the canonical template.
pub fn generate_collection(template: &str, plan: &BuilderPlan) -> Result<String> {
    let mut root: Value = serde_json::from_str(template)
        .map_err(|e| Error::Validation(format!("template parse: {e}")))?;

    // Collection identity + current scene.
    root["name"] = json!(plan.collection_name);
    root["current_scene"] = json!("Main Service");

    // Zone scene prototypes (canonical names); fall back to Left Zone.
    let zone_names = ["Left Zone", "Center Zone", "Right Zone"];
    let prototypes: Vec<Value> = {
        let sources = root.get("sources").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        zone_names
            .iter()
            .map(|n| sources.iter().find(|s| s.get("name").and_then(|v| v.as_str()) == Some(*n)).cloned())
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| Error::NotFound("template zone scenes missing".into()))?
    };
    let left_proto = prototypes[0].clone();

    // Non-scene source names present in the template (for validation).
    let plain_sources: Vec<String> = root
        .get("sources")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter(|s| s.get("id").and_then(|v| v.as_str()) != Some("scene"))
                .filter_map(|s| s.get("name").and_then(|v| v.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default();

    // Build generated zone scenes.
    let wanted_zone_sources = ["Camera", "Scripture", "Branding Video", "Backdrop Video"];
    let mut generated: Vec<Value> = Vec::new();
    for (i, zone) in plan.zones.iter().enumerate() {
        let proto = prototypes.get(i).unwrap_or(&left_proto);
        let mut scene = proto.clone();
        let scene_name = match zone.id.as_str() {
            "left" => "Left Zone".to_string(),
            "center" => "Center Zone".to_string(),
            "right" => "Right Zone".to_string(),
            other => format!("Zone {}", other.trim_start_matches("zone")),
        };
        scene["name"] = json!(scene_name);
        scene["uuid"] = json!(pseudo_uuid(&format!("{}:{}", plan.collection_name, scene_name)));
        // Strip baked hotkeys from clones (plugin registers its own, §8.3);
        // originals at canonical positions keep theirs via proto choice below.
        if plan.width != 2304 || plan.zones.len() != 3 {
            if let Some(hk) = scene.get_mut("hotkeys") {
                *hk = json!({});
            }
        }
        let assigned_name = template_source_name(&zone.source);
        if let Some(ref an) = assigned_name {
            if !plain_sources.contains(an) {
                return Err(Error::Validation(format!(
                    "assigned source '{an}' not in template sources (v0.1 supports: {plain_sources:?})"
                )));
            }
        }
        {
            let items = scene_items_mut(&mut scene)?;
            // Ensure every wanted source has an item (clone from elsewhere in template).
            for want in wanted_zone_sources {
                if !items.iter().any(|it| it.get("name").and_then(|v| v.as_str()) == Some(want)) {
                    if let Some(mut tmpl) = find_item_template(&root, want) {
                        let next_id = items.iter().filter_map(|it| it.get("id").and_then(|v| v.as_u64())).max().unwrap_or(0) + 1;
                        tmpl["id"] = json!(next_id);
                        items.push(tmpl);
                    }
                }
            }
            let bw = (zone.width.saturating_sub(24)).max(1);
            let bh = (plan.height.saturating_sub(24)).max(1);
            for it in items.iter_mut() {
                let nm = it.get("name").and_then(|v| v.as_str()).unwrap_or("");
                it["visible"] = json!(Some(nm) == assigned_name.as_deref());
                it["bounds"] = json!({"x": bw, "y": bh});
                it["pos"] = json!({"x": 12, "y": 12});
            }
        }
        generated.push(scene);
    }

    // Replace the template's zone scenes with the generated set.
    {
        let sources = scene_sources_mut(&mut root)?;
        let first_zone_idx = sources
            .iter()
            .position(|s| s.get("name").and_then(|v| v.as_str()) == Some(zone_names[0]))
            .ok_or_else(|| Error::NotFound("Left Zone not in template".into()))?;
        sources.retain(|s| {
            let n = s.get("name").and_then(|v| v.as_str()).unwrap_or("");
            !zone_names.contains(&n)
        });
        for (off, g) in generated.iter().enumerate() {
            sources.insert(first_zone_idx + off, g.clone());
        }
        // scene_order: swap the three zone entries for generated names.
        if let Some(order) = root.get_mut("scene_order").and_then(|v| v.as_array_mut()) {
            let gen_names: Vec<String> = generated
                .iter()
                .map(|g| g.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string())
                .collect();
            let mut out: Vec<Value> = Vec::new();
            let mut inserted = false;
            for e in order.iter() {
                let n = e.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if zone_names.contains(&n) {
                    if !inserted {
                        for gn in &gen_names {
                            out.push(json!({"name": gn}));
                        }
                        inserted = true;
                    }
                } else {
                    out.push(e.clone());
                }
            }
            *order = out;
        }
    }

    // Main Service: zone items at plan x positions + locked Border Frame.
    {
        let sources = scene_sources_mut(&mut root)?;
        // Capture prototypes before borrowing issues.
        let main_items_proto: Vec<Value> = {
            let main = find_scene_mut(sources, "Main Service")?;
            scene_items_mut(main)?.clone()
        };
        let border_item = main_items_proto
            .iter()
            .find(|it| it.get("name").and_then(|v| v.as_str()) == Some("Border Frame"))
            .cloned()
            .ok_or_else(|| Error::NotFound("Border Frame item in Main Service".into()))?;
        let zone_item_proto = main_items_proto
            .iter()
            .find(|it| it.get("name").and_then(|v| v.as_str()) == Some("Left Zone"))
            .cloned()
            .ok_or_else(|| Error::NotFound("Left Zone item in Main Service".into()))?;
        let gen_names: Vec<(String, String)> = generated
            .iter()
            .map(|g| {
                (
                    g.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    g.get("uuid").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                )
            })
            .collect();
        let main = find_scene_mut(sources, "Main Service")?;
        let items = scene_items_mut(main)?;
        items.clear();
        for (idx, ((name, uuid), zone)) in gen_names.iter().zip(plan.zones.iter()).enumerate() {
            let mut it = zone_item_proto.clone();
            it["name"] = json!(name);
            it["source_uuid"] = json!(uuid);
            it["id"] = json!((idx + 1) as u64);
            it["visible"] = json!(true);
            it["locked"] = json!(false);
            it["pos"] = json!({"x": zone.x, "y": 0});
            it["bounds_type"] = json!(0);
            items.push(it);
        }
        let mut b = border_item;
        b["id"] = json!((plan.zones.len() + 1) as u64);
        items.push(b);
    }

    // Wide Video: wide assignment visibility (+ ensure Scripture/Camera items exist).
    {
        let wide_name = template_source_name(&plan.wide_source);
        // Pre-clone item templates (root is mutably borrowed below).
        let scripture_tmpl = find_item_template(&root, "Scripture");
        let camera_tmpl = find_item_template(&root, "Camera");
        let sources = scene_sources_mut(&mut root)?;
        let wide = find_scene_mut(sources, "Wide Video")?;
        let items = scene_items_mut(wide)?;
        let wide_map: [(&str, &str); 4] = [
            ("Backdrop Video", "Full Wall Loop"),
            ("Branding Video", "Center Video"),
            ("Scripture", "Scripture"),
            ("Camera", "Camera"),
        ];
        for want in ["Scripture", "Camera"] {
            if !items.iter().any(|it| it.get("name").and_then(|v| v.as_str()) == Some(want)) {
                let precloned = match want {
                    "Scripture" => &scripture_tmpl,
                    _ => &camera_tmpl,
                };
                if let Some(mut tmpl) = precloned.clone() {
                    let next_id = items.iter().filter_map(|it| it.get("id").and_then(|v| v.as_u64())).max().unwrap_or(0) + 1;
                    tmpl["id"] = json!(next_id);
                    tmpl["bounds_type"] = json!(1);
                    tmpl["visible"] = json!(false);
                    items.push(tmpl);
                }
            }
        }
        let bw = (plan.width.saturating_sub(24)).max(1);
        let bh = (plan.height.saturating_sub(24)).max(1);
        for it in items.iter_mut() {
            let nm = it.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if nm == "Border Frame" {
                continue; // locked overlay stays visible
            }
            let kind_name = wide_map.iter().find(|(_, item_name)| *item_name == nm).map(|(src_name, _)| *src_name);
            it["visible"] = json!(kind_name.is_some() && wide_name.as_deref() == kind_name);
            if kind_name.is_some() {
                it["bounds"] = json!({"x": bw, "y": bh});
            }
        }
    }

    // Border Frame: exactly one style visible (0 = all hidden).
    if plan.border_style > 5 {
        return Err(Error::Validation(format!("border_style {} out of range 0..=5", plan.border_style)));
    }
    {
        let sources = scene_sources_mut(&mut root)?;
        let border = find_scene_mut(sources, "Border Frame")?;
        let items = scene_items_mut(border)?;
        for it in items.iter_mut() {
            let id = it.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            it["visible"] = json!(id >= 1 && id <= 5 && id as u8 == plan.border_style);
        }
    }

    serde_json::to_string_pretty(&root).map_err(|e| Error::Protocol(e.to_string()))
}

/// Canonical scene name for a zone id (mirrors generate_collection).
fn scene_name_for_zone_id(id: &str) -> String {
    match id {
        "left" => "Left Zone".to_string(),
        "center" => "Center Zone".to_string(),
        "right" => "Right Zone".to_string(),
        other => format!("Zone {}", other.trim_start_matches("zone")),
    }
}

/// Apply zone/wide/border assignments to an existing generated collection
/// by flipping item visibility only (ARCH §8.1 preset recall / hotkey
/// recipes). Geometry, sources and everything else are untouched, so the
/// transform is safe on a live collection file. Errors when a named zone
/// scene is absent or border_style > 5.
pub fn apply_assignments(
    collection_json: &str,
    zones: &[(String, crate::settings::SourceKind)],
    wide_source: &crate::settings::SourceKind,
    border_style: u8,
) -> Result<String> {
    if border_style > 5 {
        return Err(Error::Validation(format!("border_style {border_style} out of range 0..=5")));
    }
    let mut root: Value = serde_json::from_str(collection_json)
        .map_err(|e| Error::Validation(format!("collection parse: {e}")))?;
    let sources = scene_sources_mut(&mut root)?;

    for (zone_id_str, kind) in zones {
        let scene_name = scene_name_for_zone_id(zone_id_str);
        let scene = find_scene_mut(sources, &scene_name)?;
        let assigned = template_source_name(kind);
        let items = scene_items_mut(scene)?;
        for it in items.iter_mut() {
            let nm = it.get("name").and_then(|v| v.as_str()).unwrap_or("");
            it["visible"] = json!(Some(nm) == assigned.as_deref());
        }
    }

    // Wide Video visibility (same item-name mapping as generate_collection).
    let wide_name = template_source_name(wide_source);
    let wide = find_scene_mut(sources, "Wide Video")?;
    let wide_map: [(&str, &str); 4] = [
        ("Backdrop Video", "Full Wall Loop"),
        ("Branding Video", "Center Video"),
        ("Scripture", "Scripture"),
        ("Camera", "Camera"),
    ];
    for it in scene_items_mut(wide)?.iter_mut() {
        let nm = it.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if nm == "Border Frame" {
            continue;
        }
        let kind_name = wide_map.iter().find(|(_, item_name)| *item_name == nm).map(|(src_name, _)| *src_name);
        it["visible"] = json!(kind_name.is_some() && wide_name.as_deref() == kind_name);
    }

    let border = find_scene_mut(sources, "Border Frame")?;
    for it in scene_items_mut(border)?.iter_mut() {
        let id = it.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
        it["visible"] = json!(id >= 1 && id <= 5 && id as u8 == border_style);
    }

    serde_json::to_string_pretty(&root).map_err(|e| Error::Protocol(e.to_string()))
}

/// Live-recall plan for a preset (ARCH §8.3): the shim executes this
/// against the running OBS scene graph (visibility flips only).
/// Shape: {"preset":id,"zones":{<SceneName>:<source item name|null>},
/// "wide":<wide item name|null>,"border_style":n}
pub fn preset_plan(preset: &crate::settings::ZonePreset) -> serde_json::Value {
    use crate::settings::SourceKind as K;
    let mut zones = serde_json::Map::new();
    for (zone_id_str, kind) in &preset.zones {
        let scene_name = scene_name_for_zone_id(zone_id_str);
        let item = template_source_name(kind).map(serde_json::Value::String);
        zones.insert(scene_name, item.unwrap_or(serde_json::Value::Null));
    }
    let wide_item = match &preset.wide {
        K::Backdrop => Some("Full Wall Loop"),
        K::Branding => Some("Center Video"),
        K::Scripture => Some("Scripture"),
        K::LiveCamera => Some("Camera"),
        _ => None,
    };
    serde_json::json!({
        "preset": preset.id,
        "zones": zones,
        "wide": wide_item,
        "border_style": preset.border_style,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = "[General]\nName=Untitled\n\n[Video]\nBaseCX=1920\nBaseCY=1080\nOutputCX=1920\nOutputCY=1080\nFPSCommon=30\nFPSNum=30\nFPSDen=1\nScaleType=bicubic\n\n[Audio]\nSampleRate=48000\n";

    #[test]
    fn overrides_identity_and_video() {
        let ini = render_basic_ini(TEMPLATE, "LED_Wall_2304x512", 2304, 512);
        assert!(ini.contains("Name=LED_Wall_2304x512"));
        assert!(ini.contains("BaseCX=2304"));
        assert!(ini.contains("BaseCY=512"));
        assert!(ini.contains("OutputCX=2304"));
        assert!(ini.contains("OutputCY=512"));
        assert!(ini.contains("FPSCommon=60"));
        assert!(ini.contains("FPSNum=60"));
        assert!(ini.contains("FPSDen=1"));
        // Untouched sections pass through.
        assert!(ini.contains("ScaleType=bicubic"));
        assert!(ini.contains("SampleRate=48000"));
        assert!(!ini.contains("1920"));
    }

    #[test]
    fn plan_for_full_wall() {
        use crate::settings::SourceKind;
        let plan = build_plan(
            2304,
            512,
            &[
                ("left".into(), SourceKind::LiveCamera),
                ("center".into(), SourceKind::Scripture),
            ],
            SourceKind::Scripture,
            3,
        );
        assert_eq!(plan.profile_name, "LED_Wall_2304x512");
        assert_eq!(plan.fps, 60);
        assert_eq!(plan.zones.len(), 3);
        assert_eq!(plan.zones[0].source, SourceKind::LiveCamera);
        assert_eq!(plan.zones[1].source, SourceKind::Scripture);
        assert_eq!(plan.zones[2].source, SourceKind::Blank); // unassigned → Blank
        assert_eq!(plan.zones[2].x, 1536);
        assert_eq!(plan.wide_source, SourceKind::Scripture);
        assert_eq!(plan.border_style, 3);
    }

    #[test]
    fn generate_collection_canonical_18x2() {
        use crate::settings::SourceKind as K;
        let template = include_str!("../../../fixtures/templates/LED_18x2_2304x512_RGB_v3_fixed.json");
        let plan = build_plan(
            2304,
            512,
            &[
                ("left".into(), K::LiveCamera),
                ("center".into(), K::Scripture),
                ("right".into(), K::LiveCamera),
            ],
            K::Scripture,
            3,
        );
        let out = generate_collection(template, &plan).unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["name"], "LED_2304x512_Wall");
        assert_eq!(v["current_scene"], "Main Service");
        let sources = v["sources"].as_array().unwrap();
        let scene = |n: &str| sources.iter().find(|s| s["name"] == n).unwrap();
        // Zone visibility matches assignments.
        let left = scene("Left Zone");
        for it in left["settings"]["items"].as_array().unwrap() {
            assert_eq!(it["visible"], it["name"] == "Camera", "left item {}", it["name"]);
            assert_eq!(it["bounds"]["x"], 744);
            assert_eq!(it["bounds"]["y"], 488);
        }
        let center = scene("Center Zone");
        for it in center["settings"]["items"].as_array().unwrap() {
            assert_eq!(it["visible"], it["name"] == "Scripture", "center item {}", it["name"]);
        }
        // Main Service zone positions.
        let main = scene("Main Service");
        let mitems = main["settings"]["items"].as_array().unwrap();
        assert_eq!(mitems.len(), 4);
        assert_eq!(mitems[1]["pos"]["x"], 768);
        assert_eq!(mitems[2]["pos"]["x"], 1536);
        assert_eq!(mitems[3]["name"], "Border Frame");
        assert_eq!(mitems[3]["locked"], true);
        // Wide = Scripture (item added by builder, others hidden).
        let wide = scene("Wide Video");
        let mut seen_scripture = false;
        for it in wide["settings"]["items"].as_array().unwrap() {
            if it["name"] == "Scripture" {
                seen_scripture = true;
                assert_eq!(it["visible"], true);
            } else if it["name"] != "Border Frame" {
                assert_eq!(it["visible"], false, "wide item {}", it["name"]);
            }
        }
        assert!(seen_scripture, "builder must add Scripture item to Wide");
        // Border style 3 = exactly Breathing Colors visible.
        let border = scene("Border Frame");
        let visible: Vec<&str> = border["settings"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["visible"] == true)
            .map(|i| i["name"].as_str().unwrap())
            .collect();
        assert_eq!(visible, vec!["Border Breathing Colors"]);
    }

    #[test]
    fn generate_collection_two_zones_1152() {
        use crate::settings::SourceKind as K;
        let template = include_str!("../../../fixtures/templates/LED_18x2_2304x512_RGB_v3_fixed.json");
        let plan = build_plan(1152, 256, &[("left".into(), K::LiveCamera)], K::Blank, 0);
        let out = generate_collection(template, &plan).unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let sources = v["sources"].as_array().unwrap();
        let names: Vec<&str> = sources.iter().filter_map(|s| s["name"].as_str()).collect();
        assert!(names.contains(&"Left Zone") && names.contains(&"Center Zone"));
        assert!(!names.contains(&"Right Zone"), "2-zone plan must drop Right Zone: {names:?}");
        let main = sources.iter().find(|s| s["name"] == "Main Service").unwrap();
        assert_eq!(main["settings"]["items"].as_array().unwrap().len(), 3); // 2 zones + border
        // Border off: nothing visible in Border Frame.
        let border = sources.iter().find(|s| s["name"] == "Border Frame").unwrap();
        assert!(border["settings"]["items"].as_array().unwrap().iter().all(|i| i["visible"] == false));
    }

    #[test]
    fn bom_template_general_section_recognised() {
        // Live OBS basic.ini starts with a UTF-8 BOM before [General].
        let ini = render_basic_ini("\u{FEFF}[General]\nName=Old\n\n[Video]\nBaseCX=2304\nBaseCY=512\n", "NewProfile", 1152, 256);
        assert_eq!(ini.matches("[General]").count(), 1, "no duplicate General: {ini}");
        assert!(ini.contains("Name=NewProfile") && !ini.contains("Name=Old"));
        assert!(ini.contains("BaseCX=1152"));
    }

    #[test]
    fn apply_assignments_flips_visibility_only() {
        use crate::settings::SourceKind as K;
        let template = include_str!("../../../fixtures/templates/LED_18x2_2304x512_RGB_v3_fixed.json");
        let out = apply_assignments(
            template,
            &[
                ("left".into(), K::Scripture),
                ("center".into(), K::LiveCamera),
                ("right".into(), K::Blank),
            ],
            &K::LiveCamera,
            5,
        )
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let sources = v["sources"].as_array().unwrap();
        let scene = |n: &str| sources.iter().find(|s| s["name"] == n).unwrap();
        let visible_in = |n: &str| -> Vec<String> {
            scene(n)["settings"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|i| i["visible"] == true)
                .map(|i| i["name"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(visible_in("Left Zone"), vec!["Scripture"]);
        assert_eq!(visible_in("Center Zone"), vec!["Camera"]);
        assert!(visible_in("Right Zone").is_empty(), "Blank zone hides all");
        assert_eq!(visible_in("Border Frame"), vec!["Border Steady Frame"]);
        // Wide = Camera: Camera item may not exist in canonical Wide;
        // every mapped item must be hidden except possibly Camera.
        for name in visible_in("Wide Video") {
            assert!(name == "Camera" || name == "Border Frame", "wide visible leak: {name}");
        }
        // Geometry untouched: Left Zone item bounds stay 744 wide, pos 12.
        let left_item = &scene("Left Zone")["settings"]["items"].as_array().unwrap()[0];
        assert_eq!(left_item["bounds"]["x"], 744);
        assert_eq!(left_item["pos"]["x"], 12);
    }

    #[test]
    fn apply_assignments_rejects_bad_inputs() {
        use crate::settings::SourceKind as K;
        let template = include_str!("../../../fixtures/templates/LED_18x2_2304x512_RGB_v3_fixed.json");
        assert!(apply_assignments(template, &[("left".into(), K::Blank)], &K::Blank, 6).is_err());
        assert!(apply_assignments(template, &[("zone9".into(), K::Blank)], &K::Blank, 0).is_err());
        assert!(apply_assignments("not json", &[], &K::Blank, 0).is_err());
    }

    #[test]
    fn preset_plan_maps_scenes_wide_border() {
        let preset = crate::settings::Settings::seed_presets()
            .into_iter()
            .find(|p| p.id == "worship")
            .unwrap();
        let plan = preset_plan(&preset);
        assert_eq!(plan["preset"], "worship");
        assert_eq!(plan["zones"]["Left Zone"], "Backdrop Video");
        assert_eq!(plan["zones"]["Center Zone"], "Branding Video");
        assert_eq!(plan["zones"]["Right Zone"], "Backdrop Video");
        assert_eq!(plan["wide"], "Full Wall Loop");
        assert_eq!(plan["border_style"], 1);
        let sermon = crate::settings::Settings::seed_presets()
            .into_iter()
            .find(|p| p.id == "sermon")
            .unwrap();
        let plan = preset_plan(&sermon);
        assert_eq!(plan["zones"]["Center Zone"], "Scripture");
        assert_eq!(plan["wide"], "Scripture");
        assert_eq!(plan["border_style"], 3);
    }

    #[test]
    fn missing_video_keys_are_appended() {
        let ini = render_basic_ini("[General]\nName=X\n\n[Video]\nBaseCX=800\n", "P", 1152, 256);
        assert!(ini.contains("BaseCX=1152"));
        assert!(ini.contains("BaseCY=256"));
        assert!(ini.contains("FPSCommon=60"));
    }
}
