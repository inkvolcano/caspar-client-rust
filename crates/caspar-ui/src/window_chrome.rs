//! The window's chrome as the C++ `MainWindow` sets it up: the icon, the
//! application id the desktop matches the window by, and the mouse cursors
//! (item 383, `docs/parity/window-chrome.md`).
//!
//! The title is [`crate::shell::window_title`] and
//! [`crate::window::title_with_rundown`]; full screen is
//! [`crate::shell::Effect::ToggleFullscreen`].

use eframe::egui;
use egui::CursorIcon;

/// `MainWindow`'s `setWindowIcon(QIcon(":/Graphics/Images/CasparCG.png"))`:
/// `src/Widgets/Images/CasparCG.png` (512 x 512 with transparency), which is
/// also the About box's `labelLogo`. Not the 200 px `src/Shell/Images`
/// picture the Linux package installs for the desktop entry.
/// `packaging/check-parity.py` keeps both the same bytes as the C++ files.
pub const WINDOW_ICON_PNG: &[u8] = include_bytes!("../assets/CasparCG.png");

/// The window icon picture as an egui image (the About box's logo).
pub fn logo() -> egui::ImageSource<'static> {
    egui::ImageSource::Bytes {
        uri: "bytes://caspar-ui/CasparCG.png".into(),
        bytes: egui::load::Bytes::Static(WINDOW_ICON_PNG),
    }
}

/// The window icon for the viewport (title bar, task bar, Alt+Tab; the
/// Windows exe's own icon is `CasparCG.ico` from the resource, macOS's the
/// bundle's `CasparCG.icns`).
pub fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(WINDOW_ICON_PNG).unwrap_or_default()
}

/// The Wayland application id Qt gives the window: with no
/// `desktopFileName` and no organisation domain (`Main.cpp` sets neither),
/// `QWaylandWindow` uses the executable's base name, `casparcg-client`, which
/// is also the desktop entry's name. (egui also hands it to winit as the X11
/// class; `native_cursor` then sets Qt's whole `WM_CLASS`.)
pub fn app_id(exe: &std::path::Path) -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    // QFileInfo::baseName: up to the first dot.
    let name = exe.file_name()?.to_str()?;
    Some(name.split('.').next().unwrap_or(name).to_string())
}

pub use caspar_common::cursor::QtCursor;

/// The cursor the dock asked for, as Qt's main window shows it.
///
/// egui_dock gives its separators `ResizeHorizontal`/`ResizeVertical`, and
/// `Move` where two separators meet. The C++ columns are `QSplitter`s, whose
/// handles show `Qt::SplitHCursor` / `Qt::SplitVCursor`. (A panel's title tab
/// cannot be dragged in either client, so the dock's `Grab` never shows:
/// `draggable_tabs(false)`.)
///
/// The panels set their cursors through [`QtCursor`], which gives none of
/// these outside a drag (`DragMove` is `Move`), and a drag's cursor is set
/// after this by `caspar_common::cursor::drag_feedback`.
pub fn dock_cursor(after: CursorIcon) -> CursorIcon {
    match after {
        CursorIcon::ResizeHorizontal => QtCursor::SplitH.egui(),
        CursorIcon::ResizeVertical => QtCursor::SplitV.egui(),
        // A junction of a column split and a row split: QSplitters nest, so
        // the pointer is over one handle or the other; the outer one (the
        // columns) wins in Qt because it is on top.
        CursorIcon::Move => QtCursor::SplitH.egui(),
        other => other,
    }
}

/// Applies [`dock_cursor`] to what the frame asked for so far. Called right
/// after the dock is drawn, before the dialogs, so a dialog's own cursors
/// are left alone.
pub fn fix_dock_cursor(ctx: &egui::Context) {
    ctx.output_mut(|o| o.cursor_icon = dock_cursor(o.cursor_icon));
}

/// The style rules for cursors that Qt widgets follow by default:
/// a `QLabel` is not selectable (so the pointer stays an arrow over text),
/// only the labels the C++ makes `TextSelectableByMouse` are
/// (`egui::Label::selectable(true)` at those places).
pub fn apply_style(style: &mut egui::Style) {
    style.interaction.selectable_labels = false;
}

