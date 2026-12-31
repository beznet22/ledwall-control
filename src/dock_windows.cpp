// Dock window (v0.1 Wall Builder slice): one dock with a Wall tab.
// Full tab set (Setup/Wall/ATEM/Stream/NovaStar/EDID/Settings/Remote
// Support) lands slice by slice; this wires shim → Rust core actions:
//   - on_ready    : core status line into the status label
//   - wall_build  : Build button → lw_on_action → core writes collection
#include "plugin-support.h"

#include <obs-frontend-api.h>
#include <obs-module.h>

#include <QComboBox>
#include <QDir>
#include <QFormLayout>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QPushButton>
#include <QSpinBox>
#include <QTabWidget>
#include <QVBoxLayout>
#include <QWidget>

namespace {
QLabel *status_label = nullptr;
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

void on_build_clicked()
{
	void *handle = ledwall_core_handle();
	if (!handle || !width_spin || !height_spin) {
		return;
	}
	// Spike path: temp dir. Real destination (OBS scenes dir, chosen by
	// the profile builder) arrives with the installer/profile slice.
	const QString out_path = QDir::tempPath() + "/ledwall-control-collection.json";

	QJsonObject args;
	args["width"] = width_spin->value();
	args["height"] = height_spin->value();
	args["wide"] = wide_combo ? wide_combo->currentText().toLower() : QStringLiteral("scripture");
	args["border"] = border_combo ? border_combo->currentIndex() : 1;
	args["out"] = out_path;

	const QByteArray json = QJsonDocument(args).toJson(QJsonDocument::Compact);
	char *result = lw_on_action(handle, "wall_build", json.constData());
	if (result) {
		if (status_label) {
			status_label->setText(QString::fromUtf8(result));
		}
		blog(LOG_INFO, "[ledwall-control] wall_build: %s", result);
		lw_free_string(result);
	}
}
} // namespace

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
