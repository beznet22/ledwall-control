// Dock window (v0.1 Wall Builder slice): one dock with a Wall tab.
// Full tab set (Setup/Wall/ATEM/Stream/NovaStar/EDID/Settings/Remote
// Support) lands slice by slice; this wires shim → Rust core actions:
//   - on_ready    : core status line into the status label
//   - wall_build  : Build button → lw_on_action → core writes collection
#include "plugin-support.h"

#include <obs-frontend-api.h>
#include <obs-module.h>

#include <util/bmem.h>

#include <QComboBox>
#include <QDir>
#include <QFormLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QVector>
#include <QLabel>
#include <QMessageBox>
#include <QPushButton>
#include <QSpinBox>
#include <QStandardPaths>
#include <QTabWidget>
#include <QVBoxLayout>
#include <QWidget>

namespace {
QLabel *status_label = nullptr;
QLabel *setup_label = nullptr;
QTabWidget *tabs_widget = nullptr;
QComboBox *preset_combo = nullptr;
QVector<QPair<int, int>> preset_sizes; // aligned with preset_combo items (index 0 = manual)
QSpinBox *width_spin = nullptr;
QSpinBox *height_spin = nullptr;
QComboBox *wide_combo = nullptr;
QComboBox *border_combo = nullptr;
QPushButton *build_button = nullptr;

void on_ready_cb(void *ud, const char *text)
{
	auto *label = static_cast<QLabel *>(ud);
	if (label && text) {
		label->setText(QString::fromUtf8(text));
	}
}

/// OBS user config dir (<APPDATA>/obs-studio), derived from the current
/// profile path (.../basic/profiles/<name>) so no path is hard-coded.
QString obs_config_dir()
{
	char *profile_path = obs_frontend_get_current_profile_path();
	if (profile_path) {
		QDir dir(QString::fromUtf8(profile_path));
		bfree(profile_path);
		if (dir.cdUp() && dir.cdUp()) {
			return dir.absolutePath();
		}
	}
#if defined(Q_OS_WIN)
	return QDir::homePath() + "/AppData/Roaming/obs-studio";
#else
	return QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
#endif
}

void on_build_clicked()
{
	void *handle = ledwall_core_handle();
	if (!handle || !width_spin || !height_spin) {
		return;
	}
	const int w = width_spin->value();
	const int h = height_spin->value();
	const QString config_dir = obs_config_dir();

	const QString title = obs_module_text("LEDWallControl.ConfirmTitle");
	const QString body =
		QStringLiteral("%1\n\n%2\n%3")
			.arg(QString::fromUtf8(obs_module_text("LEDWallControl.ConfirmApply")))
			.arg(QStringLiteral("Profile: LED_Wall_%1x%2").arg(w).arg(h))
			.arg(config_dir);
	QWidget *parent = build_button ? build_button->window() : nullptr;
	const auto answer = QMessageBox::question(parent, title, body, QMessageBox::Yes | QMessageBox::No,
						  QMessageBox::No);
	if (answer != QMessageBox::Yes) {
		return;
	}

	QJsonObject args;
	args["width"] = w;
	args["height"] = h;
	args["wide"] = wide_combo ? wide_combo->currentText().toLower() : QStringLiteral("scripture");
	args["border"] = border_combo ? border_combo->currentIndex() : 1;
	args["config_dir"] = config_dir;

	const QByteArray json = QJsonDocument(args).toJson(QJsonDocument::Compact);
	char *result = lw_on_action(handle, "wall_apply", json.constData());
	if (result) {
		const QString text = QString::fromUtf8(result);
		if (status_label) {
			status_label->setText(text);
		}
		blog(LOG_INFO, "[ledwall-control] wall_apply: %s", result);
		lw_free_string(result);
		if (!text.startsWith("error")) {
			// Record the applied size as the layout choice (clears the
			// first-run prompt) and persist settings.
			QJsonObject done;
			done["width"] = w;
			done["height"] = h;
			const QByteArray done_json = QJsonDocument(done).toJson(QJsonDocument::Compact);
			char *done_result = lw_on_action(handle, "setup_complete", done_json.constData());
			if (done_result) {
				lw_free_string(done_result);
			}
			ledwall_save_settings();
			refresh_setup_status();
		}
	}
}
} // namespace

void populate_catalogue_presets()
{
	void *handle = ledwall_core_handle();
	if (!handle || !preset_combo) {
		return;
	}
	char *result = lw_on_action(handle, "catalogue_list", "{}");
	if (!result) {
		return;
	}
	const QString text = QString::fromUtf8(result);
	lw_free_string(result);
	const QJsonArray items = QJsonDocument::fromJson(text.toUtf8()).array();
	for (const QJsonValue &item : items) {
		const QJsonObject obj = item.toObject();
		QString label = obj.value("label").toString();
		if (!obj.value("verified").toBool(true)) {
			label += " (unverified)";
		}
		preset_combo->addItem(label);
		preset_sizes.append({obj.value("width").toInt(), obj.value("height").toInt()});
	}
	// Default to the 18x2 preset when present (matches spin defaults).
	for (int i = 1; i < preset_sizes.size(); i++) {
		if (preset_sizes[i].first == 2304 && preset_sizes[i].second == 512) {
			preset_combo->setCurrentIndex(i);
			break;
		}
	}
}

