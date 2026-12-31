// LED Wall Control — module entry points (C++ shim, ARCH §5).
// The shim owns libobs module lifecycle entry points and forwards into
// the Rust core via the §5.3 C ABI. No business logic lives here.
#include <obs-module.h>
#include <obs-frontend-api.h>

#include "plugin-support.h"

OBS_DECLARE_MODULE()
OBS_MODULE_USE_DEFAULT_LOCALE("ledwall-control", "en-US")

static void *ledwall_handle = nullptr;

bool obs_module_load(void)
{
    const char *abi = lw_shim_version();
    blog(LOG_INFO, "[ledwall-control] loading (abi %s)", abi ? abi : "?");
    return true;
}

void obs_module_post_load(void)
{
    // Dock first: lw_create fires on_ready into the dock's status label.
    create_ledwall_dock();
    ledwall_handle = lw_create(ledwall_callbacks());
    refresh_setup_status();
}

void *ledwall_core_handle(void)
{
    return ledwall_handle;
}

void obs_module_unload(void)
{
    if (ledwall_handle) {
        lw_destroy(ledwall_handle);
        ledwall_handle = nullptr;
    }
    blog(LOG_INFO, "[ledwall-control] unloaded");
}
