//! The mouse cursors the C++ client's widgets show, as egui cursors
//! (item 383, `docs/parity/window-chrome.md`). Panels set cursors through
//! [`QtCursor`] so the shell can tell its own dock cursors from theirs
//! (`caspar_ui::window_chrome::dock_cursor`).

use egui::CursorIcon;

/// The cursor shapes the C++ client asks Qt for, or Qt's widgets use on
/// their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QtCursor {
    /// `Qt::ArrowCursor`: buttons, labels, lists, tabs, menus.
    Arrow,
    /// `Qt::IBeamCursor`: `QLineEdit`, `QTextEdit`, spin box and editable
    /// combo text, and labels with `Qt::TextSelectableByMouse`.
    IBeam,
    /// `Qt::PointingHandCursor`: links in labels and `QTextBrowser`, the
    /// gateway Return/target buttons, the Settings colour swatches.
    PointingHand,
    /// `Qt::OpenHandCursor`: Shotbox rows, Preview content you can pan,
    /// Inspector invoke rows.
    OpenHand,
    /// `Qt::ClosedHandCursor`: while panning the Preview or dragging an
    /// Inspector invoke row.
    ClosedHand,
    /// `Qt::SplitHCursor`: a horizontal `QSplitter`'s handle (the
    /// main window's columns, Server Config's two halves).
    SplitH,
    /// `Qt::SplitVCursor`: a vertical `QSplitter`'s handle.
    SplitV,
    /// `Qt::SizeVerCursor`: `PanelResizeHandle`.
    SizeVer,
    /// `Qt::DragMoveCursor`: a move drag over a place that takes it
    /// (rundown rows, Shotbox cells).
    DragMove,
    /// `Qt::DragCopyCursor`: a copy drag (Library, presets, template and
    /// HTTP data keys) over a place that takes it.
    DragCopy,
    /// `Qt::ForbiddenCursor`: a drag over a place that does not take it.
    Forbidden,
}

impl QtCursor {
    /// The egui cursor that gives this shape on each platform (winit's
    /// mapping): the X11 cursor theme name Qt asks for first, macOS's
    /// `NSCursor`, and on Windows the same system cursor where Qt uses one.
    ///
    /// Qt draws its own pictures on Windows for the hands, the splitters and
    /// the drag cursors; winit has only system cursors, so there the hands
    /// and splitters would come out as `IDC_SIZEALL`/`IDC_SIZEWE`; the window
    /// puts Qt's pictures back (`caspar_ui::native_cursor`).
    pub fn egui(self) -> CursorIcon {
        match self {
            QtCursor::Arrow => CursorIcon::Default,
            QtCursor::IBeam => CursorIcon::Text,
            QtCursor::PointingHand => CursorIcon::PointingHand,
            QtCursor::OpenHand => CursorIcon::Grab,
            QtCursor::ClosedHand => CursorIcon::Grabbing,
            // xcb: "split_h"/"col-resize"; macOS resizeLeftRight.
            QtCursor::SplitH => CursorIcon::ResizeColumn,
            QtCursor::SplitV => CursorIcon::ResizeRow,
            // xcb: "size_ver"/"ns-resize".
            QtCursor::SizeVer => CursorIcon::ResizeVertical,
            // macOS draws the plain arrow for a move drag. Elsewhere egui's
            // Move, which the window turns into Qt's picture (Windows) or
            // the theme's "dnd-move" (X11): caspar_ui::native_cursor.
            QtCursor::DragMove if cfg!(target_os = "macos") => CursorIcon::Default,
            QtCursor::DragMove => CursorIcon::Move,
            // xcb "dnd-copy"/"copy", macOS dragCopyCursor; Windows the arrow
            // (Qt adds a small plus there).
            QtCursor::DragCopy => CursorIcon::Copy,
            // xcb: "forbidden"/"not-allowed"/"crossed_circle".
            QtCursor::Forbidden => CursorIcon::NotAllowed,
        }
    }
}

impl QtCursor {
    /// [`QtCursor::egui`] as the cursor of a hovered response.
    pub fn on_hover(self, response: egui::Response) -> egui::Response {
        response.on_hover_cursor(self.egui())
    }

