//! Plugin core entry points (ARCH §5.3 C ABI).
//!
//! STATUS (M0): ABI stubs only — the C++ shim (src/plugin-main.cpp) owns
//! the libobs module entry points and calls these; dock/widget wiring
//! lands with the Phase 0 shim spike once VS/Qt toolchains are in
//! (see PROGRESS.md). No libobs symbols are referenced yet, so this crate
//! builds headless.

use std::ffi::c_void;

/// ABI version string the shim checks at load (`lw_shim_version`).
pub const ABI_VERSION: &str = "ledwall-abi-v1";

/// Opaque handle returned to the shim (owns core state; null in M0 stub).
pub struct LwHandle {
    _private: (),
}

/// Shim → core callback table (ARCH §5.3). Pointers are shim-owned;
/// core must only call them on the UI thread during the call.
#[repr(C)]
pub struct LwCallbacks {
    pub on_ready: Option<extern "C" fn(*mut c_void)>,
    pub on_action: Option<extern "C" fn(*mut c_void, *const std::ffi::c_char, *const std::ffi::c_char)>,
    pub on_text_changed: Option<extern "C" fn(*mut c_void, *const std::ffi::c_char, *const std::ffi::c_char)>,
    pub on_selection_changed: Option<extern "C" fn(*mut c_void, *const std::ffi::c_char, std::ffi::c_int)>,
    pub on_tab_changed: Option<extern "C" fn(*mut c_void, *const std::ffi::c_char)>,
    pub ud: *mut c_void,
}

/// # Safety
/// Called once by the shim at module load with a valid callbacks pointer
/// that outlives the handle. M0 stub: stores nothing, returns a handle.
#[no_mangle]
pub unsafe extern "C" fn lw_create(_cb: *const LwCallbacks) -> *mut LwHandle {
    Box::into_raw(Box::new(LwHandle { _private: () }))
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
pub extern "C" fn lw_shim_version() -> *const std::ffi::c_char {
    // NUL-terminated literal; never freed by the shim.
    b"ledwall-abi-v1\0".as_ptr() as *const std::ffi::c_char
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
