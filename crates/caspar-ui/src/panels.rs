//! The panels: the ported ones from [`crate::hosted`], and placeholders drawn
//! from [`crate::mock`] data for the ones still being ported.
//!
//! Each registry id maps to a [`PanelKind`] here, the port of
//! `MainWindow::widgetById`. A placeholder is deliberately plain: enough to
//! see the layout, the theme and the header colours working.

use eframe::egui::{self, Color32, Ui};

use crate::color::Rgba;
use crate::hosted::{HostedPanels, HttpLogHostOf, PerformanceHostOf, ShellHost};
use crate::mock::MockData;
use crate::theme::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// Every panel the window can place.
pub enum PanelKind {
    /// Audio Levels.
    AudioLevels,
    /// Preview.
    Preview,
    /// Library.
    Library,
    /// Duration.
    Duration,
    /// Server Status.
    ServerStatus,
    /// Activity.
    Activity,
    /// Trigger Banks.
    TriggerBanks,
    /// Live.
    Live,
    /// NDI.
    Ndi,
    /// Performance.
    Performance,
    /// HTTP Log.
    HttpLog,
    /// Sheets.
    Sheets,
    /// Shotbox.
    Shotbox,
    /// Simple Inspector.
    SimpleInspector,
    /// Inspector.
    Inspector,
    /// Status Bar.
    StatusBar,
    /// Clock.
    Clock,
}

impl PanelKind {
    /// Every kind, so the tests can walk them without another hand-written id list.
    pub const ALL: [PanelKind; 17] = [
        PanelKind::AudioLevels,
        PanelKind::Preview,
        PanelKind::Library,
        PanelKind::Duration,
        PanelKind::ServerStatus,
        PanelKind::Activity,
        PanelKind::TriggerBanks,
        PanelKind::Live,
        PanelKind::Ndi,
        PanelKind::Performance,
        PanelKind::HttpLog,
        PanelKind::Sheets,
        PanelKind::Shotbox,
        PanelKind::SimpleInspector,
        PanelKind::Inspector,
        PanelKind::StatusBar,
        PanelKind::Clock,
    ];

    /// The registry id this kind is placed under: the inverse of [`from_id`](Self::from_id).
    /// The match is exhaustive, so a new kind does not compile until it has an id.
    pub fn id(self) -> &'static str {
        match self {
            PanelKind::AudioLevels => "AudioLevels",
            PanelKind::Preview => "Preview",
            PanelKind::Library => "Library",
            PanelKind::Duration => "Duration",
            PanelKind::ServerStatus => "ServerStatus",
            PanelKind::Activity => "Activity",
            PanelKind::TriggerBanks => "TriggerBanks",
            PanelKind::Live => "Live",
            PanelKind::Ndi => "NDI",
            PanelKind::Performance => "Performance",
            PanelKind::HttpLog => "HttpLog",
            PanelKind::Sheets => "Sheets",
            PanelKind::Shotbox => "Shotbox",
            PanelKind::SimpleInspector => "SimpleInspector",
            PanelKind::Inspector => "Inspector",
            PanelKind::StatusBar => "StatusBar",
            PanelKind::Clock => "Clock",
        }
    }

    /// `MainWindow::widgetById`: the one place an id still has to be written
    /// out by hand. `None` places nothing.
    pub fn from_id(id: &str) -> Option<PanelKind> {
        Some(match id {
            "AudioLevels" => PanelKind::AudioLevels,
            "Preview" => PanelKind::Preview,
            "Library" => PanelKind::Library,
            "Duration" => PanelKind::Duration,
            "ServerStatus" => PanelKind::ServerStatus,
            "Activity" => PanelKind::Activity,
            "TriggerBanks" => PanelKind::TriggerBanks,
            "Live" => PanelKind::Live,
            "NDI" => PanelKind::Ndi,
            "Performance" => PanelKind::Performance,
            "HttpLog" => PanelKind::HttpLog,
            "Sheets" => PanelKind::Sheets,
            "Shotbox" => PanelKind::Shotbox,
            "SimpleInspector" => PanelKind::SimpleInspector,
            "Inspector" => PanelKind::Inspector,
            "StatusBar" => PanelKind::StatusBar,
            "Clock" => PanelKind::Clock,
            _ => return None,
        })
    }
}

/// The layout's view of which panels exist.
pub struct Panels;

impl crate::layout::PanelSource for Panels {
    fn exists(&self, id: &str) -> bool {
        PanelKind::from_id(id).is_some()
    }
}

/// [`Panels`] with the heights panels give themselves from the settings
/// (`panelFixedHeight`): the Clock's `expandedHeight`, which depends on its
/// labels and a second stacked clock. Without it the Clock was laid out at
/// the registry's default instead (58 px against the C++'s 93 by default).
pub struct PanelsWith<'a>(pub &'a crate::config::Config);

