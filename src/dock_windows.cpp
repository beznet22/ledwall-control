// Dock window (v0.1 Wall Builder slice): one dock with a Wall tab.
// Full tab set (Setup/Wall/ATEM/Stream/NovaStar/EDID/Settings/Remote
// Support) lands slice by slice; this wires shim → Rust core actions:
//   - on_ready    : core status line into the status label
//   - wall_build  : Build button → lw_on_action → core writes collection
#include "plugin-support.h"

#include <obs-frontend-api.h>
#include <obs-module.h>

#include <util/bmem.h>
#include <util/config-file.h>

#include <QCheckBox>
#include <QComboBox>
#include <QDir>
#include <QFormLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QVector>
#include <QFileInfo>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QProcess>
#include <QTemporaryFile>
#include <QPushButton>
#include <QSpinBox>
#include <QStandardPaths>
#include <QTabWidget>
#include <QVBoxLayout>
#include <QWidget>

namespace {
QLabel *status_label = nullptr;
QLabel *edid_label = nullptr;
QLabel *atem_label = nullptr;
QSpinBox *atem_input_spin = nullptr;
QLineEdit *stream_url_edit = nullptr;
QLineEdit *stream_key_edit = nullptr;
QLabel *novastar_label = nullptr;
QComboBox *settings_mode_combo = nullptr;
QCheckBox *settings_update_check = nullptr;
QLineEdit *settings_atem_edit = nullptr;
QLabel *settings_label = nullptr;
QLabel *remote_label = nullptr;
QCheckBox *remote_consent_check = nullptr;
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

/// Helper binary sibling to this module DLL (packaged payload layout).
QString helper_path()
{
	const char *dll = obs_get_module_binary_path(obs_current_module());
	if (!dll) {
		return {};
	}
	const QFileInfo info(QString::fromUtf8(dll));
#if defined(Q_OS_WIN)
	return info.absolutePath() + "/helper.exe";
#else
	return info.absolutePath() + "/helper";
#endif
}

/// Run the EDID helper; returns exit code (or -1) and captures stdout.
/// Elevated runs go through PowerShell Start-Process -Verb RunAs with
/// stdout redirected to a temp file (Windows); elsewhere direct.
int run_helper(const QStringList &args, bool elevate, QString &out_text)
{
	const QString helper = helper_path();
	out_text.clear();
	if (helper.isEmpty() || !QFileInfo::exists(helper)) {
		out_text = QStringLiteral("helper not found beside plugin: %1").arg(helper);
		return -1;
	}
#if defined(Q_OS_WIN)
	if (elevate) {
		QTemporaryFile tmp;
		if (!tmp.open()) {
			out_text = "temp file failed";
			return -1;
		}
		const QString tmp_path = tmp.fileName();
		tmp.close();
		QStringList quoted;
		for (const QString &a : args) {
			quoted << "'" + QString(a).replace("'", "''") + "'";
		}
		const QString script =
			QStringLiteral("$p = Start-Process -FilePath '%1' -ArgumentList @(%2) -Verb RunAs -Wait -PassThru -RedirectStandardOutput '%3'; exit $p.ExitCode")
				.arg(QString(helper).replace("'", "''"), quoted.join(","), tmp_path);
		QProcess ps;
		ps.start("powershell.exe", {"-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script});
		if (!ps.waitForFinished(120000)) {
			out_text = "elevated helper timed out";
			return -1;
		}
		QFile f(tmp_path);
		if (f.open(QIODevice::ReadOnly | QIODevice::Text)) {
			out_text = QString::fromUtf8(f.readAll()).trimmed();
		}
		return ps.exitCode();
	}
#endif
	QProcess proc;
	proc.start(helper, args);
	if (!proc.waitForFinished(30000)) {
		out_text = "helper timed out";
		return -1;
	}
	out_text = QString::fromUtf8(proc.readAllStandardOutput()).trimmed();
	return proc.exitCode();
}

QString summarize_helper_json(const QString &text)
{
	const QJsonDocument doc = QJsonDocument::fromJson(text.toUtf8());
	if (!doc.isObject()) {
		return text.left(300);
	}
	const QJsonObject obj = doc.object();
	if (obj.contains("devices")) {
		int matched = 0;
		for (const QJsonValue &d : obj.value("devices").toArray()) {
			if (d.toObject().value("matched").toBool()) {
				matched++;
			}
		}
		return QStringLiteral("status: %1, displays seen: %2, NovaStar matches: %3")
			.arg(obj.value("status").toString(), QString::number(obj.value("devices").toArray().size()), QString::number(matched));
	}
	return QStringLiteral("status: %1 — %2")
		.arg(obj.value("status").toString(), obj.value("detail").toString())
		.left(300);
}

void on_edid_status()
{
	QString out;
	const int code = run_helper({"status"}, false, out);
	if (edid_label) {
		edid_label->setText(out.isEmpty() ? QStringLiteral("helper exit %1").arg(code) : summarize_helper_json(out));
	}
}

void on_sync_check()
{
	// EDID override state from helper status (matched device).
	QString helper_out;
	run_helper({"status"}, false, helper_out);
	QJsonValue edid_override; // null when unknown
	const QJsonObject hobj = QJsonDocument::fromJson(helper_out.toUtf8()).object();
	for (const QJsonValue &d : hobj.value("devices").toArray()) {
		const QJsonObject dev = d.toObject();
		if (dev.value("matched").toBool()) {
			edid_override = dev.value("override_on");
			break;
		}
	}
	// Profile video settings from the frontend profile config.
	config_t *cfg = obs_frontend_get_profile_config();
	auto get_int = [&](const char *key) -> int {
		return cfg ? (int)config_get_int(cfg, "Video", key) : 0;
	};
	int fps_num = get_int("FPSNum");
	int fps_den = get_int("FPSDen");
	if (fps_num <= 0) {
		fps_num = get_int("FPSCommon");
		fps_den = 1;
	}
	QJsonObject args;
	args["profile_width"] = get_int("BaseCX");
	args["profile_height"] = get_int("BaseCY");
	args["fps_num"] = fps_num;
	args["fps_den"] = fps_den;
	args["wall_width"] = width_spin ? width_spin->value() : 2304;
	args["wall_height"] = height_spin ? height_spin->value() : 512;
	if (!edid_override.isNull()) {
		args["edid_override"] = edid_override.toBool();
	}
	void *handle = ledwall_core_handle();
	if (!handle) {
		return;
	}
	const QByteArray json = QJsonDocument(args).toJson(QJsonDocument::Compact);
	char *result = lw_on_action(handle, "sync_check", json.constData());
	if (!result) {
		return;
	}
	const QString text = QString::fromUtf8(result);
	lw_free_string(result);
	const QJsonObject report = QJsonDocument::fromJson(text.toUtf8()).object();
	if (edid_label) {
		if (report.value("ok").toBool()) {
			edid_label->setText(obs_module_text("LEDWallControl.SyncOk"));
		} else {
			QStringList lines;
			for (const QJsonValue &issue : report.value("issues").toArray()) {
				lines << ("• " + issue.toString());
			}
			edid_label->setText(lines.join("\n"));
		}
	}
}

void on_edid_apply_or_reset(bool apply)
{
	const int w = width_spin ? width_spin->value() : 2304;
	const int h = height_spin ? height_spin->value() : 512;
	QWidget *parent = build_button ? build_button->window() : nullptr;
	const QString body = apply
					   ? QStringLiteral("Add EDID timing %1x%2@60 for the NovaStar HDMI input? Windows will prompt for admin rights and the display driver will restart (screen flickers).")
							 .arg(w)
							 .arg(h)
					   : QStringLiteral("Remove the EDID override for the NovaStar HDMI input? Windows will prompt for admin rights and the display driver will restart (screen flickers).");
	if (QMessageBox::question(parent, obs_module_text("LEDWallControl.ConfirmTitle"), body, QMessageBox::Yes | QMessageBox::No,
				  QMessageBox::No) != QMessageBox::Yes) {
		return;
	}
	QStringList args = apply ? QStringList{"apply", "--timings", QStringLiteral("%1:%2:60").arg(w).arg(h)} : QStringList{"reset"};
	QString out;
	const int code = run_helper(args, true, out);
	if (edid_label) {
		edid_label->setText(out.isEmpty() ? QStringLiteral("helper exit %1").arg(code) : summarize_helper_json(out));
	}
	blog(LOG_INFO, "[ledwall-control] helper %s exit=%d", apply ? "apply" : "reset", code);
}

QString atem_call(const char *action, const QJsonObject &args)
{
	void *handle = ledwall_core_handle();
	if (!handle) {
		return QStringLiteral("error: core not ready");
	}
	const QByteArray json = QJsonDocument(args).toJson(QJsonDocument::Compact);
	char *result = lw_on_action(handle, action, json.constData());
	if (!result) {
		return QStringLiteral("error: no result");
	}
	QString text = QString::fromUtf8(result);
	lw_free_string(result);
	if (text.startsWith("error")) {
		return text;
	}
	const QJsonDocument doc = QJsonDocument::fromJson(text.toUtf8());
	if (!doc.isObject()) {
		return text.left(300);
	}
	const QJsonObject o = doc.object();
	if (!o.value("connected").toBool()) {
		return QStringLiteral("%1: %2").arg(obs_module_text("LEDWallControl.ATEMNotConnected"), o.value("state").toString());
	}
	const QJsonObject streaming = o.value("streaming").toObject();
	return QStringLiteral("PVW %1   PGM %2   videoMode=%3   60p=%4   stream %5 kbps (cache %6, %7s)   inputs: %8")
		.arg(o.value("preview").toInt())
		.arg(o.value("program").toInt())
		.arg(o.value("video_mode").toInt())
		.arg(o.value("is_60p").toBool() ? "yes" : "NO")
		.arg(streaming.value("bitrate_kbps").toInt())
		.arg(streaming.value("cache_used").toInt())
		.arg(streaming.value("uptime_secs").toInt())
		.arg(o.value("inputs").toArray().size());
}

void atem_refresh(const char *action)
{
	const QString summary = atem_call(action, QJsonObject{});
	if (atem_label) {
		atem_label->setText(summary);
	}
}

void remote_refresh(const char *action, const QJsonObject &args)
{
	void *handle = ledwall_core_handle();
	if (!handle || !remote_label) {
		return;
	}
	const QByteArray json = QJsonDocument(args).toJson(QJsonDocument::Compact);
	char *result = lw_on_action(handle, action, json.constData());
	if (!result) {
		return;
	}
	const QString text = QString::fromUtf8(result);
	lw_free_string(result);
	if (text.startsWith("error")) {
		remote_label->setText(text);
		return;
	}
	const QJsonObject o = QJsonDocument::fromJson(text.toUtf8()).object();
	if (remote_consent_check) {
		remote_consent_check->setChecked(o.value("allow_actions").toBool());
	}
	QStringList lines;
	lines << QStringLiteral("%1: %2")
				 .arg(obs_module_text("LEDWallControl.RemoteSessionState"),
				      o.value("active").toBool() ? obs_module_text("LEDWallControl.RemoteActive") : obs_module_text("LEDWallControl.RemoteInactive"));
	if (o.value("active").toBool()) {
		lines << QStringLiteral("%1: %2").arg(obs_module_text("LEDWallControl.RemoteOperator"), o.value("operator").toString());
	}
	lines << QStringLiteral("%1: %2")
				 .arg(obs_module_text("LEDWallControl.RemoteAllowActions"),
				      o.value("allow_actions").toBool() ? obs_module_text("LEDWallControl.RemoteYes") : obs_module_text("LEDWallControl.RemoteNo"));
	const QJsonArray audit = o.value("audit_tail").toArray();
	for (int i = audit.size() - 1; i >= 0 && i >= audit.size() - 5; --i) {
		lines << QStringLiteral("• ") + audit.at(i).toString();
	}
	remote_label->setText(lines.join("\n"));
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

void populate_settings()
{
	void *handle = ledwall_core_handle();
	if (!handle) {
		return;
	}
	char *result = lw_on_action(handle, "setup_status", "{}");
	if (!result) {
		return;
	}
	const QString text = QString::fromUtf8(result);
	lw_free_string(result);
	const QJsonObject o = QJsonDocument::fromJson(text.toUtf8()).object();
	if (settings_mode_combo) {
		const int idx = settings_mode_combo->findText(o.value("mode").toString());
		if (idx >= 0) {
			settings_mode_combo->setCurrentIndex(idx);
		}
	}
	if (settings_update_check) {
		settings_update_check->setChecked(o.value("update_check").toBool());
	}
	if (settings_atem_edit) {
		settings_atem_edit->setText(o.value("atem_address").toString());
	}
}

void ledwall_remote_refresh(const char *action, const QJsonObject &args)
{
	remote_refresh(action, args);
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

	// EDID tab (v0.2): status + elevated apply/reset via the helper binary.
	auto *edid_tab = new QWidget(tabs);
	auto *edid_layout = new QVBoxLayout(edid_tab);
	auto *edid_help = new QLabel(obs_module_text("LEDWallControl.EDIDHelp"), edid_tab);
	edid_help->setWordWrap(true);
	edid_layout->addWidget(edid_help);
	edid_label = new QLabel(obs_module_text("LEDWallControl.CoreStarting"), edid_tab);
	edid_label->setWordWrap(true);
	edid_layout->addWidget(edid_label);
	auto *edid_status_btn = new QPushButton(obs_module_text("LEDWallControl.EDIDStatus"), edid_tab);
	QObject::connect(edid_status_btn, &QPushButton::clicked, &on_edid_status);
	edid_layout->addWidget(edid_status_btn);
	auto *edid_apply_btn = new QPushButton(obs_module_text("LEDWallControl.EDIDApply"), edid_tab);
	QObject::connect(edid_apply_btn, &QPushButton::clicked, edid_tab, []() { on_edid_apply_or_reset(true); });
	edid_layout->addWidget(edid_apply_btn);
	auto *sync_btn = new QPushButton(obs_module_text("LEDWallControl.SyncCheck"), edid_tab);
	QObject::connect(sync_btn, &QPushButton::clicked, &on_sync_check);
	edid_layout->addWidget(sync_btn);
	auto *edid_reset_btn = new QPushButton(obs_module_text("LEDWallControl.EDIDReset"), edid_tab);
	QObject::connect(edid_reset_btn, &QPushButton::clicked, edid_tab, []() { on_edid_apply_or_reset(false); });
	edid_layout->addWidget(edid_reset_btn);
	edid_tab->setLayout(edid_layout);
	tabs->addTab(edid_tab, obs_module_text("LEDWallControl.EDIDTab"));

	// ATEM tab (v0.5 start): connect/poll + preview/program bus control.
	auto *atem_tab = new QWidget(tabs);
	auto *atem_layout = new QVBoxLayout(atem_tab);
	auto *atem_help = new QLabel(obs_module_text("LEDWallControl.ATEMHelp"), atem_tab);
	atem_help->setWordWrap(true);
	atem_layout->addWidget(atem_help);
	atem_label = new QLabel(obs_module_text("LEDWallControl.ATEMNotConnected"), atem_tab);
	atem_label->setWordWrap(true);
	atem_layout->addWidget(atem_label);
	auto *atem_connect_btn = new QPushButton(obs_module_text("LEDWallControl.ATEMConnect"), atem_tab);
	QObject::connect(atem_connect_btn, &QPushButton::clicked, atem_tab, []() { atem_refresh("atem_connect"); });
	atem_layout->addWidget(atem_connect_btn);
	auto *atem_poll_btn = new QPushButton(obs_module_text("LEDWallControl.ATEMRefresh"), atem_tab);
	QObject::connect(atem_poll_btn, &QPushButton::clicked, atem_tab, []() { atem_refresh("atem_poll"); });
	atem_layout->addWidget(atem_poll_btn);
	atem_input_spin = new QSpinBox(atem_tab);
	atem_input_spin->setRange(0, 3000);
	atem_input_spin->setValue(1);
	auto *atem_form = new QFormLayout();
	atem_form->addRow(obs_module_text("LEDWallControl.ATEMInput"), atem_input_spin);
	auto *atem_pvw_btn = new QPushButton(obs_module_text("LEDWallControl.ATEMPreview"), atem_tab);
	QObject::connect(atem_pvw_btn, &QPushButton::clicked, atem_tab, []() {
		QJsonObject args;
		args["input"] = atem_input_spin ? atem_input_spin->value() : 0;
		if (atem_label) {
			atem_label->setText(atem_call("atem_preview", args));
		}
	});
	atem_form->addRow(atem_pvw_btn);
	auto *atem_pgm_btn = new QPushButton(obs_module_text("LEDWallControl.ATEMProgram"), atem_tab);
	QObject::connect(atem_pgm_btn, &QPushButton::clicked, atem_tab, []() {
		QJsonObject args;
		args["input"] = atem_input_spin ? atem_input_spin->value() : 0;
		if (atem_label) {
			atem_label->setText(atem_call("atem_program", args));
		}
	});
	atem_form->addRow(atem_pgm_btn);
	auto *atem_auto_btn = new QPushButton(obs_module_text("LEDWallControl.ATEMAuto"), atem_tab);
	QObject::connect(atem_auto_btn, &QPushButton::clicked, atem_tab, []() { atem_refresh("atem_auto"); });
	atem_form->addRow(atem_auto_btn);
	auto *atem_cut_btn = new QPushButton(obs_module_text("LEDWallControl.ATEMCut"), atem_tab);
	QObject::connect(atem_cut_btn, &QPushButton::clicked, atem_tab, []() { atem_refresh("atem_cut"); });
	atem_form->addRow(atem_cut_btn);
	auto *atem_dsk_btn = new QPushButton(obs_module_text("LEDWallControl.ATEMDsk"), atem_tab);
	QObject::connect(atem_dsk_btn, &QPushButton::clicked, atem_tab, []() {
		QJsonObject args;
		args["index"] = 0;
		args["on_air"] = true;
		if (atem_label) {
			atem_label->setText(atem_call("atem_dsk", args));
		}
	});
	atem_form->addRow(atem_dsk_btn);
	auto *stream_start_btn = new QPushButton(obs_module_text("LEDWallControl.StreamStart"), atem_tab);
	QObject::connect(stream_start_btn, &QPushButton::clicked, atem_tab, []() { atem_refresh("stream_start"); });
	atem_form->addRow(stream_start_btn);
	auto *stream_stop_btn = new QPushButton(obs_module_text("LEDWallControl.StreamStop"), atem_tab);
	QObject::connect(stream_stop_btn, &QPushButton::clicked, atem_tab, []() { atem_refresh("stream_stop"); });
	atem_form->addRow(stream_stop_btn);
	stream_url_edit = new QLineEdit(atem_tab);
	stream_url_edit->setPlaceholderText("rtmps://…/live");
	atem_form->addRow(obs_module_text("LEDWallControl.StreamUrl"), stream_url_edit);
	stream_key_edit = new QLineEdit(atem_tab);
	stream_key_edit->setEchoMode(QLineEdit::Password);
	atem_form->addRow(obs_module_text("LEDWallControl.StreamKey"), stream_key_edit);
	auto *stream_savekey_btn = new QPushButton(obs_module_text("LEDWallControl.StreamSaveKey"), atem_tab);
	QObject::connect(stream_savekey_btn, &QPushButton::clicked, atem_tab, []() {
		QJsonObject args;
		args["ref"] = "default";
		args["key"] = stream_key_edit ? stream_key_edit->text() : QString{};
		if (atem_label) {
			atem_label->setText(atem_call("stream_set_key", args));
		}
		if (stream_key_edit) {
			stream_key_edit->clear();
		}
	});
	atem_form->addRow(stream_savekey_btn);
	auto *stream_cfg_btn = new QPushButton(obs_module_text("LEDWallControl.StreamConfigure"), atem_tab);
	QObject::connect(stream_cfg_btn, &QPushButton::clicked, atem_tab, []() {
		QJsonObject args;
		args["ref"] = "default";
		args["url"] = stream_url_edit ? stream_url_edit->text() : QString{};
		if (atem_label) {
			atem_label->setText(atem_call("stream_configure", args));
		}
	});
	atem_form->addRow(stream_cfg_btn);
	atem_layout->addLayout(atem_form);
	atem_tab->setLayout(atem_layout);
	tabs->addTab(atem_tab, obs_module_text("LEDWallControl.ATEMTab"));

	// NovaStar tab (v0.3/0.4 start): embedded-template status + offline plan.
	// Live CMS130 USB read lands post-service; nothing here touches USB.
	auto *nova_tab = new QWidget(tabs);
	auto *nova_layout = new QVBoxLayout(nova_tab);
	auto *nova_help = new QLabel(obs_module_text("LEDWallControl.NovaHelp"), nova_tab);
	nova_help->setWordWrap(true);
	nova_layout->addWidget(nova_help);
	novastar_label = new QLabel(obs_module_text("LEDWallControl.CoreStarting"), nova_tab);
	novastar_label->setWordWrap(true);
	nova_layout->addWidget(novastar_label);
	auto call_nova = [](const char *action, const QJsonObject &args) {
		void *handle = ledwall_core_handle();
		if (!handle || !novastar_label) {
			return;
		}
		const QByteArray json = QJsonDocument(args).toJson(QJsonDocument::Compact);
		char *result = lw_on_action(handle, action, json.constData());
		if (!result) {
			return;
		}
		const QString text = QString::fromUtf8(result);
		lw_free_string(result);
		const QJsonDocument doc = QJsonDocument::fromJson(text.toUtf8());
		if (!doc.isObject()) {
			novastar_label->setText(text.left(300));
			return;
		}
		const QJsonObject o = doc.object();
		if (o.contains("regions")) {
			novastar_label->setText(QStringLiteral("Template wall: %1x%2 (%3 cabinets, %4x%5 px, scr v%6)")
							.arg(o.value("cols").toInt())
							.arg(o.value("rows").toInt())
							.arg(o.value("regions").toInt())
							.arg(o.value("width_px").toInt())
							.arg(o.value("height_px").toInt())
							.arg(o.value("version").toInt()));
		} else {
			novastar_label->setText(QStringLiteral("Plan: %1x%2 = %3 cabinets, .scr %4 bytes, roundtrip %5")
							.arg(o.value("cols").toInt())
							.arg(o.value("rows").toInt())
							.arg(o.value("cabinets").toInt())
							.arg(o.value("scr_len").toInt())
							.arg(o.value("roundtrip_ok").toBool() ? "OK" : "FAILED"));
		}
	};
	auto *nova_status_btn = new QPushButton(obs_module_text("LEDWallControl.NovaStatus"), nova_tab);
	QObject::connect(nova_status_btn, &QPushButton::clicked, nova_tab, [call_nova]() { call_nova("novastar_status", QJsonObject{}); });
	nova_layout->addWidget(nova_status_btn);
	auto *nova_plan_btn = new QPushButton(obs_module_text("LEDWallControl.NovaPlan"), nova_tab);
	QObject::connect(nova_plan_btn, &QPushButton::clicked, nova_tab, [call_nova]() {
		QJsonObject args;
		args["width"] = width_spin ? width_spin->value() : 2304;
		args["height"] = height_spin ? height_spin->value() : 512;
		call_nova("novastar_plan", args);
	});
	nova_layout->addWidget(nova_plan_btn);
	nova_tab->setLayout(nova_layout);
	tabs->addTab(nova_tab, obs_module_text("LEDWallControl.NovaTab"));

	// Settings tab: operator mode, update check, ATEM address (persisted).
	auto *settings_tab = new QWidget(tabs);
	auto *settings_form = new QFormLayout(settings_tab);
	settings_mode_combo = new QComboBox(settings_tab);
	settings_mode_combo->addItems({"simple", "advanced"});
	settings_form->addRow(obs_module_text("LEDWallControl.SettingsMode"), settings_mode_combo);
	settings_update_check = new QCheckBox(obs_module_text("LEDWallControl.SettingsUpdateCheck"), settings_tab);
	settings_form->addRow(settings_update_check);
	settings_atem_edit = new QLineEdit(settings_tab);
	settings_form->addRow(obs_module_text("LEDWallControl.SettingsAtemAddress"), settings_atem_edit);
	settings_label = new QLabel(settings_tab);
	settings_label->setWordWrap(true);
	settings_form->addRow(settings_label);
	auto *settings_save_btn = new QPushButton(obs_module_text("LEDWallControl.SettingsSave"), settings_tab);
	QObject::connect(settings_save_btn, &QPushButton::clicked, settings_tab, []() {
		void *handle = ledwall_core_handle();
		if (!handle) {
			return;
		}
		QJsonObject args;
		args["mode"] = settings_mode_combo ? settings_mode_combo->currentText() : QStringLiteral("simple");
		args["update_check"] = settings_update_check ? settings_update_check->isChecked() : false;
		args["atem_address"] = settings_atem_edit ? settings_atem_edit->text() : QString{};
		const QByteArray json = QJsonDocument(args).toJson(QJsonDocument::Compact);
		char *result = lw_on_action(handle, "settings_update", json.constData());
		if (result) {
			const QString text = QString::fromUtf8(result);
			lw_free_string(result);
			if (!text.startsWith("error")) {
				ledwall_save_settings();
				if (settings_label) {
					settings_label->setText(obs_module_text("LEDWallControl.SettingsSaved"));
				}
			} else if (settings_label) {
				settings_label->setText(text);
			}
		}
	});
	settings_form->addRow(settings_save_btn);
	settings_tab->setLayout(settings_form);
	tabs->addTab(settings_tab, obs_module_text("LEDWallControl.SettingsTab"));

	// Remote Support tab (v0.7 shell): consent + session state + audit.
	// Screen capture/transport land in the 0.7 slice; nothing connects yet.
	auto *remote_tab = new QWidget(tabs);
	auto *remote_layout = new QVBoxLayout(remote_tab);
	auto *remote_help = new QLabel(obs_module_text("LEDWallControl.RemoteHelp"), remote_tab);
	remote_help->setWordWrap(true);
	remote_layout->addWidget(remote_help);
	remote_consent_check = new QCheckBox(obs_module_text("LEDWallControl.RemoteConsent"), remote_tab);
	QObject::connect(remote_consent_check, &QCheckBox::toggled, remote_tab, [](bool checked) {
		QJsonObject args;
		args["allow_actions"] = checked;
		remote_refresh("remote_set_consent", args);
	});
	remote_layout->addWidget(remote_consent_check);
	remote_label = new QLabel(obs_module_text("LEDWallControl.RemoteInactive"), remote_tab);
	remote_label->setWordWrap(true);
	remote_layout->addWidget(remote_label);
	auto *remote_start_btn = new QPushButton(obs_module_text("LEDWallControl.RemoteStart"), remote_tab);
	QObject::connect(remote_start_btn, &QPushButton::clicked, remote_tab, []() {
		QJsonObject args;
		args["operator"] = "technician";
		remote_refresh("remote_session_start", args);
	});
	remote_layout->addWidget(remote_start_btn);
	auto *remote_stop_btn = new QPushButton(obs_module_text("LEDWallControl.RemoteStop"), remote_tab);
	QObject::connect(remote_stop_btn, &QPushButton::clicked, remote_tab, []() { remote_refresh("remote_session_stop", QJsonObject{}); });
	remote_layout->addWidget(remote_stop_btn);
	remote_tab->setLayout(remote_layout);
	tabs->addTab(remote_tab, obs_module_text("LEDWallControl.RemoteTab"));

	status_label = new QLabel(obs_module_text("LEDWallControl.CoreStarting"), dock);
	status_label->setWordWrap(true);

	dock_layout->addWidget(tabs);
	dock_layout->addWidget(status_label);
	dock->setLayout(dock_layout);

	const bool added = obs_frontend_add_dock_by_id("ledwall_control_dock", "LED Wall Control", dock);
	blog(LOG_INFO, "[ledwall-control] dock registration %s", added ? "ok" : "FAILED (duplicate id?)");
}