/// `QSplitter::setHandleWidth(6)` between the main window's columns.
pub const SPLITTER_HANDLE: f32 = 6.0;
/// The central widget's layout margins, both sides together.
pub const CENTRAL_MARGINS: f32 = 8.0;
/// The rundown's minimum width (`MainWindow.ui` `widgetRundown`).
pub const MAIN_MIN_WIDTH: f32 = 200.0;
/// The window's minimum height with the rundown alone.
pub const MAIN_MIN_HEIGHT: f32 = 207.0;
/// What the window adds over the tallest side column's panels: the menu bar,
/// margins and the column's closing stretch.
pub const OVER_COLUMNS: f32 = 30.0;
/// Space between two panels in a side column (`QVBoxLayout` spacing).
pub const PANEL_SPACING: f32 = 4.0;
/// Simple Mode's window minimum, whatever the side columns hold: the button
/// grid's `minimumSizeHint` (the side columns are hidden).
pub const SIMPLE_MODE_MIN: [f32; 2] = [876.0, 164.0];

/// How narrow and how short a panel lets its side column be in the C++
/// window, in its default size mode: the `minimumSizeHint` of the panel with
/// its header, its `PanelResizeHandle` and the `.ui` minimums, measured with
/// `chrome_probe.py` (each panel alone beside the rundown, then under the
/// Library; Qt 6.4, xcb, one server configured, Open Sans 12 px). The NDI
/// panel asks for no width at all (`setMinimumSize(0, 0)`).
pub fn panel_min(id: &str) -> Option<[f32; 2]> {
    Some(match id {
        "AudioLevels" => [199.0, 147.0],
        "Preview" => [199.0, 198.0],
        "Library" => [199.0, 351.0],
        "Duration" => [199.0, 190.0],
        // With one server; each server row adds to it.
        "ServerStatus" => [154.0, 176.0],
        "Activity" => [142.0, 63.0],
        "TriggerBanks" => [160.0, 54.0],
        "Live" => [199.0, 198.0],
        "NDI" => [-1.0, 198.0],
        "Performance" => [142.0, 110.0],
        "HttpLog" => [142.0, 200.0],
        "Sheets" => [499.0, 320.0],
        "Shotbox" => [142.0, 300.0],
        "SimpleInspector" => [183.0, 320.0],
        "Inspector" => [199.0, 126.0],
        "StatusBar" => [23.0, 20.0],
        "Clock" => [266.0, 93.0],
        _ => return None,
    })
}

/// The Clock with its two cards stacked or one clock: as narrow as the
/// other panels (measured).
const CLOCK_ONE_WIDE: f32 = 142.0;

