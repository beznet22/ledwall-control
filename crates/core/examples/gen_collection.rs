//! Dev tool: generate a collection JSON from the canonical template.
//! Usage: gen_collection <template.json> <out.json> <width> <height> <wide> <border_style>
//! wide ∈ camera|scripture|branding|backdrop|blank ; border_style 0..=5.
//! Zone defaults mirror the canonical manifest (Left/Right camera-led,
//! Center scripture-led).

use core::builder::{build_plan, generate_collection};
use core::settings::SourceKind as K;

fn parse_kind(s: &str) -> K {
    match s {
        "camera" => K::LiveCamera,
        "scripture" => K::Scripture,
        "branding" => K::Branding,
        "backdrop" => K::Backdrop,
        _ => K::Blank,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 7 {
        eprintln!("usage: gen_collection <template.json> <out.json> <width> <height> <wide> <border_style>");
        std::process::exit(2);
    }
    let template = std::fs::read_to_string(&args[1]).expect("read template");
    let width: u32 = args[3].parse().expect("width");
    let height: u32 = args[4].parse().expect("height");
    let border: u8 = args[6].parse().expect("border_style");
    let assignments = vec![
        ("left".to_string(), K::LiveCamera),
        ("center".to_string(), K::Scripture),
        ("right".to_string(), K::LiveCamera),
    ];
    let plan = build_plan(width, height, &assignments, parse_kind(&args[5]), border);
    let out = generate_collection(&template, &plan).expect("generate");
    std::fs::write(&args[2], &out).expect("write out");
    println!(
        "wrote {} ({} zones, wide {:?}, border {})",
        args[2],
        plan.zones.len(),
        plan.wide_source,
        plan.border_style
    );
}
