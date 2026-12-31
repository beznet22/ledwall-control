//! Plugin core entry points (ARCH §5.3 C ABI).
//!
//! The C++ shim owns libobs module lifecycle + Qt widgets and calls into
//! this crate. Wiring (v0.1 Wall Builder slice):
//! - `lw_create` stores the shim callback table and fires `on_ready` with
//!   a status line (default-wall summary from `core`).
//! - `lw_on_action(handle, action, json_args)` runs a core action and
//!   returns an owned C string (free with `lw_free_string`):
//!   - `wall_summary` {width,height} → plan summary text
//!   - `wall_build` {width,height,wide,border,out} → writes the generated
//!     collection JSON to `out`, returns a status line
//! The canonical collection template is embedded for now
//! (`fixtures/templates/`); proper plugin-data packaging lands with the
//! installer slice.

use std::ffi::{c_char, c_int, c_void, CString};

use core::builder::{build_plan, generate_collection};
use core::settings::SourceKind;

const TEMPLATE: &str = include_str!("../../../fixtures/templates/LED_18x2_2304x512_RGB_v3_fixed.json");
/// Embedded NovaStar base screen config (the real 18x2 wall `.scr` from
/// fixtures) — template for offline plans until live USB read lands.
const WALL_SCR: &[u8] = include_bytes!("../../../fixtures/novastar/aowe_f500_screen.scr");

/// ABI version string the shim checks at load (`lw_shim_version`).
pub const ABI_VERSION: &str = "ledwall-abi-v1";

/// Opaque handle returned to the shim (owns core state + callback copy).
pub struct LwHandle {
    cb: LwCallbacks,
    /// In-memory settings (persisted via the module config path by the
    /// shim in a later slice; first-run state lives here for now).
    settings: core::settings::Settings,
    /// Live ATEM connection (created by `atem_connect`; UDP transport,
    /// poll-driven from the UI thread via actions).
    atem: Option<atem_protocol::AtemConnection>,
    /// Secret store (stream keys by reference name only).
    cred: Box<dyn protokit::credstore::CredentialStore>,
    /// Remote-support session state (0.7 shell; capture/transport later).
    remote: RemoteState,
}

/// Remote-support session state (ARCH §14A): consent-gated, audited.
/// Defaults are the safe ones: no session, no operator actions allowed.
#[derive(Debug, Default)]
pub struct RemoteState {
    pub active: bool,
    pub operator: Option<String>,
    pub allow_actions: bool,
    pub audit: std::collections::VecDeque<String>,
}

const AUDIT_CAP: usize = 100;

impl RemoteState {
    fn log(&mut self, entry: String) {
        self.audit.push_back(protokit::redact(&entry));
        while self.audit.len() > AUDIT_CAP {
            self.audit.pop_front();
        }
    }
    fn status_json(&self) -> String {
        serde_json::json!({
            "active": self.active,
            "operator": self.operator,
            "allow_actions": self.allow_actions,
            "audit_tail": self.audit.iter().rev().take(10).cloned().collect::<Vec<_>>(),
        })
        .to_string()
    }
}

/// Shim → core callback table (ARCH §5.3). Pointers are shim-owned;
/// core must only call them on the UI thread during the call.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LwCallbacks {
    pub on_ready: Option<extern "C" fn(*mut c_void, *const c_char)>,
    pub on_action: Option<extern "C" fn(*mut c_void, *const c_char, *const c_char)>,
    pub on_text_changed: Option<extern "C" fn(*mut c_void, *const c_char, *const c_char)>,
    pub on_selection_changed: Option<extern "C" fn(*mut c_void, *const c_char, c_int)>,
    pub on_tab_changed: Option<extern "C" fn(*mut c_void, *const c_char)>,
    pub ud: *mut c_void,
}

impl Default for LwCallbacks {
    fn default() -> Self {
        Self { on_ready: None, on_action: None, on_text_changed: None, on_selection_changed: None, on_tab_changed: None, ud: std::ptr::null_mut() }
    }
}

fn parse_kind(s: &str) -> SourceKind {
    match s {
        "camera" => SourceKind::LiveCamera,
        "scripture" => SourceKind::Scripture,
        "branding" => SourceKind::Branding,
        "backdrop" => SourceKind::Backdrop,
        _ => SourceKind::Blank,
    }
}

fn canonical_assignments() -> Vec<(String, SourceKind)> {
    vec![
        ("left".to_string(), SourceKind::LiveCamera),
        ("center".to_string(), SourceKind::Scripture),
        ("right".to_string(), SourceKind::LiveCamera),
    ]
}

fn plan_summary(width: u32, height: u32) -> String {
    let plan = build_plan(width, height, &canonical_assignments(), SourceKind::Scripture, 1);
    let mut s = format!("{} {}x{}@{} ({} zones)\n", plan.collection_name, plan.width, plan.height, plan.fps, plan.zones.len());
    for z in &plan.zones {
        s.push_str(&format!("- {} x={} w={} {:?}\n", z.id, z.x, z.width, z.source));
    }
    s
}

/// # Safety
/// Called once by the shim at module load with a valid callbacks pointer
/// that outlives the handle (or null). Fires `on_ready` when provided.
#[no_mangle]
pub unsafe extern "C" fn lw_create(cb: *const LwCallbacks) -> *mut LwHandle {
    let cb = if cb.is_null() { LwCallbacks::default() } else { *cb };
    let handle = Box::into_raw(Box::new(LwHandle {
        cb,
        settings: core::settings::Settings::default(),
        atem: None,
        cred: protokit::credstore::os_credential_store(),
        remote: RemoteState::default(),
    }));
    if let Some(f) = (*handle).cb.on_ready {
        let msg = format!("Core ready - default wall 2304x512 (18x2), {}.", plan_summary(2304, 512).lines().next().unwrap_or(""));
        if let Ok(c) = CString::new(msg) {
            f((*handle).cb.ud, c.as_ptr());
        }
    }
    handle
}