/// The smallest the window may be made: the `QMainWindow`'s
/// `minimumSizeHint` as `rebuildLayout`'s columns give it. The columns'
/// minimum widths side by side with a splitter handle between them, and the
/// tallest column's panels at their minimum heights one under the other
/// ([`panel_min`]). Checked against the C++ client for every layout in the
/// tests (`chrome_probe.py`).
pub fn min_window_size(layout: &crate::layout::Layout, clock_side_by_side: bool) -> egui::Vec2 {
    use crate::layout::{ColumnContent, ColumnItem, CompoundRow};
    let simple_mode = layout
        .columns
        .iter()
        .any(|c| matches!(c.content, ColumnContent::Main { simple_mode: true }));
    if simple_mode {
        return egui::vec2(SIMPLE_MODE_MIN[0], SIMPLE_MODE_MIN[1]);
    }
    // A QWidget added to a second column's layout leaves the first: a panel
    // named in two columns sits in the last one only.
    let mut last_column = std::collections::HashMap::new();
    for (i, column) in layout.columns.iter().enumerate() {
        if let ColumnContent::Side { items } = &column.content {
            for item in items {
                if let ColumnItem::Panel(slot) = item {
                    last_column.insert(slot.id.clone(), i);
                }
            }
        }
    }
    let panel = |slot: &crate::layout::PanelSlot| -> [f32; 2] {
        let [mut w, mut h] = panel_min(&slot.id).unwrap_or([199.0, 150.0]);
        if slot.id == "Clock" && !clock_side_by_side {
            w = CLOCK_ONE_WIDE;
        }
        if slot.collapsed {
            if let Some(compact) = slot.height {
                h = compact as f32;
            }
        }
        [w, h]
    };
    let stack = |column: Option<usize>, items: &[ColumnItem]| -> (f32, f32) {
        let sizes: Vec<[f32; 2]> = items
            .iter()
            .filter_map(|item| match item {
                ColumnItem::Panel(slot)
                    if column.is_some_and(|c| last_column.get(&slot.id) != Some(&c)) =>
                {
                    None
                }
                ColumnItem::Panel(slot) => Some(panel(slot)),
                ColumnItem::Stretch => None,
            })
            .collect();
        let width = sizes
            .iter()
            .map(|s| s[0])
            .fold(f32::MIN, f32::max)
            .max(-1.0);
        let height = sizes.iter().map(|s| s[1]).sum::<f32>()
            + PANEL_SPACING * sizes.len().saturating_sub(1) as f32;
        (if sizes.is_empty() { 0.0 } else { width }, height)
    };
    let mut width = 0.0f32;
    let mut height = MAIN_MIN_HEIGHT;
    for (i, column) in layout.columns.iter().enumerate() {
        let (w, h) = match &column.content {
            ColumnContent::Main { .. } => (MAIN_MIN_WIDTH, 0.0),
            ColumnContent::Side { items } => stack(Some(i), items),
            ColumnContent::Empty => (0.0, 0.0),
            ColumnContent::Compound { rows } => {
                let mut w = 0.0f32;
                let mut h = 0.0f32;
                for row in rows {
                    match row {
                        CompoundRow::Segment { columns, .. } => {
                            let parts: Vec<(f32, f32)> =
                                columns.iter().map(|c| stack(None, c)).collect();
                            let sum: f32 = parts.iter().map(|p| p.0).sum::<f32>()
                                + SPLITTER_HANDLE * parts.len().saturating_sub(1) as f32;
                            w = w.max(sum);
                            h += parts.iter().map(|p| p.1).fold(0.0, f32::max);
                        }
                        CompoundRow::Span {
                            panel: Some(slot), ..
                        } => {
                            let [pw, ph] = panel(slot);
                            w = w.max(pw);
                            h += ph;
                        }
                        _ => {}
                    }
                }
                (w, h)
            }
        };
        width += w;
        if h > 0.0 {
            height = height.max(h + OVER_COLUMNS);
        }
    }
    width += SPLITTER_HANDLE * layout.columns.len().saturating_sub(1) as f32 + CENTRAL_MARGINS;
    egui::vec2(width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_window_icon_is_the_widgets_picture_with_transparency() {
        let icon = window_icon();
        // Widgets/Images/CasparCG.png, not the 200 px Shell picture.
        assert_eq!((icon.width, icon.height), (512, 512));
        // The corners are see-through.
        assert_eq!(icon.rgba[3], 0);
    }

    #[test]
    fn app_id_is_the_executable_base_name() {
        let id = app_id(Path::new("/usr/bin/casparcg-client"));
        let dotted = app_id(Path::new("/opt/casparcg-client.bin"));
        if cfg!(target_os = "linux") {
            assert_eq!(id.as_deref(), Some("casparcg-client"));
            // QFileInfo::baseName stops at the first dot.
            assert_eq!(dotted.as_deref(), Some("casparcg-client"));
        } else {
            assert_eq!(id, None);
        }
    }

    #[test]
    fn dock_separators_show_the_qsplitter_cursors() {
        assert_eq!(
            dock_cursor(CursorIcon::ResizeHorizontal),
            CursorIcon::ResizeColumn
        );
        assert_eq!(
            dock_cursor(CursorIcon::ResizeVertical),
            CursorIcon::ResizeRow
        );
        assert_eq!(dock_cursor(CursorIcon::Move), CursorIcon::ResizeColumn);
        // What the panels set is theirs, and no Qt shape is remapped.
        for qt in [
            QtCursor::Arrow,
            QtCursor::IBeam,
            QtCursor::PointingHand,
            QtCursor::OpenHand,
            QtCursor::ClosedHand,
            QtCursor::SplitH,
            QtCursor::SplitV,
            QtCursor::SizeVer,
            QtCursor::DragMove,
            QtCursor::DragCopy,
            QtCursor::Forbidden,
        ] {
            // SizeVer is ResizeVertical, which only PanelResizeHandle uses
            // and the port has none (ui/no-panelresizehandle). DragMove is
            // Move, and only shows during a drag, which drag_feedback sets
            // after the dock.
            if qt != QtCursor::SizeVer && qt != QtCursor::DragMove {
                assert_eq!(dock_cursor(qt.egui()), qt.egui(), "{qt:?}");
            }
        }
        for kept in [
            CursorIcon::Default,
            CursorIcon::Text,
            CursorIcon::PointingHand,
            CursorIcon::Copy,
            CursorIcon::NotAllowed,
            CursorIcon::ResizeColumn,
        ] {
            assert_eq!(dock_cursor(kept), kept);
        }
    }

    #[test]
    fn labels_are_not_selectable_as_qlabel() {
        let mut style = egui::Style::default();
        apply_style(&mut style);
        assert!(!style.interaction.selectable_labels);
    }

    /// The C++ client's `WM_NORMAL_HINTS` minimum per layout
    /// (`chrome_probe.py`, Qt 6.4, xcb, one server configured): configuration
    /// rows and the minimum.
    type MinSizeCase = (&'static [(&'static str, &'static str)], [f32; 2]);

    const P2: &str = "mainwindow,panel2";

    const CPP_MIN_SIZES: &[MinSizeCase] = &[
        (&[], [685.0, 762.0]),
        (&[("LayoutColumnOrder", "mainwindow")], [208.0, 207.0]),
        (
            &[("LayoutColumnOrder", "panel1,mainwindow")],
            [413.0, 556.0],
        ),
        (&[("LayoutColumnOrder", P2)], [480.0, 762.0]),
        (
            &[("LayoutColumnOrder", "mainwindow,panel1,panel2")],
            [685.0, 762.0],
        ),
        (
            &[
                ("LayoutColumnOrder", "panel1,mainwindow,panel2,panel3"),
                ("LayoutPanel3", "Clock,ServerStatus"),
            ],
            [890.0, 556.0],
        ),
        (&[("SimpleMode", "true")], [876.0, 164.0]),
        (
            &[("LayoutColumnOrder", "mainwindow"), ("SimpleMode", "true")],
            [876.0, 164.0],
        ),
        (
            &[
                ("LayoutColumnOrder", P2),
                ("LayoutPanel2", "Clock"),
                ("ClockDualMode", "false"),
            ],
            [356.0, 207.0],
        ),
        (
            &[
                ("LayoutColumnOrder", P2),
                ("LayoutPanel2", "Clock,ServerStatus"),
            ],
            [480.0, 303.0],
        ),
        (
            &[
                ("LayoutColumnOrder", P2),
                ("LayoutPanel2", "Activity,TriggerBanks,Live"),
            ],
            [413.0, 353.0],
        ),
        (
            &[
                ("LayoutColumnOrder", P2),
                ("LayoutPanel2", "Clock,ServerStatus,Activity,TriggerBanks"),
            ],
            [480.0, 428.0],
        ),
        (
            &[
                ("LayoutColumnOrder", P2),
                (
                    "LayoutPanel2",
                    "Clock,ServerStatus,Activity,TriggerBanks,HttpLog",
                ),
            ],
            [480.0, 632.0],
        ),
        (
            &[
                ("LayoutColumnOrder", P2),
                ("LayoutPanel2", "HttpLog,Inspector"),
            ],
            [413.0, 360.0],
        ),
        (
            &[
                ("LayoutColumnOrder", P2),
                ("LayoutPanel2", "Library,HttpLog,Inspector"),
            ],
            [413.0, 715.0],
        ),
        (
            &[
                ("LayoutColumnOrder", P2),
                ("LayoutPanel2", "Library,Sheets"),
            ],
            [713.0, 705.0],
        ),
    ];

    /// Each panel alone beside the rundown.
    const CPP_ALONE: &[(&str, [f32; 2])] = &[
        ("AudioLevels", [413.0, 207.0]),
        ("Preview", [413.0, 228.0]),
        ("Library", [413.0, 381.0]),
        ("Duration", [413.0, 220.0]),
        ("ServerStatus", [368.0, 207.0]),
        ("Activity", [356.0, 207.0]),
        ("TriggerBanks", [374.0, 207.0]),
        ("Live", [413.0, 228.0]),
        ("NDI", [213.0, 228.0]),
        ("Performance", [356.0, 207.0]),
        ("HttpLog", [356.0, 230.0]),
        ("Sheets", [713.0, 350.0]),
        ("Shotbox", [356.0, 330.0]),
        ("SimpleInspector", [397.0, 350.0]),
        ("Inspector", [413.0, 207.0]),
        ("StatusBar", [237.0, 207.0]),
        ("Clock", [480.0, 207.0]),
    ];

    fn ours(rows: &[(&str, &str)]) -> [f32; 2] {
        use crate::config::Config;
        use crate::panels::Panels;
        let mut config = Config::schema_defaults();
        for (k, v) in rows {
            config.set(*k, *v);
        }
        let layout = crate::layout::build(&config, &Panels::new(&config), 1000);
        let dual = config.get("ClockDualMode");
        let side_by_side =
            (dual.is_empty() || dual == "true") && config.get("ClockStacked") != "true";
        let size = min_window_size(&layout, side_by_side);
        [size.x, size.y]
    }

    #[test]
    fn min_window_size_against_the_cpp_client() {
        for (rows, cpp) in CPP_MIN_SIZES {
            assert_eq!(ours(rows), *cpp, "{rows:?}");
        }
        for (id, cpp) in CPP_ALONE {
            assert_eq!(
                ours(&[("LayoutColumnOrder", P2), ("LayoutPanel2", id)]),
                *cpp,
                "{id} alone"
            );
        }
    }
}