impl crate::layout::PanelSource for PanelsWith<'_> {
    fn exists(&self, id: &str) -> bool {
        PanelKind::from_id(id).is_some()
    }

    fn fixed_height(&self, id: &str) -> i32 {
        match id {
            "Clock" => caspar_panel_status::clock::ClockSettings::from_config(
                self.0.get("ClockTimezone1"),
                self.0.get("ClockTimezone2"),
                self.0.get("ClockDualMode"),
                self.0.get("ClockShowLabels"),
                self.0.get("ClockStacked"),
                [None; 3],
            )
            .expanded_height(),
            _ => 0,
        }
    }
}

/// What a panel needs to draw itself.
pub struct PanelContext<'a> {
    /// Data for the panels not ported yet.
    pub data: &'a MockData,
    /// The theme's colours.
    pub palette: &'a Palette,
    /// Seconds since start, for the moving placeholders.
    pub time: f64,
    /// The selected mock row.
    pub selected: &'a mut Option<usize>,
    /// The ported panels.
    pub hosted: &'a mut HostedPanels,
    /// The shell, as the ported panels' host.
    pub host: ShellHost<'a>,
    /// A panel asked for the layout to be rebuilt.
    pub rebuild_layout: bool,
    /// While a release hotkey is held: the outline colour over each selected
    /// rundown row (`updateReleaseHint`).
    pub release_outline: Option<Color32>,
}

impl PanelContext<'_> {
    fn now_ms(&self) -> i64 {
        self.host.now.timestamp_millis()
    }
}

/// The dock tab bar above a tab body drawn in `ui`: egui_dock lays the body
/// out under the bar, inside the body's inner margin. The status panels put
/// their ≡ in its corner (`caspar_panel_status::style::in_tab`).
pub fn tab_bar_above(ui: &Ui, dock: &egui_dock::Style) -> egui::Rect {
    let margin = dock.tab.tab_body.inner_margin;
    let body = ui.max_rect();
    let bottom = body.top() - f32::from(margin.top);
    egui::Rect::from_min_max(
        egui::pos2(
            body.left() - f32::from(margin.left),
            bottom - dock.tab_bar.height,
        ),
        egui::pos2(body.right() + f32::from(margin.right), bottom),
    )
}

/// Draws panel `kind`.
pub fn draw(kind: PanelKind, ui: &mut Ui, cx: &mut PanelContext<'_>) {
    match kind {
        PanelKind::AudioLevels | PanelKind::Preview | PanelKind::Live => {
            if cx.hosted.media.ui(kind, ui) {
                // PanelHelper::setPanelCollapsed: the layout follows.
                let collapsed = cx.hosted.media.is_collapsed(kind);
                caspar_panel_ndi::ConfigStore::set(
                    &mut cx.host,
                    &format!("PanelCollapsed_{}", kind.id()),
                    if collapsed { "true" } else { "" },
                );
                cx.rebuild_layout = true;
            }
        }
        PanelKind::Ndi => {
            let requests = cx.hosted.ndi.ui(ui, &mut cx.host, None);
            cx.rebuild_layout |= requests.rebuild_layout;
        }
        PanelKind::Library => cx.hosted.library.ui(ui),
        PanelKind::Inspector => {
            let hosted = &mut *cx.hosted;
            let (channel, layer) = hosted.library.drop_target();
            hosted.inspector.set_drop_target(channel, layer);
            hosted
                .inspector
                .ui(ui, &mut hosted.rundown.model, &mut cx.host);
        }
        PanelKind::SimpleInspector => {
            let hosted = &mut *cx.hosted;
            let (channel, layer) = hosted.library.drop_target();
            hosted.inspector.set_drop_target(channel, layer);
            hosted
                .inspector
                .simple_ui(ui, &mut hosted.rundown.model, &mut cx.host);
        }
        PanelKind::Clock => cx.hosted.clock.ui(ui, &mut cx.host),
        PanelKind::ServerStatus => cx.hosted.server_status.ui(ui, &mut cx.host),
        PanelKind::Activity => cx.hosted.activity.ui(ui, &mut cx.host),
        PanelKind::TriggerBanks => {
            let host = &mut cx.host;
            cx.hosted.ops.banks_ui(
                ui,
                &cx.hosted.rundown.model,
                crate::host::ops::OpsConfig {
                    config: &mut host.shell.config,
                    writes: &mut host.writes,
                },
            );
        }
        PanelKind::Shotbox => {
            let host = &mut cx.host;
            let preview = host.shell.preview_mode;
            cx.hosted.ops.shotbox_ui(
                ui,
                crate::host::ops::OpsConfig {
                    config: &mut host.shell.config,
                    writes: &mut host.writes,
                },
                host.services,
                preview,
            );
        }
        PanelKind::StatusBar => {
            let now = cx.now_ms();
            cx.hosted.status_bar.ui(ui, now);
        }
        PanelKind::Performance => {
            let usage = cx.hosted.sheets.usage();
            cx.hosted
                .performance
                .ui(ui, &mut PerformanceHostOf(&mut cx.host, usage))
        }
        PanelKind::HttpLog => cx.hosted.http_log.ui(ui, &mut HttpLogHostOf(&mut cx.host)),
        PanelKind::Sheets => cx.hosted.sheets.ui(ui),
        PanelKind::Duration => {
            let now = cx.now_ms();
            let (colour, shadow) = duration_colours(&cx.host.shell.config);
            cx.hosted.duration.ui(ui, now, colour, shadow);
        }
    }
}