    /// Makes this the frame's cursor.
    pub fn set(self, ctx: &egui::Context) {
        ctx.set_cursor_icon(self.egui());
    }
}

/// The cursor a drop target under the pointer asked for this frame.
#[derive(Clone, Copy, Default)]
struct DropHere(Option<QtCursor>);

fn drop_here_id() -> egui::Id {
    egui::Id::unique("caspar-drop-here")
}

/// A drop target that takes the drag in flight says so while the pointer is
/// over it, with the drop action its `dragMoveEvent` sets: `DragCopy` for
/// Library, preset and rundown rows (`exec(Qt::CopyAction)`), `DragMove` for
/// rundown tabs, Shotbox rows and the Settings layout lists.
/// [`drag_feedback`] turns that into the frame's cursor.
pub fn drop_here(ctx: &egui::Context, shape: QtCursor) {
    ctx.data_mut(|d| d.insert_temp(drop_here_id(), DropHere(Some(shape))));
}

/// What Qt shows while a `QDrag` is in flight: the drop action's cursor over
/// a widget that accepts it ([`drop_here`]), `Qt::ForbiddenCursor`
/// everywhere else. Called once at the end of the frame, after every panel
/// and dialog had its say. Nothing changes when no drag is in flight.
pub fn drag_feedback(ctx: &egui::Context) {
    let marked = ctx.data_mut(|d| d.remove_temp::<DropHere>(drop_here_id()));
    if !egui::DragAndDrop::has_any_payload(ctx) || !ctx.input(|i| i.pointer.any_down()) {
        return;
    }
    let shape = marked.and_then(|m| m.0).unwrap_or(QtCursor::Forbidden);
    shape.set(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qt_shapes_map_to_the_platform_cursors_qt_uses() {
        use QtCursor::*;
        let table = [
            (Arrow, CursorIcon::Default),
            (IBeam, CursorIcon::Text),
            (PointingHand, CursorIcon::PointingHand),
            (OpenHand, CursorIcon::Grab),
            (ClosedHand, CursorIcon::Grabbing),
            (SplitH, CursorIcon::ResizeColumn),
            (SplitV, CursorIcon::ResizeRow),
            (SizeVer, CursorIcon::ResizeVertical),
            (
                DragMove,
                if cfg!(target_os = "macos") {
                    CursorIcon::Default
                } else {
                    CursorIcon::Move
                },
            ),
            (DragCopy, CursorIcon::Copy),
            (Forbidden, CursorIcon::NotAllowed),
        ];
        for (qt, egui) in table {
            assert_eq!(qt.egui(), egui, "{qt:?}");
        }
    }

    fn frame(ctx: &egui::Context, down: bool, add: impl Fn(&egui::Context)) -> egui::CursorIcon {
        let mut input = egui::RawInput::default();
        input
            .events
            .push(egui::Event::PointerMoved(egui::pos2(10.0, 10.0)));
        if down {
            input.events.push(egui::Event::PointerButton {
                pos: egui::pos2(10.0, 10.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            });
        }
        let mut out = ctx.run_ui(input, |ui| {
            add(ui.ctx());
            drag_feedback(ui.ctx());
        });
        out.textures_delta.clear();
        out.platform_output.cursor_icon
    }

    #[test]
    fn a_drag_shows_forbidden_unless_a_target_takes_it() {
        let ctx = egui::Context::default();
        // No drag: nothing changes.
        assert_eq!(frame(&ctx, false, |_| {}), CursorIcon::Default);
        egui::DragAndDrop::set_payload(&ctx, 1_u32);
        assert_eq!(frame(&ctx, true, |_| {}), CursorIcon::NotAllowed);
        egui::DragAndDrop::set_payload(&ctx, 1_u32);
        assert_eq!(
            frame(&ctx, true, |ctx| drop_here(ctx, QtCursor::DragCopy)),
            CursorIcon::Copy
        );
        // The mark lasts one frame.
        egui::DragAndDrop::set_payload(&ctx, 1_u32);
        assert_eq!(frame(&ctx, true, |_| {}), CursorIcon::NotAllowed);
    }
}
