#pragma once

// Shim ↔ Rust core ABI (ARCH §5.3). The LwCallbacks layout MUST match
// crates/plugin/src/lib.rs (#[repr(C)]) field-for-field.

#ifdef __cplusplus
extern "C" {
#endif

typedef void (*lw_on_ready_cb)(void *ud, const char *text);
typedef void (*lw_on_action_cb)(void *ud, const char *action, const char *arg);
typedef void (*lw_on_text_changed_cb)(void *ud, const char *id, const char *text);
typedef void (*lw_on_selection_changed_cb)(void *ud, const char *id, int index);
typedef void (*lw_on_tab_changed_cb)(void *ud, const char *tab);

typedef struct LwCallbacks {
	lw_on_ready_cb on_ready;
	lw_on_action_cb on_action;
	lw_on_text_changed_cb on_text_changed;
	lw_on_selection_changed_cb on_selection_changed;
	lw_on_tab_changed_cb on_tab_changed;
	void *ud;
} LwCallbacks;

const char *lw_shim_version(void);
void *lw_create(const LwCallbacks *callbacks);
void lw_destroy(void *handle);
char *lw_on_action(void *handle, const char *action, const char *args_json);
void lw_free_string(char *p);
// Returns 1 when the JSON was accepted as settings, 0 otherwise.
int lw_apply_settings_json(void *handle, const char *json);

#ifdef __cplusplus
}
#endif

#ifdef __cplusplus
class QJsonObject;

// Refresh the Remote Support tab from a core action result.
void ledwall_remote_refresh(const char *action, const QJsonObject &args);

// Creates and registers the LED Wall Control dock widgets with OBS.
// Called from obs_module_post_load (UI thread), BEFORE lw_create so the
// on_ready callback lands in a live status label.
void create_ledwall_dock();

// Static callback table for lw_create (ud = dock status label).
const LwCallbacks *ledwall_callbacks();

// Core handle owned by plugin-main.cpp (valid after post_load).
void *ledwall_core_handle();

// Query core setup state; updates the Setup tab label and selects the
// Setup tab on first run. Call after lw_create in post_load.
void refresh_setup_status();

// Persist core settings to <module config>/settings.json (no secrets —
// core schema carries credential references only).
void ledwall_save_settings();

// Register frontend hotkeys (src/hotkeys.cpp). Call in post_load.
void register_ledwall_hotkeys();

// Fill the Wall preset combo from the core catalogue. Call after lw_create.
void populate_catalogue_presets();

// Fill Settings-tab controls from core state. Call after lw_create.
void populate_settings();
#endif
