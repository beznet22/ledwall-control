//! Profile builder primitives (ARCH §8.2): render `basic.ini` from the
//! canonical template by overriding identity + video section for the
//! calculated screen size at the locked 60 fps (D14). All other sections
//! (output/audio/hotkeys seeding) pass through untouched, mirroring the
//! TS setup app's template-copy behaviour.

/// Override [General] Name and [Video] dimensions/fps in an ini template.
/// Missing keys are appended at the end of their section.
pub fn render_basic_ini(template: &str, profile_name: &str, width: u32, height: u32) -> String {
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
    fn missing_video_keys_are_appended() {
        let ini = render_basic_ini("[General]\nName=X\n\n[Video]\nBaseCX=800\n", "P", 1152, 256);
        assert!(ini.contains("BaseCX=1152"));
        assert!(ini.contains("BaseCY=256"));
        assert!(ini.contains("FPSCommon=60"));
    }
}
