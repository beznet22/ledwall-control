#pragma once

// Minimal shim support header (template plugin-support pattern, trimmed
// for the Rust-core architecture): Rust C ABI declarations (ARCH §5.3)
// plus the dock creation entry point implemented in dock_windows.cpp.

#ifdef __cplusplus
extern "C" {
#endif

const char *lw_shim_version(void);
void *lw_create(const void *callbacks);
void lw_destroy(void *handle);

#ifdef __cplusplus
}
#endif

#ifdef __cplusplus
// Creates and registers the LED Wall Control dock widgets with OBS.
// Called from obs_module_post_load (UI thread).
void create_ledwall_dock();
#endif