/// # Safety
/// Called by the shim at unload with the handle from `lw_create`
/// (null is tolerated).
#[no_mangle]
pub unsafe extern "C" fn lw_destroy(h: *mut LwHandle) {
    if !h.is_null() {
        drop(Box::from_raw(h));
    }
}

/// ABI version for the shim's load-time check (§5.2). Static string.
#[no_mangle]
pub extern "C" fn lw_shim_version() -> *const c_char {
    // NUL-terminated literal; never freed by the shim.
    b"ledwall-abi-v1\0".as_ptr() as *const c_char
}

/// `wall_apply`: write profile `basic.ini` + scene collection into a real
/// OBS config dir (`<config_dir>/basic/profiles/<name>/`,
/// `<config_dir>/basic/scenes/<collection>.json`), templating the profile
/// from an existing one and backing up overwritten files to `.bak`.
/// The shim gates this behind a user confirm.
fn wall_apply(args: &serde_json::Value) -> String {
    let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(2304) as u32;
    let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(512) as u32;
    let wide = parse_kind(args.get("wide").and_then(|v| v.as_str()).unwrap_or("scripture"));
    let border = args.get("border").and_then(|v| v.as_u64()).unwrap_or(1) as u8;
    let config_dir = args.get("config_dir").and_then(|v| v.as_str()).unwrap_or("");
    if config_dir.is_empty() {
        return "error: config_dir required".to_string();
    }
    let plan = build_plan(width, height, &canonical_assignments(), wide, border);
    let profiles_dir = std::path::Path::new(config_dir).join("basic").join("profiles");

    // Template: same-name profile first, else any existing profile.
    let preferred = profiles_dir.join(&plan.profile_name).join("basic.ini");
    let template_path = if preferred.exists() {
        Some(preferred)
    } else {
        let mut found = None;
        if let Ok(rd) = std::fs::read_dir(&profiles_dir) {
            let mut entries: Vec<_> = rd.flatten().collect();
            entries.sort_by_key(|e| e.path());
            for e in entries {
                let p = e.path().join("basic.ini");
                if p.exists() {
                    found = Some(p);
                    break;
                }
            }
        }
        found
    };
    let Some(template_path) = template_path else {
        return format!("error: no existing OBS profile under {} to template from", profiles_dir.display());
    };
    let template = match std::fs::read_to_string(&template_path) {
        Ok(t) => t,
        Err(e) => return format!("error: read template {}: {e}", template_path.display()),
    };
    let ini = core::builder::render_basic_ini(&template, &plan.profile_name, width, height);

    let profile_dir = profiles_dir.join(&plan.profile_name);
    if let Err(e) = std::fs::create_dir_all(&profile_dir) {
        return format!("error: create {}: {e}", profile_dir.display());
    }
    let ini_path = profile_dir.join("basic.ini");
    if ini_path.exists() {
        let _ = std::fs::copy(&ini_path, profile_dir.join("basic.ini.bak"));
    }
    if let Err(e) = std::fs::write(&ini_path, &ini) {
        return format!("error: write {}: {e}", ini_path.display());
    }

    let collection = match generate_collection(TEMPLATE, &plan) {
        Ok(c) => c,
        Err(e) => return format!("error: generate collection: {e}"),
    };
    let scenes_dir = std::path::Path::new(config_dir).join("basic").join("scenes");
    if let Err(e) = std::fs::create_dir_all(&scenes_dir) {
        return format!("error: create {}: {e}", scenes_dir.display());
    }
    let coll_path = scenes_dir.join(format!("{}.json", plan.collection_name));
    if coll_path.exists() {
        let _ = std::fs::copy(&coll_path, scenes_dir.join(format!("{}.json.bak", plan.collection_name)));
    }
    if let Err(e) = std::fs::write(&coll_path, &collection) {
        return format!("error: write {}: {e}", coll_path.display());
    }
    format!(
        "Applied {}\nProfile: {}\nCollection: {}\nSwitch to this profile in OBS (or restart OBS) to use it.",
        plan.collection_name,
        ini_path.display(),
        coll_path.display()
    )
}

fn setup_status_json(settings: &core::settings::Settings) -> String {
    serde_json::json!({
        "needs_setup": settings.needs_first_run_setup(),
        "mode": settings.mode,
        "update_check": settings.update_check,
        "atem_address": settings.atem_address,
        "layout": settings.layout.as_ref().map(|l| serde_json::json!({
            "cols": l.cols, "rows": l.rows,
            "width": l.screen_width, "height": l.screen_height,
            "cabinet": l.cabinet_model_id, "source": l.source,
        })),
    })
    .to_string()
}

/// `setup_complete`: record the operator's manual wall size as the
/// layout choice (D6 manual entry is source of truth), clearing the
/// first-run prompt. Cabinet cols/rows default to 128x256 modules.
fn setup_complete(settings: &mut core::settings::Settings, args: &serde_json::Value) -> String {
    let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(2304) as u32;
    let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(512) as u32;
    let cols = args.get("cols").and_then(|v| v.as_u64()).map(|v| v as u32).unwrap_or_else(|| (width / 128).max(1));
    let rows = args.get("rows").and_then(|v| v.as_u64()).map(|v| v as u32).unwrap_or_else(|| (height / 256).max(1));
    settings.layout = Some(core::settings::LayoutChoice {
        preset_id: None,
        cabinet_model_id: "manual".into(),
        cols,
        rows,
        screen_width: width,
        screen_height: height,
        source: "manual".into(),
    });
    setup_status_json(settings)
}

/// Replace the handle's settings from JSON text (forward-migrating via
/// `Settings::from_json`). Returns 1 on success, 0 on null/invalid input.
/// The shim loads `<module config>/settings.json` at startup and calls this.
///
/// # Safety
/// `h` must be a live handle; `json` a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn lw_apply_settings_json(h: *mut LwHandle, json: *const c_char) -> c_int {
    if h.is_null() || json.is_null() {
        return 0;
    }
    let text = std::ffi::CStr::from_ptr(json).to_string_lossy();
    match core::settings::Settings::from_json(&text) {
        Ok(s) => {
            (*h).settings = s;
            1
        }
        Err(_) => 0,
    }
}