/// The duration counter is drawn in the clock's first colour and shadow.
fn duration_colours(config: &crate::config::Config) -> (Color32, Color32) {
    let pick = |name: &str, default: Color32| {
        crate::color::parse(config.get(name)).map_or(default, Rgba::to_color32)
    };
    (
        pick(
            "ClockColor1",
            Color32::from_rgba_unmultiplied(220, 220, 220, 230),
        ),
        pick("ClockShadowColor", Color32::from_rgb(55, 55, 55)),
    )
}

/// The main column: the rundown panel.
pub fn rundown(ui: &mut Ui, cx: &mut PanelContext<'_>, compact: bool) {
    // View > Compact View sets the rundown's own Compact View when it
    // changes; the rundown's menu can still change it on its own.
    if cx.hosted.shell_compact != compact {
        cx.hosted.shell_compact = compact;
        cx.hosted.rundown_vm_mut().set_compact_view(compact);
    }
    let hosted = &mut *cx.hosted;
    hosted.rundown.set_release_outline(cx.release_outline);
    hosted.action.below(ui, |ui| hosted.rundown.ui(ui));
}

/// Simple Mode's key grid (`SimpleModeWidget`), over the rundown.
pub fn simple_mode(ui: &mut Ui, cx: &mut PanelContext<'_>) {
    let host = &mut cx.host;
    let hosted = &mut *cx.hosted;
    hosted.ops.simple_mode_ui(
        ui,
        &mut hosted.rundown.model,
        crate::host::ops::OpsConfig {
            config: &mut host.shell.config,
            writes: &mut host.writes,
        },
    );
}

#[cfg(test)]
mod tests {
    //! `tools/check-panels.py`, as tests: the compiler sees both the registry and
    //! the id -> widget map, so the comparison no longer needs to read source.
    //! The other half of that script (the files that must keep reading the
    //! registry) is the Panel registry step of `cargo xtask check`.
    use super::*;
    use caspar_common::panel_registry;

    /// Every registered id must map to a widget, or the panel can be placed,
    /// sized and saved in a named layout and then shows nothing.
    #[test]
    fn every_registered_panel_has_a_widget() {
        let missing: Vec<&str> = panel_registry::ids()
            .into_iter()
            .filter(|id| PanelKind::from_id(id).is_none())
            .collect();
        assert!(
            missing.is_empty(),
            "registered but widgetById returns nothing for them, so they place nothing: {missing:?}"
        );
    }

    /// The other direction: a widget the registry does not know can never be placed.
    #[test]
    fn every_widget_is_registered() {
        let stale: Vec<&str> = PanelKind::ALL
            .iter()
            .map(|k| k.id())
            .filter(|id| !panel_registry::contains(id))
            .collect();
        assert!(
            stale.is_empty(),
            "widgetById knows them but the registry does not, so they can never be placed: {stale:?}"
        );
    }

    /// `id` and `from_id` are the same map, and `ALL` holds every kind once.
    #[test]
    fn id_and_from_id_agree() {
        for kind in PanelKind::ALL {
            assert_eq!(PanelKind::from_id(kind.id()), Some(kind), "{kind:?}");
        }
        for (i, kind) in PanelKind::ALL.iter().enumerate() {
            assert!(
                !PanelKind::ALL[i + 1..].contains(kind),
                "{kind:?} twice in ALL"
            );
        }
        // Every id from_id accepts comes back out of ALL, so ALL is complete.
        for id in panel_registry::ids() {
            if let Some(kind) = PanelKind::from_id(id) {
                assert!(PanelKind::ALL.contains(&kind), "{kind:?} missing from ALL");
            }
        }
    }

    #[test]
    fn no_panel_is_registered_twice() {
        let ids = panel_registry::ids();
        for (i, id) in ids.iter().enumerate() {
            assert!(
                !ids[i + 1..].contains(id),
                "{id} is registered more than once"
            );
        }
    }
}
