// Frontend hotkeys (ARCH §8.3): preset recall (F2/F5 seed recipes) and
// border styles (Ctrl+1..5, Ctrl+6 = Off). The Rust core owns the plan
// (preset_plan/border_plan actions); this file only executes visibility
// flips against the live scene graph.
#include "plugin-support.h"

#include <obs.h>
#include <obs-module.h>
#include <obs-hotkey.h>
#include <obs-interaction.h>

#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

namespace {

QString call_core(const char *action, const QJsonObject &args)
{
	void *handle = ledwall_core_handle();
	if (!handle) {
		return {};
	}
	const QByteArray json = QJsonDocument(args).toJson(QJsonDocument::Compact);
	char *result = lw_on_action(handle, action, json.constData());
	if (!result) {
		return {};
	}
	QString text = QString::fromUtf8(result);
	lw_free_string(result);
	return text;
}

struct ZoneCtx {
	QString wanted; // empty = hide all
};

bool zone_item_cb(obs_scene_t *, obs_sceneitem_t *item, void *data)
{
	auto *ctx = static_cast<ZoneCtx *>(data);
	obs_source_t *src = obs_sceneitem_get_source(item);
	const char *name = src ? obs_source_get_name(src) : nullptr;
	const bool show = !ctx->wanted.isEmpty() && name && ctx->wanted == QString::fromUtf8(name);
	obs_sceneitem_set_visible(item, show);
	return true;
}

struct BorderCtx {
	int style; // 0 = all hidden, 1..5 = style index
	int index = 0;
};

bool border_item_cb(obs_scene_t *, obs_sceneitem_t *item, void *data)
{
	auto *ctx = static_cast<BorderCtx *>(data);
	ctx->index += 1;
	obs_sceneitem_set_visible(item, ctx->style >= 1 && ctx->index == ctx->style);
	return true;
}

void apply_border_style(int style)
{
	obs_scene_t *scene = obs_get_scene_by_name("Border Frame");
	if (!scene) {
		return;
	}
	BorderCtx ctx{style, 0};
	obs_scene_enum_items(scene, border_item_cb, &ctx);
	obs_scene_release(scene);
}

void apply_zone_scene(const QString &scene_name, const QString &wanted_source)
{
	obs_scene_t *scene = obs_get_scene_by_name(scene_name.toUtf8().constData());
	if (!scene) {
		return;
	}
	ZoneCtx ctx{wanted_source};
	obs_scene_enum_items(scene, zone_item_cb, &ctx);
	obs_scene_release(scene);
}

void apply_plan_json(const QString &json_text)
{
	const QJsonDocument doc = QJsonDocument::fromJson(json_text.toUtf8());
	const QJsonObject plan = doc.object();
	const QJsonObject zones = plan.value("zones").toObject();
	for (auto it = zones.begin(); it != zones.end(); ++it) {
		const QString wanted = it.value().isString() ? it.value().toString() : QString{};
		apply_zone_scene(it.key(), wanted);
	}
	const QString wide = plan.value("wide").isString() ? plan.value("wide").toString() : QString{};
	if (plan.contains("wide")) {
		apply_zone_scene("Wide Video", wide);
	}
	if (plan.contains("border_style")) {
		apply_border_style(plan.value("border_style").toInt());
	}
}

void preset_hotkey(void *data, obs_hotkey_id, obs_hotkey_t *, bool pressed)
{
	if (!pressed) {
		return;
	}
	const char *preset_id = static_cast<const char *>(data);
	QJsonObject args;
	args["preset_id"] = QString::fromUtf8(preset_id);
	const QString plan = call_core("preset_plan", args);
	if (plan.isEmpty() || plan.startsWith("error")) {
		blog(LOG_WARNING, "[ledwall-control] preset_plan(%s): %s", preset_id, plan.toUtf8().constData());
		return;
	}
	apply_plan_json(plan);
	blog(LOG_INFO, "[ledwall-control] preset '%s' applied live", preset_id);
}

int border_style_values[6] = {1, 2, 3, 4, 5, 0};

void border_hotkey(void *data, obs_hotkey_id, obs_hotkey_t *, bool pressed)
{
	if (!pressed) {
		return;
	}
	const int style = *static_cast<int *>(data);
	QJsonObject args;
	args["style"] = style;
	const QString plan = call_core("border_plan", args);
	if (plan.isEmpty() || plan.startsWith("error")) {
		return;
	}
	apply_border_style(style);
	blog(LOG_INFO, "[ledwall-control] border style %d applied live", style);
}

void bind_key(obs_hotkey_id id, obs_key_t key, uint32_t modifiers)
{
	obs_key_combination_t combo;
	combo.key = key;
	combo.modifiers = modifiers;
	obs_hotkey_load_bindings(id, &combo, 1);
}

} // namespace

void register_ledwall_hotkeys()
{
	const obs_hotkey_id sermon = obs_hotkey_register_frontend("ledwall_preset_sermon", "LED Wall Control: preset Sermon",
								 preset_hotkey, (void *)"sermon");
	bind_key(sermon, OBS_KEY_F5, 0);

	const obs_hotkey_id worship =
		obs_hotkey_register_frontend("ledwall_preset_worship", "LED Wall Control: preset Worship", preset_hotkey, (void *)"worship");
	bind_key(worship, OBS_KEY_F2, 0);

	const obs_key_t digit_keys[6] = {OBS_KEY_1, OBS_KEY_2, OBS_KEY_3, OBS_KEY_4, OBS_KEY_5, OBS_KEY_6};
	for (int i = 0; i < 6; i++) {
		char name[32];
		snprintf(name, sizeof(name), "ledwall_border_%d", i + 1);
		const obs_hotkey_id id = obs_hotkey_register_frontend(name, "LED Wall Control: border style", border_hotkey,
								      &border_style_values[i]);
		bind_key(id, digit_keys[i], INTERACT_CONTROL_KEY);
	}
	blog(LOG_INFO, "[ledwall-control] hotkeys registered (F5 sermon, F2 worship, Ctrl+1..6 border)");
}