/// `apply_preset`: recall a named zone preset onto a collection file
/// (visibility flips only; original backed up to `.bak` first). Preset
/// lookup: settings presets, then the seeded F-key recipes.
fn apply_preset_action(settings: &mut core::settings::Settings, args: &serde_json::Value) -> String {
    let preset_id = args.get("preset_id").and_then(|v| v.as_str()).unwrap_or("");
    let path_str = args.get("collection").and_then(|v| v.as_str()).unwrap_or("");
    if preset_id.is_empty() || path_str.is_empty() {
        return "error: preset_id and collection required".to_string();
    }
    let preset = settings
        .presets
        .iter()
        .find(|p| p.id == preset_id)
        .cloned()
        .or_else(|| core::settings::Settings::seed_presets().into_iter().find(|p| p.id == preset_id));
    let Some(preset) = preset else {
        return format!("error: unknown preset '{preset_id}'");
    };
    let path = std::path::Path::new(path_str);
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => return format!("error: read {}: {e}", path.display()),
    };
    let out = match core::builder::apply_assignments(&text, &preset.zones, &preset.wide, preset.border_style) {
        Ok(o) => o,
        Err(e) => return format!("error: apply preset: {e}"),
    };
    let bak = path.with_extension("json.bak");
    let _ = std::fs::copy(path, &bak);
    if let Err(e) = std::fs::write(path, &out) {
        return format!("error: write {}: {e}", path.display());
    }
    settings.apply_zone_preset(&preset);
    format!("Applied preset '{}' to {} (backup: {})", preset.id, path.display(), bak.display())
}

/// JSON summary of switcher state for the ATEM tab (no secrets: stream
/// keys are never part of state; stats are numeric only).
fn atem_summary_json(state: Option<&atem_protocol::SwitcherState>, connected: bool) -> String {
    match state {
        None => serde_json::json!({ "connected": false, "state": "not_connected" }).to_string(),
        Some(s) => serde_json::json!({
            "connected": connected,
            "preview": s.preview_input,
            "program": s.program_input,
            "video_mode": s.video_mode.map(|m| m.wire()),
            "is_60p": s.video_mode.map(|m| m.is_60p()).unwrap_or(false),
            "streaming": {
                "active": s.streaming.active,
                "bitrate_kbps": s.streaming.bitrate_kbps,
                "cache_used": s.streaming.cache_used_percent,
                "uptime_secs": s.streaming.uptime_secs,
                "service_name": s.streaming_service.as_ref().map(|v| v.service_name.clone()),
                "service_url": s.streaming_service.as_ref().map(|v| v.url.clone()),
                "has_key": s.streaming_service.as_ref().map(|v| v.has_key).unwrap_or(false),
                "bitrate_preset": s.streaming_service.as_ref().map(|v| v.bitrates),
            },
            "inputs": s.inputs.iter().map(|i| serde_json::json!({
                "index": i.index, "long_name": i.long_name, "short_name": i.short_name,
                "program": i.tally_program, "preview": i.tally_preview,
            })).collect::<Vec<_>>(),
        })
        .to_string(),
    }
}

