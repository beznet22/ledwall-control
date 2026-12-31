// LED Wall Control — module entry points (C++ shim, ARCH §5).
// The shim owns libobs module lifecycle entry points and forwards into
// the Rust core via the §5.3 C ABI. No business logic lives here.
// Settings persistence: <module config>/settings.json loaded at
// post-load, saved via ledwall_save_settings() after successful applies.
#include <obs-module.h>
#include <obs-frontend-api.h>
#include <util/bmem.h>

#include <QFile>
#include <QJsonObject>

#include "plugin-support.h"

OBS_DECLARE_MODULE()
OBS_MODULE_USE_DEFAULT_LOCALE("ledwall-control", "en-US")

static void *ledwall_handle = nullptr;

static QString settings_file_path()
{
	char *path = obs_module_config_path("settings.json");
	if (!path) {
		return {};
	}
	QString result = QString::fromUtf8(path);
	bfree(path);
	return result;
}

static void load_settings_file()
{
	if (!ledwall_handle) {
		return;
	}
	const QString path = settings_file_path();
	if (path.isEmpty()) {
		return;
	}
	QFile file(path);
	if (!file.open(QIODevice::ReadOnly | QIODevice::Text)) {
		return; // first run: no settings file yet
	}
	const QByteArray data = file.readAll();
	const int ok = lw_apply_settings_json(ledwall_handle, data.constData());
	blog(LOG_INFO, "[ledwall-control] settings load %s (%s)", ok ? "ok" : "FAILED (defaults kept)", path.toUtf8().constData());
}

void ledwall_save_settings()
{
	if (!ledwall_handle) {
		return;
	}
	const QString path = settings_file_path();
	if (path.isEmpty()) {
		return;
	}
	char *json = lw_on_action(ledwall_handle, "settings_json", "{}");
	if (!json) {
		return;
	}
	QFile file(path);
	if (file.open(QIODevice::WriteOnly | QIODevice::Text)) {
		file.write(json);
		blog(LOG_INFO, "[ledwall-control] settings saved (%s)", path.toUtf8().constData());
	}
	lw_free_string(json);
}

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
	load_settings_file();
	populate_catalogue_presets();
	populate_settings();
	ledwall_remote_refresh("remote_status", QJsonObject{});
	refresh_setup_status();
	register_ledwall_hotkeys();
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
