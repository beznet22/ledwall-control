// Dock window creation (M0 spike skeleton): one tabbed dock placeholder.
// Real tabbed UI (Setup/Wall/ATEM/Stream/NovaStar/EDID/Settings, forms/*.ui)
// lands with the v0.1 slice; this proves shim→frontend-api→Rust wiring.
#include "plugin-support.h"

#include <obs-frontend-api.h>
#include <obs-module.h>

#include <QLabel>
#include <QVBoxLayout>
#include <QWidget>

void create_ledwall_dock()
{
    auto *widget = new QWidget();
    auto *layout = new QVBoxLayout(widget);
    auto *label = new QLabel(obs_module_text("LEDWallControl.SpikeLabel"));
    if (!label->text().isEmpty()) {
        layout->addWidget(label);
    } else {
        layout->addWidget(new QLabel("LED Wall Control — M0 shim spike"));
    }
    widget->setLayout(layout);

    const bool added = obs_frontend_add_dock_by_id("ledwall_control_dock", "LED Wall Control", widget);
    blog(LOG_INFO, "[ledwall-control] dock registration %s", added ? "ok" : "FAILED (duplicate id?)");
}
