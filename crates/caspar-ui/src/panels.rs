//! The panels, as placeholders drawn from [`crate::mock`] data.
//!
//! Each registry id maps to a [`PanelKind`] here, the port of
//! `MainWindow::widgetById`. The drawing is deliberately plain: enough to see
//! the layout, the theme and the header colours working. The real panels
//! replace these one by one once the core crates feed them.

use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Ui, Vec2};

use crate::color::Rgba;
use crate::mock::MockData;
use crate::theme::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelKind {
    AudioLevels,
    Preview,
    Library,
    Duration,
    ServerStatus,
    Activity,
    TriggerBanks,
    Live,
    Ndi,
    Performance,
    HttpLog,
    Sheets,
    Shotbox,
    SimpleInspector,
    Inspector,
    StatusBar,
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
    pub data: &'a MockData,
    pub palette: &'a Palette,
    /// Seconds since start, for the moving placeholders.
    pub time: f64,
    /// The local time of day, for the clock.
    pub now: chrono::NaiveTime,
    pub selected: &'a mut Option<usize>,
    pub status_line: Option<&'a str>,
    pub clock_colors: (Option<Rgba>, Option<Rgba>),
    /// The NDI panel (`caspar-panel-ndi`).
    pub ndi: &'a mut caspar_panel_ndi::NdiPanelView,
    /// The config as panels read and change it while the dock draws.
    pub config: crate::ndi::ConfigWrites<'a>,
    /// A panel asked for the layout to be rebuilt.
    pub rebuild_layout: bool,
    /// While a release hotkey is held: the outline colour over each selected
    /// rundown row (`updateReleaseHint`).
    pub release_outline: Option<Color32>,
}

fn placeholder_note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().weak());
}

pub fn draw(kind: PanelKind, ui: &mut Ui, cx: &mut PanelContext<'_>) {
    match kind {
        PanelKind::AudioLevels => audio_levels(ui, cx),
        PanelKind::Preview | PanelKind::Live => video_box(ui, cx, kind),
        PanelKind::Ndi => {
            let requests = cx.ndi.ui(ui, &mut cx.config, None);
            cx.rebuild_layout |= requests.rebuild_layout;
        }
        PanelKind::Library => library(ui, cx),
        PanelKind::Inspector | PanelKind::SimpleInspector => inspector(ui, cx),
        PanelKind::Clock => clock(ui, cx),
        PanelKind::ServerStatus => servers(ui, cx),
        PanelKind::Activity => {
            for line in &cx.data.activity {
                ui.label(RichText::new(line).small());
            }
        }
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
            ui.label(RichText::new(cx.status_line.unwrap_or("Ready")).small());
        }
        PanelKind::Performance => {
            ui.label(format!("UI frame time: {:.1} ms", 1000.0 / 60.0));
            placeholder_note(ui, "Server frame timings arrive with the OSC listener.");
        }
        PanelKind::HttpLog => placeholder_note(ui, "No HTTP requests yet."),
        PanelKind::Sheets => placeholder_note(ui, "Google Sheets is not connected."),
        PanelKind::Duration => {
            ui.label(RichText::new("00:00:00").font(FontId::monospace(24.0)));
        }
    }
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

fn library(ui: &mut Ui, cx: &PanelContext<'_>) {
    let mut kinds: Vec<&str> = Vec::new();
    for entry in &cx.data.library {
        if !kinds.contains(&entry.kind) {
            kinds.push(entry.kind);
        }
    }
    egui::ScrollArea::vertical()
        .id_salt("library")
        .show(ui, |ui| {
            for kind in kinds {
                egui::CollapsingHeader::new(kind)
                    .default_open(true)
                    .show(ui, |ui| {
                        for entry in cx.data.library.iter().filter(|e| e.kind == kind) {
                            ui.horizontal(|ui| {
                                ui.label(entry.name);
                                ui.label(RichText::new(entry.detail).small().weak());
                            });
                        }
                    });
            }
        });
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

fn clock(ui: &mut Ui, cx: &PanelContext<'_>) {
    let main = cx.clock_colors.0.map_or(
        Color32::from_rgba_unmultiplied(220, 220, 220, 230),
        Rgba::to_color32,
    );
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(cx.now.format("%H:%M:%S").to_string())
                .font(FontId::monospace(28.0))
                .color(main),
        );
    });
}

fn servers(ui: &mut Ui, cx: &PanelContext<'_>) {
    for server in &cx.data.servers {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            let color = if server.connected {
                Color32::from_rgb(0, 200, 0)
            } else {
                Color32::from_rgb(200, 40, 40)
            };
            ui.painter().circle(rect.center(), 4.0, color, Stroke::NONE);
            ui.label(server.name);
            ui.label(RichText::new(server.address).small().weak());
            if !server.version.is_empty() {
                ui.label(RichText::new(server.version).small().weak());
            }
        });
    }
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

/// The main column: the rundown, drawn as the item list it will be.
pub fn rundown(ui: &mut Ui, cx: &mut PanelContext<'_>, compact: bool) {
    let row_height = if compact { 21.0 } else { 36.0 };
    egui::ScrollArea::vertical()
        .id_salt("rundown")
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (i, item) in cx.data.rundown.iter().enumerate() {
                let width = ui.available_width();
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(width, row_height), Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, item.color.to_color32());
                if *cx.selected == Some(i) {
                    painter.rect_filled(rect, 0.0, cx.palette.selection.to_color32());
                    painter.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(1.0, cx.palette.accent.to_color32()),
                        egui::StrokeKind::Inside,
                    );
                }
                // Rundown::GROUP_INDENTION is 65 px for a whole group level.
                let indent = 8.0 + item.group_depth as f32 * 24.0;
                let text = cx.palette.text.to_color32();
                painter.text(
                    rect.left_center() + Vec2::new(indent, 0.0),
                    Align2::LEFT_CENTER,
                    format!("{}  {}", item.kind, item.label),
                    FontId::proportional(12.0),
                    text,
                );
                if item.channel > 0 {
                    painter.text(
                        rect.right_center() - Vec2::new(8.0, 0.0),
                        Align2::RIGHT_CENTER,
                        format!(
                            "{}  {}-{}  {}",
                            item.device, item.channel, item.layer, item.duration
                        ),
                        FontId::proportional(11.0),
                        cx.palette.text_dim.to_color32(),
                    );
                }
                if let (Some(color), true) = (cx.release_outline, *cx.selected == Some(i)) {
                    painter.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(3.0, color),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.clicked() {
                    *cx.selected = Some(i);
                }
            }
        });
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
    use crate::pending_common::panel_registry;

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

    /// The stand-in registry in `pending_common` must stay identical to the
    /// real one in caspar-common until the shell switches over, or that switch
    /// changes behaviour.
    #[test]
    fn stand_in_registry_matches_caspar_common() {
        let ours: Vec<_> = panel_registry::ALL
            .iter()
            .map(|e| {
                (
                    e.id,
                    e.display_name,
                    e.default_height,
                    e.compact_height,
                    e.default_size_mode,
                    e.legacy,
                )
            })
            .collect();
        let real: Vec<_> = caspar_common::panel_registry::all()
            .iter()
            .map(|e| {
                (
                    e.id,
                    e.display_name,
                    e.default_height,
                    e.compact_height,
                    e.default_size_mode,
                    e.legacy,
                )
            })
            .collect();
        assert_eq!(ours, real);
    }
}
