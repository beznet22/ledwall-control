//! Dev tool: render a profile `basic.ini` from a template.
//! Usage: gen_profile <template_basic.ini> <out_basic.ini> <profile_name> <width> <height>

use core::builder::render_basic_ini;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 6 {
        eprintln!("usage: gen_profile <template_basic.ini> <out_basic.ini> <profile_name> <width> <height>");
        std::process::exit(2);
    }
    let template = std::fs::read_to_string(&args[1]).expect("read template");
    let width: u32 = args[4].parse().expect("width");
    let height: u32 = args[5].parse().expect("height");
    let out = render_basic_ini(&template, &args[3], width, height);
    std::fs::write(&args[2], &out).expect("write out");
    println!("wrote {} (profile {} {}x{}@60)", args[2], args[3], width, height);
}
