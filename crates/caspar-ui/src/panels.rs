//! The panels: the ported ones from [`crate::hosted`], and placeholders drawn
//! from [`crate::mock`] data for the ones still being ported.
//!
//! Each registry id maps to a [`PanelKind`] here, the port of
//! `MainWindow::widgetById`. A placeholder is deliberately plain: enough to
//! see the layout, the theme and the header colours working.

use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Ui, Vec2};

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

fn placeholder_note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().weak());
}

/// Draws panel `kind`.
pub fn draw(kind: PanelKind, ui: &mut Ui, cx: &mut PanelContext<'_>) {
    match kind {
        PanelKind::AudioLevels => audio_levels(ui, cx),
        PanelKind::Preview | PanelKind::Live => video_box(ui, cx, kind),
        PanelKind::Ndi => {
            let requests = cx.hosted.ndi.ui(ui, &mut cx.host, None);
            cx.rebuild_layout |= requests.rebuild_layout;
        }
        PanelKind::Library => cx.hosted.library.ui(ui),
        PanelKind::Inspector | PanelKind::SimpleInspector => inspector(ui, cx),
        PanelKind::Clock => cx.hosted.clock.ui(ui, &mut cx.host),
        PanelKind::ServerStatus => cx.hosted.server_status.ui(ui, &mut cx.host),
        PanelKind::Activity => cx.hosted.activity.ui(ui, &mut cx.host),
        PanelKind::TriggerBanks => trigger_banks(ui),
        PanelKind::Shotbox => {
            for row in 1..=4 {
                ui.horizontal(|ui| {
                    ui.label(format!("{row}"));
                    let _ = ui.button("Take");
                });
            }
        }
        PanelKind::StatusBar => {
            let now = cx.now_ms();
            cx.hosted.status_bar.ui(ui, now);
        }
        PanelKind::Performance => cx
            .hosted
            .performance
            .ui(ui, &mut PerformanceHostOf(&mut cx.host)),
        PanelKind::HttpLog => cx.hosted.http_log.ui(ui, &mut HttpLogHostOf(&mut cx.host)),
        PanelKind::Sheets => placeholder_note(ui, "Google Sheets is not connected."),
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

fn audio_levels(ui: &mut Ui, cx: &PanelContext<'_>) {
    let channels = 8;
    let size = ui.available_size();
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, cx.palette.base.to_color32());
    let w = rect.width() / channels as f32;
    for i in 0..channels {
        let phase = cx.time * 1.7 + f64::from(i) * 0.9;
        let level = (0.55 + 0.35 * phase.sin() * (phase * 0.37).cos()) as f32;
        let x = rect.left() + w * i as f32 + 2.0;
        let bar = egui::Rect::from_min_max(
            egui::pos2(x, rect.bottom() - rect.height() * level),
            egui::pos2(x + w - 4.0, rect.bottom()),
        );
        let color = if level > 0.85 {
            Color32::from_rgb(220, 50, 50)
        } else if level > 0.7 {
            Color32::from_rgb(220, 190, 40)
        } else {
            Color32::from_rgb(50, 170, 60)
        };
        painter.rect_filled(bar, 0.0, color);
    }
}

fn video_box(ui: &mut Ui, cx: &PanelContext<'_>, kind: PanelKind) {
    let avail = ui.available_size();
    let mut size = Vec2::new(avail.x, avail.x * 9.0 / 16.0);
    if size.y > avail.y {
        size = Vec2::new(avail.y * 16.0 / 9.0, avail.y);
    }
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
    let label = match kind {
        PanelKind::Preview => "Preview",
        _ => "Studio A - channel 1",
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        cx.palette.text_dim.to_color32(),
    );
}

fn inspector(ui: &mut Ui, cx: &PanelContext<'_>) {
    let Some(item) = cx.selected.and_then(|i| cx.data.rundown.get(i)) else {
        placeholder_note(ui, "Select a rundown item to inspect it.");
        return;
    };
    egui::Grid::new("inspector")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (k, v) in [
                ("Type", item.kind.to_string()),
                ("Label", item.label.to_string()),
                ("Device", item.device.to_string()),
                ("Channel", item.channel.to_string()),
                ("Video layer", item.layer.to_string()),
                ("Delay", item.delay.to_string()),
                ("Duration", item.duration.to_string()),
            ] {
                ui.label(k);
                ui.label(v);
                ui.end_row();
            }
        });
}

fn trigger_banks(ui: &mut Ui) {
    egui::Grid::new("banks").show(ui, |ui| {
        for bank in 1..=8 {
            let _ = ui.button(format!("Bank {bank}"));
            if bank % 4 == 0 {
                ui.end_row();
            }
        }
    });
}

/// The main column: the rundown panel.
pub fn rundown(ui: &mut Ui, cx: &mut PanelContext<'_>, compact: bool) {
    // View > Compact View sets the rundown's own Compact View when it
    // changes; the rundown's menu can still change it on its own.
    if cx.hosted.shell_compact != compact {
        cx.hosted.shell_compact = compact;
        cx.hosted.rundown_vm_mut().set_compact_view(compact);
    }
    cx.hosted.rundown.ui(ui);
}

/// Simple Mode's button grid (`SimpleModeWidget`), from the rundown items.
pub fn simple_mode(ui: &mut Ui, cx: &mut PanelContext<'_>) {
    let columns = 4;
    let avail = ui.available_width();
    let size = Vec2::new(avail / columns as f32 - 6.0, 80.0);
    egui::Grid::new("simple-mode")
        .spacing([6.0, 6.0])
        .show(ui, |ui| {
            for (i, item) in cx.data.rundown.iter().enumerate() {
                let button = egui::Button::new(RichText::new(item.label).strong())
                    .fill(item.color.to_color32())
                    .min_size(size);
                if ui.add(button).clicked() {
                    *cx.selected = Some(i);
                }
                if (i + 1) % columns == 0 {
                    ui.end_row();
                }
            }
        });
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
