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

/// The application id the desktop finds the window's entry by.
///
/// Qt on Wayland: with no `desktopFileName` and no organisation domain
/// (`Main.cpp` sets neither), `QWaylandWindow` uses the executable's base
/// name, `casparcg-client`, which is also the desktop entry's name.
///
/// Qt on X11: `WM_CLASS` is ("casparcg-client", "CasparCG Client"): the
/// instance is the executable's name and matches the desktop entry. egui
/// hands one id to winit, which becomes the class with an empty instance
/// (eframe's default would be "CasparCG Client", matching no entry), so the
/// executable's name goes there too and the desktop still finds the entry
/// (DIFFERENCES.md: ui/x11-wm-class).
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
/// The panels set their cursors through [`QtCursor`], which never gives
/// these three, so only what the dock set changes.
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
/// The rundown's (and the button grid's) minimum width, `MainWindow.ui`
/// `widgetRundown`.
pub const MAIN_MIN_WIDTH: f32 = 200.0;
/// A side column's minimum width as the C++ window comes out (each panel's
/// 200 px minimum in a column that loses one pixel to its layout; measured).
pub const SIDE_MIN_WIDTH: f32 = 199.0;
/// A side column holding the Clock with its two cards side by side (two
/// 130 px frames and their margins; measured).
pub const CLOCK_SIDE_BY_SIDE_WIDTH: f32 = 266.0;
/// The menu bar and the central widget's margins over and under the columns,
/// with the rundown at its minimum (the window with the rundown alone is
/// 207 px tall at least; measured).
pub const MAIN_MIN_HEIGHT: f32 = 207.0;
/// What the window adds over the tallest side column (menu bar, margins).
pub const OVER_COLUMNS: f32 = 30.0;

/// The smallest the window may be made: the `QMainWindow`'s
/// `minimumSizeHint` as `rebuildLayout`'s columns give it. The width is the
/// columns' minimum widths side by side with a splitter handle between them
/// (exact against the C++ client for every layout measured,
/// `tests/visual/window-chrome/chrome_probe.py`). The height is the tallest
/// column's panels at Qt's measured `minimumSizeHint` heights
/// ([`crate::dock::qt_hints`]); Qt's own come out taller than that sum for
/// the default columns (DIFFERENCES.md), so the window can be made a little
/// shorter than the C++ one, never less short.
pub fn min_window_size(layout: &crate::layout::Layout, clock_side_by_side: bool) -> egui::Vec2 {
    use crate::dock::{qt_hints, COLUMN_SPACING};
    use crate::layout::{ColumnContent, ColumnItem, CompoundRow};
    let panel_width = |id: &str| {
        if id == "Clock" && clock_side_by_side {
            CLOCK_SIDE_BY_SIDE_WIDTH
        } else {
            SIDE_MIN_WIDTH
        }
    };
    let panel_height = |id: &str| {
        let h = qt_hints(id);
        h.min_hint.max(h.own_min)
    };
    let stack = |items: &[ColumnItem]| -> (f32, f32) {
        let mut width = 0.0f32;
        let mut height = 0.0f32;
        let mut n = 0;
        for item in items {
            if let ColumnItem::Panel(slot) = item {
                width = width.max(panel_width(&slot.id));
                height += panel_height(&slot.id);
                n += 1;
            }
        }
        if n > 1 {
            height += COLUMN_SPACING * (n - 1) as f32;
        }
        (width, height)
    };
    let mut width = 0.0f32;
    let mut height = MAIN_MIN_HEIGHT;
    for column in &layout.columns {
        let (w, h) = match &column.content {
            ColumnContent::Main { .. } => (MAIN_MIN_WIDTH, 0.0),
            ColumnContent::Side { items } => stack(items),
            ColumnContent::Empty => (SIDE_MIN_WIDTH, 0.0),
            ColumnContent::Compound { rows } => {
                let mut w = 0.0f32;
                let mut h = 0.0f32;
                for row in rows {
                    match row {
                        CompoundRow::Segment { columns, .. } => {
                            let parts: Vec<(f32, f32)> = columns.iter().map(|c| stack(c)).collect();
                            let sum: f32 = parts.iter().map(|p| p.0).sum::<f32>()
                                + SPLITTER_HANDLE * parts.len().saturating_sub(1) as f32;
                            w = w.max(sum);
                            h += parts.iter().map(|p| p.1).fold(0.0, f32::max);
                        }
                        CompoundRow::Span {
                            panel: Some(slot), ..
                        } => {
                            w = w.max(panel_width(&slot.id));
                            h += panel_height(&slot.id);
                        }
                        _ => {}
                    }
                }
                (w, h)
            }
        };
        width += w;
        height = height.max(h + OVER_COLUMNS);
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

    // difference: ui/x11-wm-class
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
            // and the port has none (ui/no-panelresizehandle).
            if qt != QtCursor::SizeVer {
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
    /// (`chrome_probe.py`, Qt 6.4, xcb, one server configured).
    /// A layout's name, its configuration rows and the C++ minimum.
    type MinSizeCase = (
        &'static str,
        &'static [(&'static str, &'static str)],
        [f32; 2],
    );

    const CPP_MIN_SIZES: &[MinSizeCase] = &[
        ("default", &[], [685.0, 762.0]),
        (
            "one-column",
            &[("LayoutColumnOrder", "mainwindow")],
            [208.0, 207.0],
        ),
        (
            "panel1-only",
            &[("LayoutColumnOrder", "panel1,mainwindow")],
            [413.0, 556.0],
        ),
        (
            "panel2-only",
            &[("LayoutColumnOrder", "mainwindow,panel2")],
            [480.0, 762.0],
        ),
        (
            "rundown-left",
            &[("LayoutColumnOrder", "mainwindow,panel1,panel2")],
            [685.0, 762.0],
        ),
    ];

    // difference: ui/min-window-height-lower
    #[test]
    fn min_window_size_against_the_cpp_client() {
        use crate::config::Config;
        use crate::panels::Panels;
        for (name, rows, cpp) in CPP_MIN_SIZES {
            let mut config = Config::schema_defaults();
            for (k, v) in *rows {
                config.set(*k, *v);
            }
            let layout = crate::layout::build(&config, &Panels::new(&config), 1000);
            let ours = min_window_size(&layout, true);
            assert_eq!(ours.x, cpp[0], "{name} width");
            // Never taller than the C++ window may be made.
            assert!(ours.y <= cpp[1], "{name} height {} > {}", ours.y, cpp[1]);
            if *name == "one-column" {
                assert_eq!(ours.y, cpp[1]);
            }
        }
    }
}
