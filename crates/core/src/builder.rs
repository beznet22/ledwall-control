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
    fn missing_video_keys_are_appended() {
        let ini = render_basic_ini("[General]\nName=X\n\n[Video]\nBaseCX=800\n", "P", 1152, 256);
        assert!(ini.contains("BaseCX=1152"));
        assert!(ini.contains("BaseCY=256"));
        assert!(ini.contains("FPSCommon=60"));
    }
}
