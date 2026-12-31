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

/// ABI version string the shim checks at load (`lw_shim_version`).
pub const ABI_VERSION: &str = "ledwall-abi-v1";

/// Opaque handle returned to the shim (owns core state + callback copy).
pub struct LwHandle {
    cb: LwCallbacks,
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
    let handle = Box::into_raw(Box::new(LwHandle { cb }));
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