void refresh_setup_status()
{
	void *handle = ledwall_core_handle();
	if (!handle) {
		return;
	}
	char *result = lw_on_action(handle, "setup_status", "{}");
	if (!result) {
		return;
	}
	const QString json = QString::fromUtf8(result);
	lw_free_string(result);
	const bool needs = json.contains("\"needs_setup\":true");
	if (setup_label) {
		setup_label->setText(obs_module_text(needs ? "LEDWallControl.SetupNeeds" : "LEDWallControl.SetupDone"));
	}
	if (needs && tabs_widget) {
		tabs_widget->setCurrentIndex(0);
	}
}

const LwCallbacks *ledwall_callbacks()
{
	static LwCallbacks cb;
	cb.on_ready = on_ready_cb;
	cb.on_action = nullptr;
	cb.on_text_changed = nullptr;
	cb.on_selection_changed = nullptr;
	cb.on_tab_changed = nullptr;
	cb.ud = status_label;
	return &cb;
}

void create_ledwall_dock()
{
	auto *dock = new QWidget();
	auto *dock_layout = new QVBoxLayout(dock);

	auto *tabs = new QTabWidget(dock);
	tabs_widget = tabs;

	// Setup tab (first): first-load prompt until a wall layout is chosen.
	auto *setup_tab = new QWidget(tabs);
	auto *setup_layout = new QVBoxLayout(setup_tab);
	setup_label = new QLabel(obs_module_text("LEDWallControl.SetupNeeds"), setup_tab);
	setup_label->setWordWrap(true);
	setup_layout->addWidget(setup_label);
	auto *goto_wall = new QPushButton(obs_module_text("LEDWallControl.GoToWallTab"), setup_tab);
	QObject::connect(goto_wall, &QPushButton::clicked, tabs, [tabs]() { tabs->setCurrentIndex(1); });
	setup_layout->addWidget(goto_wall);
	setup_tab->setLayout(setup_layout);
	tabs->addTab(setup_tab, obs_module_text("LEDWallControl.SetupTab"));

	auto *wall_tab = new QWidget(tabs);
	auto *form = new QFormLayout(wall_tab);

	width_spin = new QSpinBox(wall_tab);
	width_spin->setRange(128, 16384);
	width_spin->setValue(2304);
	height_spin = new QSpinBox(wall_tab);
	height_spin->setRange(64, 4096);
	height_spin->setValue(512);
	wide_combo = new QComboBox(wall_tab);
	wide_combo->addItems({"Scripture", "Camera", "Branding", "Backdrop", "Blank"});
	border_combo = new QComboBox(wall_tab);
	border_combo->addItems({"Off", "Style 1", "Style 2", "Style 3", "Style 4", "Style 5"});
	border_combo->setCurrentIndex(1);

	preset_combo = new QComboBox(wall_tab);
	preset_combo->addItem(obs_module_text("LEDWallControl.ManualSize"));
	preset_sizes.append({0, 0});
	QObject::connect(preset_combo, &QComboBox::currentIndexChanged, wall_tab, [](int idx) {
		if (idx > 0 && idx < preset_sizes.size() && width_spin && height_spin) {
			width_spin->setValue(preset_sizes[idx].first);
			height_spin->setValue(preset_sizes[idx].second);
		}
	});
	form->addRow(obs_module_text("LEDWallControl.WallPreset"), preset_combo);
	form->addRow(obs_module_text("LEDWallControl.Width"), width_spin);
	form->addRow(obs_module_text("LEDWallControl.Height"), height_spin);
	form->addRow(obs_module_text("LEDWallControl.WideSource"), wide_combo);
	form->addRow(obs_module_text("LEDWallControl.BorderStyle"), border_combo);

	build_button = new QPushButton(obs_module_text("LEDWallControl.BuildCollection"), wall_tab);
	QObject::connect(build_button, &QPushButton::clicked, &on_build_clicked);
	form->addRow(build_button);

	wall_tab->setLayout(form);
	tabs->addTab(wall_tab, obs_module_text("LEDWallControl.WallTab"));

	status_label = new QLabel(obs_module_text("LEDWallControl.CoreStarting"), dock);
	status_label->setWordWrap(true);

	dock_layout->addWidget(tabs);
	dock_layout->addWidget(status_label);
	dock->setLayout(dock_layout);

	const bool added = obs_frontend_add_dock_by_id("ledwall_control_dock", "LED Wall Control", dock);
	blog(LOG_INFO, "[ledwall-control] dock registration %s", added ? "ok" : "FAILED (duplicate id?)");
}