fn into_cstring(s: String) -> *mut c_char {
    CString::new(s).map(|c| c.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Run a core action requested by the shim. Returns an owned C string;
/// the shim must free it with `lw_free_string`.
///
/// # Safety
/// `h` must be a live handle from `lw_create` (null → error string),
/// `action`/`args_json` valid NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn lw_on_action(h: *mut LwHandle, action: *const c_char, args_json: *const c_char) -> *mut c_char {
    if h.is_null() || action.is_null() {
        return into_cstring("error: null handle/action".to_string());
    }
    let action = std::ffi::CStr::from_ptr(action).to_string_lossy().into_owned();
    let args = if args_json.is_null() {
        serde_json::Value::Null
    } else {
        serde_json::from_str(&std::ffi::CStr::from_ptr(args_json).to_string_lossy()).unwrap_or(serde_json::Value::Null)
    };
    let get_u32 = |k: &str, d: u32| args.get(k).and_then(|v| v.as_u64()).map(|v| v as u32).unwrap_or(d);
    let result = match action.as_str() {
        "wall_summary" => plan_summary(get_u32("width", 2304), get_u32("height", 512)),
        "wall_build" => {
            let width = get_u32("width", 2304);
            let height = get_u32("height", 512);
            let wide = parse_kind(args.get("wide").and_then(|v| v.as_str()).unwrap_or("scripture"));
            let border = args.get("border").and_then(|v| v.as_u64()).unwrap_or(1) as u8;
            let out = args.get("out").and_then(|v| v.as_str()).unwrap_or("");
            let plan = build_plan(width, height, &canonical_assignments(), wide, border);
            match generate_collection(TEMPLATE, &plan) {
                Ok(json) => match std::fs::write(out, &json) {
                    Ok(()) => format!("Built {} -> {} ({} bytes, {} zones)", plan.collection_name, out, json.len(), plan.zones.len()),
                    Err(e) => format!("error: write {}: {e}", out),
                },
                Err(e) => format!("error: generate: {e}"),
            }
        }
        "settings_json" => (*h).settings.to_json().unwrap_or_else(|e| format!("error: {e}")),
        "setup_status" => setup_status_json(&(*h).settings),
        "setup_complete" => setup_complete(&mut (*h).settings, &args),
        "atem_connect" => {
            let host = if (*h).settings.atem_address.as_str().is_empty() { "192.168.1.37".to_string() } else { (*h).settings.atem_address.clone() };
            let mut conn = atem_protocol::AtemConnection::new(atem_protocol::ConnectionParams { host, port: atem_protocol::ATEM_PORT });
            match conn.connect() {
                Ok(()) => {
                    (*h).atem = Some(conn);
                    atem_summary_json((*h).atem.as_ref().map(|c| &c.state), false)
                }
                Err(e) => format!("error: atem connect: {e}"),
            }
        }
        "atem_poll" => match (*h).atem.as_mut() {
            Some(conn) => match conn.poll() {
                Ok(_) => atem_summary_json(Some(&conn.state), conn.is_connected()),
                Err(e) => format!("error: atem poll: {e}"),
            },
            None => atem_summary_json(None, false),
        },
        "atem_status" => atem_summary_json((*h).atem.as_ref().map(|c| &c.state), (*h).atem.as_ref().map(|c| c.is_connected()).unwrap_or(false)),
        "atem_preview" | "atem_program" => {
            let input = args.get("input").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
            match (*h).atem.as_mut() {
                Some(conn) => {
                    let r = if action == "atem_preview" { conn.set_preview(input) } else { conn.set_program(input) };
                    match r {
                        Ok(()) => atem_summary_json(Some(&conn.state), conn.is_connected()),
                        Err(e) => format!("error: {action}: {e}"),
                    }
                }
                None => "error: atem not connected (call atem_connect first)".to_string(),
            }
        }
        "atem_auto" | "atem_cut" => match (*h).atem.as_mut() {
            Some(conn) => {
                let cmd = if action == "atem_auto" {
                    atem_protocol::serialize_auto_transition(0)
                } else {
                    atem_protocol::serialize_cut(0)
                };
                match conn.send_raw(&[cmd]) {
                    Ok(()) => atem_summary_json(Some(&conn.state), conn.is_connected()),
                    Err(e) => format!("error: {action}: {e}"),
                }
            }
            None => "error: atem not connected (call atem_connect first)".to_string(),
        },
        "atem_dsk" => {
            let index = args.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u8;
            let on_air = args.get("on_air").and_then(|v| v.as_bool()).unwrap_or(false);
            match (*h).atem.as_mut() {
                Some(conn) => {
                    let cmd = atem_protocol::serialize_dsk_on_air(index, on_air);
                    match conn.send_raw(&[cmd]) {
                        Ok(()) => atem_summary_json(Some(&conn.state), conn.is_connected()),
                        Err(e) => format!("error: atem_dsk: {e}"),
                    }
                }
                None => "error: atem not connected (call atem_connect first)".to_string(),
            }
        }
        "stream_start" | "stream_stop" => match (*h).atem.as_mut() {
            Some(conn) => {
                let cmd = atem_protocol::serialize_streaming(action == "stream_start");
                match conn.send_raw(&[cmd]) {
                    Ok(()) => atem_summary_json(Some(&conn.state), conn.is_connected()),
                    Err(e) => format!("error: {action}: {e}"),
                }
            }
            None => "error: atem not connected (call atem_connect first)".to_string(),
        },
        // Store a stream key under a reference name (never logged, never
        // persisted in settings). The key arrives in-process from the
        // password field; only the reference name is retained by core.
        "stream_set_key" => {
            let reference = args.get("ref").and_then(|v| v.as_str()).unwrap_or("default");
            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("");
            match (*h).cred.set(reference, key) {
                Ok(()) => format!("stored credential '{reference}'"),
                Err(e) => format!("error: stream_set_key: {e}"),
            }
        }
        // Configure switcher streaming from credential-store key by
        // reference. Connection is checked first so lookups never happen
        // for a dead session; the key itself never enters logs/settings.
        "stream_configure" => match (*h).atem.as_mut() {
            None => "error: atem not connected (call atem_connect first)".to_string(),
            Some(conn) => {
                let reference = args.get("ref").and_then(|v| v.as_str()).unwrap_or("default").to_string();
                let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let service_name = args.get("service_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let b1 = args.get("bitrate1").and_then(|v| v.as_u64()).unwrap_or(4500000) as u32;
                let b2 = args.get("bitrate2").and_then(|v| v.as_u64()).unwrap_or(7000000) as u32;
                match (*h).cred.get(&reference) {
                    Ok(key) => {
                        let mut flag: u8 = 0b1110; // url | key | bitrates
                        if !service_name.is_empty() {
                            flag |= 0b0001;
                        }
                        let cmd = atem_protocol::serialize_streaming_service(flag, &service_name, &url, &key, [b1, b2]);
                        match conn.send_raw(&[cmd]) {
                            Ok(()) => atem_summary_json(Some(&conn.state), conn.is_connected()),
                            Err(e) => format!("error: stream_configure: {e}"),
                        }
                    }
                    Err(e) => format!("error: credential lookup failed for '{reference}': {e}"),
                }
            }
        },
        "novastar_status" => match novastar_protocol::ScrConfig::decode(WALL_SCR) {
            Ok(scr) => match scr.standard_screen() {
                Some(s) => serde_json::json!({
                    "source": "embedded_template",
                    "version": scr.version(),
                    "cols": s.cols, "rows": s.rows,
                    "regions": s.regions.len(),
                    "width_px": s.cols as u32 * 128, "height_px": s.rows as u32 * 256,
                })
                .to_string(),
                None => "error: embedded template has no standard screen".to_string(),
            },
            Err(e) => format!("error: embedded template decode: {e}"),
        },
        "novastar_plan" => {
            let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(2304) as u32;
            let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(512) as u32;
            let cols = (width / 128).max(1);
            let rows = (height / 256).max(1);
            let layout = novastar_protocol::GridLayout { cols, rows, cabinet_width: 128, cabinet_height: 256, sender: 0, port: 0 };
            match novastar_protocol::ScrConfig::decode(WALL_SCR) {
                Ok(base) => match layout.plan_with_scr(&base, "plugin-plan") {
                    Ok(plan) => {
                        // Roundtrip-verify our own bytes before reporting success.
                        let ok = novastar_protocol::ScrConfig::decode(&plan.scr_bytes)
                            .map(|s| s.standard_screen().map(|v| v.regions.len() == plan.cabinets.len()).unwrap_or(false))
                            .unwrap_or(false);
                        serde_json::json!({
                            "cols": cols, "rows": rows, "cabinets": plan.cabinets.len(),
                            "scr_len": plan.scr_bytes.len(), "frozen": plan.scr_bytes_frozen,
                            "roundtrip_ok": ok,
                        })
                        .to_string()
                    }
                    Err(e) => format!("error: novastar plan: {e}"),
                },
                Err(e) => format!("error: embedded template decode: {e}"),
            }
        }
        "settings_update" => {
            let mode_arg = args.get("mode").and_then(|v| v.as_str());
            if let Some(mode) = mode_arg.filter(|m| *m != "simple" && *m != "advanced") {
                format!("error: invalid mode '{mode}'")
            } else {
                if let Some(mode) = mode_arg {
                    (*h).settings.mode = mode.to_string();
                }
                if let Some(uc) = args.get("update_check").and_then(|v| v.as_bool()) {
                    (*h).settings.update_check = uc;
                }
                if let Some(addr) = args.get("atem_address").and_then(|v| v.as_str()) {
                    if !addr.is_empty() && addr.len() <= 255 {
                        (*h).settings.atem_address = addr.to_string();
                    }
                }
                let mut status = setup_status_json(&(*h).settings);
                // Append mode/update_check for the Settings tab summary.
                if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&status) {
                    v["mode"] = serde_json::json!((*h).settings.mode);
                    v["update_check"] = serde_json::json!((*h).settings.update_check);
                    v["atem_address"] = serde_json::json!((*h).settings.atem_address);
                    status = v.to_string();
                }
                status
            }
        }
        "remote_status" => (*h).remote.status_json(),
        "remote_set_consent" => {
            let allow = args.get("allow_actions").and_then(|v| v.as_bool()).unwrap_or(false);
            (*h).remote.allow_actions = allow;
            (*h).remote.log(format!("consent allow_actions={allow}"));
            (*h).remote.status_json()
        }
        "remote_session_start" => {
            if (*h).remote.active {
                "error: remote session already active".to_string()
            } else {
                let operator = args.get("operator").and_then(|v| v.as_str()).unwrap_or("technician");
                let operator: String = operator.chars().take(64).collect();
                (*h).remote.active = true;
                (*h).remote.operator = Some(operator.clone());
                (*h).remote.log(format!("session started by {operator}"));
                (*h).remote.status_json()
            }
        }
        "remote_session_stop" => {
            if (*h).remote.active {
                (*h).remote.log("session stopped by operator".to_string());
            }
            (*h).remote.active = false;
            (*h).remote.operator = None;
            (*h).remote.status_json()
        }
        "remote_log" => {
            let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            if !text.is_empty() {
                (*h).remote.log(format!("event: {text}"));
            }
            (*h).remote.status_json()
        }
        "sync_check" => {
            let layout = (*h).settings.layout.as_ref();
            let wall_w = args.get("wall_width").and_then(|v| v.as_u64()).map(|v| v as u32).unwrap_or_else(|| layout.map(|l| l.screen_width).unwrap_or(2304));
            let wall_h = args.get("wall_height").and_then(|v| v.as_u64()).map(|v| v as u32).unwrap_or_else(|| layout.map(|l| l.screen_height).unwrap_or(512));
            let report = core::sync::evaluate_sync(
                args.get("profile_width").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                args.get("profile_height").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                args.get("fps_num").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                args.get("fps_den").and_then(|v| v.as_u64()).unwrap_or(1) as u32,
                wall_w,
                wall_h,
                args.get("edid_override").and_then(|v| v.as_bool()),
            );
            serde_json::json!({ "ok": report.ok, "issues": report.issues }).to_string()
        }
        // Pure evaluation only: given a `latest` version string (fetched
        // by a later updater slice), report availability. No network here.
        "update_evaluate" => {
            let latest = args.get("latest").and_then(|v| v.as_str()).unwrap_or("");
            let current = env!("CARGO_PKG_VERSION");
            serde_json::json!({
                "current": current,
                "latest": latest,
                "update_available": core::update::is_newer(current, latest),
                "enabled": (*h).settings.update_check,
            })
            .to_string()
        }
        "wall_apply" => wall_apply(&args),
        "apply_preset" => apply_preset_action(&mut (*h).settings, &args),
        "catalogue_list" => {
            let cat = core::catalogue::Catalogue::seed();
            let items: Vec<serde_json::Value> = cat
                .presets
                .iter()
                .filter_map(|p| {
                    let (preset, model, (w, h)) = cat.resolve(&p.id)?;
                    Some(serde_json::json!({
                        "id": preset.id,
                        "label": format!("{}x{} ({}x{})", preset.cols, preset.rows, w, h),
                        "width": w, "height": h,
                        "cols": preset.cols, "rows": preset.rows,
                        "verified": model.verified,
                        "favourite": preset.favourite,
                    }))
                })
                .collect();
            serde_json::Value::Array(items).to_string()
        }
        "preset_plan" => {
            let preset_id = args.get("preset_id").and_then(|v| v.as_str()).unwrap_or("");
            let preset = (*h)
                .settings
                .presets
                .iter()
                .find(|p| p.id == preset_id)
                .cloned()
                .or_else(|| core::settings::Settings::seed_presets().into_iter().find(|p| p.id == preset_id));
            match preset {
                Some(p) => core::builder::preset_plan(&p).to_string(),
                None => format!("error: unknown preset '{preset_id}'"),
            }
        }
        "border_plan" => {
            let style = args.get("style").and_then(|v| v.as_u64()).unwrap_or(0);
            if style > 5 {
                format!("error: border style {style} out of range 0..=5")
            } else {
                serde_json::json!({ "border_style": style }).to_string()
            }
        }
        other => format!("error: unknown action '{other}'"),
    };
    into_cstring(result)
}

/// Free a string returned by `lw_on_action` (null tolerated).
///
/// # Safety
/// `p` must come from `lw_on_action` (or be null).
#[no_mangle]
pub unsafe extern "C" fn lw_free_string(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn abi_version_string() {
        let p = lw_shim_version();
        assert!(!p.is_null());
        let s = unsafe { std::ffi::CStr::from_ptr(p) }.to_str().unwrap();
        assert_eq!(s, ABI_VERSION);
    }

    #[test]
    fn create_destroy_roundtrip() {
        let h = unsafe { lw_create(std::ptr::null()) };
        assert!(!h.is_null());
        unsafe { lw_destroy(h) };
        unsafe { lw_destroy(std::ptr::null_mut()) }; // tolerated
    }

    static READY_MSG: Mutex<String> = Mutex::new(String::new());
    extern "C" fn capture_ready(_ud: *mut c_void, text: *const c_char) {
        let s = unsafe { std::ffi::CStr::from_ptr(text) }.to_string_lossy().into_owned();
        *READY_MSG.lock().unwrap() = s;
    }

    #[test]
    fn on_ready_fires_with_summary() {
        let mut cb = LwCallbacks::default();
        cb.on_ready = Some(capture_ready);
        let h = unsafe { lw_create(&cb) };
        assert!(!h.is_null());
        let msg = READY_MSG.lock().unwrap().clone();
        assert!(msg.contains("Core ready") && msg.contains("2304x512"), "msg: {msg}");
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn wall_summary_action() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let act = CString::new("wall_summary").unwrap();
        let args = CString::new(r#"{"width":2304,"height":512}"#).unwrap();
        let out = unsafe { lw_on_action(h, act.as_ptr(), args.as_ptr()) };
        assert!(!out.is_null());
        let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
        assert!(s.contains("LED_2304x512_Wall") && s.contains("left x=0"), "summary: {s}");
        unsafe { lw_free_string(out) };
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn setup_flow_first_run_then_complete() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let act = CString::new("setup_status").unwrap();
        let empty = CString::new("{}").unwrap();
        let out = unsafe { lw_on_action(h, act.as_ptr(), empty.as_ptr()) };
        let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
        assert!(s.contains("\"needs_setup\":true"), "initial: {s}");
        unsafe { lw_free_string(out) };

        let act2 = CString::new("setup_complete").unwrap();
        let args = CString::new(r#"{"width":2304,"height":512}"#).unwrap();
        let out2 = unsafe { lw_on_action(h, act2.as_ptr(), args.as_ptr()) };
        let s2 = unsafe { std::ffi::CStr::from_ptr(out2) }.to_str().unwrap().to_string();
        assert!(s2.contains("\"needs_setup\":false") && s2.contains("\"cols\":18") && s2.contains("\"rows\":2"), "complete: {s2}");
        unsafe { lw_free_string(out2) };
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn settings_json_roundtrip_via_abi() {
        let h = unsafe { lw_create(std::ptr::null()) };
        // Apply a saved settings doc with a layout -> first-run clears.
        let saved = CString::new(
            r#"{"settings_schema":1,"mode":"simple","layout":{"preset_id":null,"cabinet_model_id":"manual","cols":9,"rows":1,"screen_width":1152,"screen_height":256,"source":"manual"},"zones":[],"wide_source":"blank","border_style":0,"presets":[],"atem_address":"192.168.1.37","stream_preset_id":null,"stream_url":null,"stream_credential_ref":null,"fps_standard":60,"update_check":false}"#,
        )
        .unwrap();
        assert_eq!(unsafe { lw_apply_settings_json(h, saved.as_ptr()) }, 1);
        let act = CString::new("setup_status").unwrap();
        let empty = CString::new("{}").unwrap();
        let out = unsafe { lw_on_action(h, act.as_ptr(), empty.as_ptr()) };
        let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
        assert!(s.contains("\"needs_setup\":false") && s.contains("\"cols\":9"), "status: {s}");
        unsafe { lw_free_string(out) };
        // settings_json action returns a re-loadable document, no secrets.
        let act2 = CString::new("settings_json").unwrap();
        let out2 = unsafe { lw_on_action(h, act2.as_ptr(), empty.as_ptr()) };
        let s2 = unsafe { std::ffi::CStr::from_ptr(out2) }.to_str().unwrap().to_string();
        assert!(s2.contains("\"screen_width\"") && s2.contains("1152") && !s2.to_lowercase().contains("key"));
        unsafe { lw_free_string(out2) };
        // Invalid JSON leaves state untouched.
        let bad = CString::new("not json").unwrap();
        assert_eq!(unsafe { lw_apply_settings_json(h, bad.as_ptr()) }, 0);
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn apply_preset_action_flips_file_with_backup() {
        let path = std::env::temp_dir().join("ledwall-test-preset.json");
        std::fs::write(&path, TEMPLATE).unwrap();
        let h = unsafe { lw_create(std::ptr::null()) };
        let act = CString::new("apply_preset").unwrap();
        let args = CString::new(format!(
            r#"{{"preset_id":"worship","collection":"{}"}}"#,
            path.display().to_string().replace('\\', "\\\\")
        ))
        .unwrap();
        let out = unsafe { lw_on_action(h, act.as_ptr(), args.as_ptr()) };
        let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
        assert!(s.contains("Applied preset 'worship'"), "result: {s}");
        let now = std::fs::read_to_string(&path).unwrap();
        let v: serde_json::Value = serde_json::from_str(&now).unwrap();
        let left = v["sources"].as_array().unwrap().iter().find(|x| x["name"] == "Left Zone").unwrap();
        let visible: Vec<&str> = left["settings"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["visible"] == true)
            .map(|i| i["name"].as_str().unwrap())
            .collect();
        assert_eq!(visible, vec!["Backdrop Video"]);
        assert!(path.with_extension("json.bak").exists());
        unsafe { lw_free_string(out) };
        unsafe { lw_destroy(h) };
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("json.bak"));
    }

    #[test]
    fn preset_and_border_plan_actions() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let act = CString::new("preset_plan").unwrap();
        let args = CString::new(r#"{"preset_id":"sermon"}"#).unwrap();
        let out = unsafe { lw_on_action(h, act.as_ptr(), args.as_ptr()) };
        let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
        assert!(s.contains("\"Center Zone\":\"Scripture\"") && s.contains("\"border_style\":3"), "plan: {s}");
        unsafe { lw_free_string(out) };

        let act2 = CString::new("border_plan").unwrap();
        let args2 = CString::new(r#"{"style":5}"#).unwrap();
        let out2 = unsafe { lw_on_action(h, act2.as_ptr(), args2.as_ptr()) };
        let s2 = unsafe { std::ffi::CStr::from_ptr(out2) }.to_str().unwrap().to_string();
        assert!(s2.contains("\"border_style\":5"));
        unsafe { lw_free_string(out2) };
        let args3 = CString::new(r#"{"style":9}"#).unwrap();
        let out3 = unsafe { lw_on_action(h, act2.as_ptr(), args3.as_ptr()) };
        let s3 = unsafe { std::ffi::CStr::from_ptr(out3) }.to_str().unwrap().to_string();
        assert!(s3.starts_with("error"));
        unsafe { lw_free_string(out3) };
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn catalogue_list_action() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let act = CString::new("catalogue_list").unwrap();
        let empty = CString::new("{}").unwrap();
        let out = unsafe { lw_on_action(h, act.as_ptr(), empty.as_ptr()) };
        let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        let arr = v.as_array().unwrap();
        assert!(arr.iter().any(|p| p["id"] == "aowe128-18x2" && p["width"] == 2304 && p["height"] == 512), "list: {s}");
        assert!(arr.iter().any(|p| p["id"] == "aowe128-9x1" && p["width"] == 1152));
        unsafe { lw_free_string(out) };
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn atem_actions_without_connection_are_safe() {
        // No network is touched: status/poll report not-connected, bus
        // ops error locally.
        let h = unsafe { lw_create(std::ptr::null()) };
        let run = |action: &str, args: &str| -> String {
            let a = CString::new(action).unwrap();
            let g = CString::new(args).unwrap();
            let out = unsafe { lw_on_action(h, a.as_ptr(), g.as_ptr()) };
            let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
            unsafe { lw_free_string(out) };
            s
        };
        assert!(run("atem_status", "{}").contains("\"connected\":false"));
        assert!(run("atem_poll", "{}").contains("\"connected\":false"));
        assert!(run("atem_preview", r#"{"input":1}"#).starts_with("error"));
        assert!(run("atem_program", r#"{"input":1}"#).starts_with("error"));
        assert!(run("atem_auto", "{}").starts_with("error"));
        assert!(run("atem_cut", "{}").starts_with("error"));
        assert!(run("atem_dsk", r#"{"index":0,"on_air":true}"#).starts_with("error"));
        assert!(run("stream_start", "{}").starts_with("error"));
        assert!(run("stream_configure", r#"{"url":"rtmps://x/live"}"#).contains("not connected"));
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn stream_key_via_memory_store_never_in_settings() {
        // Handle wired to the memory store (tests must not touch the OS store).
        let h = Box::into_raw(Box::new(LwHandle {
            cb: LwCallbacks::default(),
            settings: core::settings::Settings::default(),
            atem: None,
            cred: Box::new(protokit::credstore::MemoryCredentialStore::default()),
            remote: RemoteState::default(),
        }));
        let run = |action: &str, args: &str| -> String {
            let a = CString::new(action).unwrap();
            let g = CString::new(args).unwrap();
            let out = unsafe { lw_on_action(h, a.as_ptr(), g.as_ptr()) };
            let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
            unsafe { lw_free_string(out) };
            s
        };
        let stored = run("stream_set_key", r#"{"ref":"youtube","key":"TESTKEY-DO-NOT-LOG"}"#);
        assert!(stored.contains("stored credential 'youtube'") && !stored.contains("TESTKEY"), "stored: {stored}");
        // Settings serialize contains only the reference, never the key.
        let sj = run("settings_json", "{}");
        assert!(!sj.contains("TESTKEY-DO-NOT-LOG"));
        // Configure without a connection fails before any lookup/send.
        let cfg = run("stream_configure", r#"{"ref":"youtube","url":"rtmps://x/live"}"#);
        assert!(cfg.contains("not connected") && !cfg.contains("TESTKEY"));
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn novastar_status_and_plan_actions() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let run = |action: &str, args: &str| -> String {
            let a = CString::new(action).unwrap();
            let g = CString::new(args).unwrap();
            let out = unsafe { lw_on_action(h, a.as_ptr(), g.as_ptr()) };
            let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
            unsafe { lw_free_string(out) };
            s
        };
        let st = run("novastar_status", "{}");
        assert!(st.contains("\"regions\":36") && st.contains("\"cols\":18"), "status: {st}");
        let plan = run("novastar_plan", r#"{"width":1152,"height":256}"#);
        assert!(plan.contains("\"cabinets\":9") && plan.contains("\"roundtrip_ok\":true"), "plan: {plan}");
        let plan2 = run("novastar_plan", r#"{"width":2304,"height":512}"#);
        assert!(plan2.contains("\"cabinets\":36"));
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn settings_update_actions() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let run = |action: &str, args: &str| -> String {
            let a = CString::new(action).unwrap();
            let g = CString::new(args).unwrap();
            let out = unsafe { lw_on_action(h, a.as_ptr(), g.as_ptr()) };
            let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
            unsafe { lw_free_string(out) };
            s
        };
        let s = run("settings_update", r#"{"mode":"advanced","update_check":true,"atem_address":"10.0.0.9"}"#);
        assert!(s.contains("\"mode\":\"advanced\"") && s.contains("\"update_check\":true") && s.contains("10.0.0.9"), "s={s}");
        assert!(run("settings_update", r#"{"mode":"bogus"}"#).starts_with("error"));
        // Persisted doc reflects the update (via settings_json action).
        let sj = run("settings_json", "{}");
        assert!(sj.contains("advanced") && sj.contains("10.0.0.9"));
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn remote_session_consent_and_audit() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let run = |action: &str, args: &str| -> String {
            let a = CString::new(action).unwrap();
            let g = CString::new(args).unwrap();
            let out = unsafe { lw_on_action(h, a.as_ptr(), g.as_ptr()) };
            let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
            unsafe { lw_free_string(out) };
            s
        };
        let st = run("remote_status", "{}");
        assert!(st.contains("\"active\":false") && st.contains("\"allow_actions\":false"), "default safe: {st}");
        let st = run("remote_session_start", r#"{"operator":"tech-1"}"#);
        assert!(st.contains("\"active\":true") && st.contains("tech-1"));
        assert!(run("remote_session_start", "{}").starts_with("error"));
        let st = run("remote_set_consent", r#"{"allow_actions":true}"#);
        assert!(st.contains("\"allow_actions\":true"));
        // Audit entries are redacted at the choke point.
        let st = run("remote_log", r#"{"text":"joined rtmps://h/live/SECRET999"}"#);
        assert!(!st.contains("SECRET999"), "audit must redact: {st}");
        assert!(st.contains("session started by tech-1") || st.contains("consent allow_actions=true"));
        let st = run("remote_session_stop", "{}");
        assert!(st.contains("\"active\":false") && st.contains("session stopped"));
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn sync_check_action() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let run = |args: &str| -> String {
            let a = CString::new("sync_check").unwrap();
            let g = CString::new(args).unwrap();
            let out = unsafe { lw_on_action(h, a.as_ptr(), g.as_ptr()) };
            let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
            unsafe { lw_free_string(out) };
            s
        };
        let ok = run(r#"{"profile_width":2304,"profile_height":512,"fps_num":60,"fps_den":1,"wall_width":2304,"wall_height":512,"edid_override":true}"#);
        assert!(ok.contains("\"ok\":true"), "ok case: {ok}");
        let bad = run(r#"{"profile_width":1920,"profile_height":1080,"fps_num":30,"fps_den":1,"wall_width":2304,"wall_height":512,"edid_override":false}"#);
        assert!(bad.contains("\"ok\":false") && bad.contains("canvas") && bad.contains("EDID"), "bad case: {bad}");
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn update_evaluate_action() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let run = |args: &str| -> String {
            let a = CString::new("update_evaluate").unwrap();
            let g = CString::new(args).unwrap();
            let out = unsafe { lw_on_action(h, a.as_ptr(), g.as_ptr()) };
            let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
            unsafe { lw_free_string(out) };
            s
        };
        assert!(run(r#"{"latest":"99.0.0"}"#).contains("\"update_available\":true"));
        assert!(run(r#"{"latest":"0.0.1"}"#).contains("\"update_available\":false"));
        unsafe { lw_destroy(h) };
    }

    #[test]
    fn wall_apply_writes_profile_and_collection() {
        let root = std::env::temp_dir().join("ledwall-test-obs-config");
        let _ = std::fs::remove_dir_all(&root);
        // Seed a template profile (the way a real OBS install looks).
        let tpl_dir = root.join("basic").join("profiles").join("LED_Wall_2304x512");
        std::fs::create_dir_all(&tpl_dir).unwrap();
        std::fs::write(
            tpl_dir.join("basic.ini"),
            "[General]\nName=LED_Wall_2304x512\n\n[Video]\nBaseCX=2304\nBaseCY=512\nOutputCX=2304\nOutputCY=512\nFPSCommon=60\n",
        )
        .unwrap();

        let h = unsafe { lw_create(std::ptr::null()) };
        let act = CString::new("wall_apply").unwrap();
        let args = CString::new(format!(
            r#"{{"width":1152,"height":256,"wide":"blank","border":0,"config_dir":"{}"}}"#,
            root.display().to_string().replace('\\', "\\\\")
        ))
        .unwrap();
        let out = unsafe { lw_on_action(h, act.as_ptr(), args.as_ptr()) };
        let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
        assert!(s.contains("Applied LED_1152x256_Wall"), "result: {s}");
        let ini = std::fs::read_to_string(root.join("basic/profiles/LED_Wall_1152x256/basic.ini")).unwrap();
        assert!(ini.contains("Name=LED_Wall_1152x256") && ini.contains("BaseCX=1152") && ini.contains("OutputCY=256"));
        let coll = std::fs::read_to_string(root.join("basic/scenes/LED_1152x256_Wall.json")).unwrap();
        assert!(coll.contains("\"Main Service\"") && coll.contains("\"Left Zone\""));
        assert!(!coll.contains("\"Right Zone\""));

        // Second apply backs up the previous basic.ini.
        let out2 = unsafe { lw_on_action(h, act.as_ptr(), args.as_ptr()) };
        unsafe { lw_free_string(out2) };
        assert!(root.join("basic/profiles/LED_Wall_1152x256/basic.ini.bak").exists());

        unsafe { lw_free_string(out) };
        unsafe { lw_destroy(h) };
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn wall_build_writes_collection() {
        let h = unsafe { lw_create(std::ptr::null()) };
        let out_path = std::env::temp_dir().join("ledwall-test-collection.json");
        let act = CString::new("wall_build").unwrap();
        let args = CString::new(format!(
            r#"{{"width":1152,"height":256,"wide":"blank","border":0,"out":"{}"}}"#,
            out_path.display().to_string().replace('\\', "\\\\")
        ))
        .unwrap();
        let out = unsafe { lw_on_action(h, act.as_ptr(), args.as_ptr()) };
        let s = unsafe { std::ffi::CStr::from_ptr(out) }.to_str().unwrap().to_string();
        assert!(s.contains("Built LED_1152x256_Wall"), "result: {s}");
        let written = std::fs::read_to_string(&out_path).unwrap();
        assert!(written.contains("\"Main Service\"") && written.contains("\"Left Zone\""));
        unsafe { lw_free_string(out) };
        unsafe { lw_destroy(h) };
        let _ = std::fs::remove_file(&out_path);
    }
}
