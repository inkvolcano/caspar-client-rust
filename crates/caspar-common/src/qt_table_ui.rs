//! The egui drawing of a [`crate::qt_table::ItemView`]: a framed table with a
//! header, rows one item tall, scroll bars as needed, and Qt's mouse and
//! keyboard handling (work item 398).
//!
//! The caller owns the [`ItemView`] (current cell, selection, scrolling,
//! header sizes and order) and keeps it between frames. Keys reach the
//! caller's `filter` first, as `installEventFilter` on the tree has them in
//! the C++ client; what the filter leaves goes to the view, and what the view
//! does not take stays in egui's input for the window (Esc closing a dialog,
//! a window hotkey).

use crate::qt_table::{Button, Header, ItemView, Key, Mods, Reply, START_DRAG_DISTANCE};
use egui::{
    Color32, CursorIcon, Event, Id, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2,
};

/// Width of a scroll bar (`PM_ScrollBarExtent`, 14 px in the C++ tables).
pub const SCROLL_BAR: f32 = 14.0;

/// How a table looks.
#[derive(Clone, Debug)]
pub struct TableLook {
    /// Height of a row (18 px with the Settings icons, 15 px for text only).
    pub row_height: f32,
    /// Height of the header (19 px).
    pub header_height: f32,
    /// `alternatingRowColors`.
    pub alternating: bool,
    /// Columns whose delegate takes the mouse (the template table's stepper):
    /// a press there neither selects nor moves the current cell.
    pub delegate_columns: Vec<usize>,
    /// The frame colour (`border-color: firebrick` for an empty server list).
    pub frame: Option<Color32>,
    /// What a screen reader calls the table (its tree, header and scroll
    /// bars).
    pub name: String,
}

impl Default for TableLook {
    fn default() -> Self {
        Self {
            row_height: 18.0,
            header_height: 19.0,
            alternating: false,
            delegate_columns: Vec::new(),
            frame: None,
            name: String::new(),
        }
    }
}

/// What a cell painter is told.
pub struct Cell {
    /// Row.
    pub row: usize,
    /// Logical column.
    pub column: usize,
    /// The cell on screen.
    pub rect: Rect,
    /// The row is selected.
    pub selected: bool,
}

/// What one frame of the table did.
#[derive(Default)]
pub struct TableOutput {
    /// The view's replies, merged (current change, activation, copy ...).
    pub reply: Reply,
    /// A press in a delegate column: row, column, and where in the cell
    /// (0..1 from the top).
    pub delegate_press: Option<(usize, usize, f32)>,
    /// A row dragged away from where the press was.
    pub drag_row: Option<usize>,
    /// The table's response (for drops).
    pub response: Option<egui::Response>,
    /// The table has the keyboard focus.
    pub has_focus: bool,
}

fn merge(into: &mut Reply, r: Reply) {
    into.taken |= r.taken;
    into.current_changed |= r.current_changed;
    if r.activated.is_some() {
        into.activated = r.activated;
    }
    if r.double_clicked.is_some() {
        into.double_clicked = r.double_clicked;
    }
    if r.copy.is_some() {
        into.copy = r.copy;
    }
    if r.focus_next.is_some() {
        into.focus_next = r.focus_next;
    }
}

#[derive(Clone, Copy, Debug)]
enum HeaderDrag {
    Resize {
        section: usize,
        start_size: i32,
        start_x: f32,
    },
    Move {
        section: usize,
        start_x: f32,
        target: usize,
        moving: bool,
    },
}

fn view_key(key: egui::Key, m: Modifiers) -> Option<Key> {
    Some(match key {
        egui::Key::ArrowUp => Key::Up,
        egui::Key::ArrowDown => Key::Down,
        egui::Key::ArrowLeft => Key::Left,
        egui::Key::ArrowRight => Key::Right,
        egui::Key::Home => Key::Home,
        egui::Key::End => Key::End,
        egui::Key::PageUp => Key::PageUp,
        egui::Key::PageDown => Key::PageDown,
        egui::Key::Space if !m.command => Key::Space,
        egui::Key::Enter => Key::Enter,
        egui::Key::Tab if m.shift => Key::Backtab,
        egui::Key::Tab => Key::Tab,
        egui::Key::A if m.command && !m.shift && !m.alt => Key::SelectAll,
        egui::Key::C if m.command && !m.shift && !m.alt => Key::Copy,
        _ => return None,
    })
}

/// Draws the table `size` big (frame included) and handles its input.
///
/// `text(row, column)` gives a cell's text (also for typing and Ctrl+C);
/// `paint(painter, cell)` may draw a cell itself and return true, or leave it
/// to the table, which draws the text elided. `filter(key, modifiers)` sees
/// each key first while the table has the focus and returns true for keys
/// it used; the keys after a used one wait for the next frame. `observe`
/// gets the table body's response before any key is used.
#[allow(clippy::too_many_arguments)]
pub fn table(
    ui: &mut Ui,
    id: Id,
    view: &mut ItemView,
    titles: &[&str],
    size: Vec2,
    look: &TableLook,
    text: &dyn Fn(usize, usize) -> String,
    paint: &mut dyn FnMut(&egui::Painter, &Cell) -> bool,
    filter: &mut dyn FnMut(egui::Key, Modifiers) -> bool,
    observe: &mut dyn FnMut(&Ui, &egui::Response),
) -> TableOutput {
    let mut out = TableOutput::default();
    let (outer, _) = ui.allocate_exact_size(size, Sense::hover());
    let inner = outer.shrink(1.0);
    let header_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width(), look.header_height));
    let mut body = Rect::from_min_max(Pos2::new(inner.left(), header_rect.bottom()), inner.max);

    // Scroll bars as needed: one may bring the other.
    view.row_height = look.row_height.round().max(1.0) as i32;
    let rows_h = view.rows as f32 * look.row_height;
    let mut v_bar = rows_h > body.height();
    let h_bar = view.header.length() as f32 > body.width() - if v_bar { SCROLL_BAR } else { 0.0 };
    if h_bar && !v_bar {
        v_bar = rows_h > body.height() - SCROLL_BAR;
    }
    if v_bar {
        body.max.x -= SCROLL_BAR;
    }
    if h_bar {
        body.max.y -= SCROLL_BAR;
    }
    view.set_viewport(body.width().round() as i32, body.height().round() as i32);

    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(outer);
    painter.rect_filled(inner, 0.0, visuals.extreme_bg_color);
    let frame = look
        .frame
        .unwrap_or(visuals.widgets.noninteractive.bg_stroke.color);
    painter.rect_stroke(
        outer,
        0.0,
        Stroke::new(1.0, frame),
        egui::StrokeKind::Inside,
    );

    // ── Header ──────────────────────────────────────────────
    let header_id = id.with("header");
    let header_response = ui.interact(header_rect, header_id, Sense::click_and_drag());
    let label = |what: &str| {
        let name = if look.name.is_empty() {
            "Table"
        } else {
            look.name.as_str()
        };
        if what.is_empty() {
            name.to_owned()
        } else {
            format!("{name} {what}")
        }
    };
    ui.ctx().accesskit_node_builder(header_response.id, |node| {
        node.set_role(egui::accesskit::Role::Group);
        node.set_label(label("header"));
    });
    let header_painter = ui.painter_at(header_rect);
    let left = view.left as f32;
    let font = egui::TextStyle::Body.resolve(ui.style());
    for v in 0..view.header.count() {
        let l = view.header.logical(v);
        let w = view.header.shown_size(l) as f32;
        if w <= 0.0 {
            continue;
        }
        let x = header_rect.left() + view.header.position(l) as f32 - left;
        let r = Rect::from_min_size(
            Pos2::new(x, header_rect.top()),
            Vec2::new(w, header_rect.height()),
        );
        header_painter.rect_filled(r, 0.0, visuals.widgets.noninteractive.weak_bg_fill);
        header_painter.line_segment(
            [r.right_top(), r.right_bottom()],
            Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
        );
        let title = titles.get(l).copied().unwrap_or("");
        let galley = elided(ui, title, font.clone(), visuals.text_color(), w - 8.0);
        header_painter.galley(
            Pos2::new(r.left() + 4.0, r.center().y - galley.size().y / 2.0),
            galley,
            visuals.text_color(),
        );
    }
    let drag_key = id.with("header-drag");
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let hx = |p: Pos2| (p.x - header_rect.left() + left).round() as i32;
    if let Some(p) = header_response.hover_pos() {
        if view.header.handle_at(hx(p)).is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
    }
    let mouse_focus = id.with("mouse-focus");
    let refocus = id.with("header-refocus");
    // egui drops the focus after a click on a widget that does not take it;
    // Qt's header hands its focus to the view, so take it back a frame on.
    let again = ui
        .data_mut(|d| d.remove_temp::<bool>(refocus))
        .unwrap_or(false);
    if header_response.clicked() || header_response.drag_stopped() {
        ui.data_mut(|d| d.insert_temp(refocus, true));
    }
    if again
        || header_response.is_pointer_button_down_on()
        || header_response.clicked()
        || header_response.drag_stopped()
    {
        // A press on the header gives the view the focus, by the mouse (so
        // no row becomes current).
        ui.memory_mut(|m| m.request_focus(id));
        ui.data_mut(|d| d.insert_temp(mouse_focus, true));
    }
    if header_response.drag_started() {
        if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
            let x = hx(p);
            let drag = if let Some(section) = view.header.handle_at(x) {
                Some(HeaderDrag::Resize {
                    section,
                    start_size: view.header.sizes[section],
                    start_x: p.x,
                })
            } else {
                view.header
                    .visual_at(x)
                    .map(|v| view.header.logical(v))
                    .filter(|&l| view.header.can_move(l))
                    .map(|section| HeaderDrag::Move {
                        section,
                        start_x: p.x,
                        target: section,
                        moving: false,
                    })
            };
            ui.data_mut(|d| d.insert_temp(drag_key, drag));
        }
    }
    let mut drag: Option<HeaderDrag> = ui.data(|d| d.get_temp(drag_key)).flatten();
    if let (Some(d), Some(p)) = (drag.as_mut(), pointer) {
        if header_response.dragged() {
            match d {
                HeaderDrag::Resize {
                    section,
                    start_size,
                    start_x,
                } => {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                    view.header
                        .resize_by(*section, *start_size, (p.x - *start_x).round() as i32);
                }
                HeaderDrag::Move {
                    section,
                    start_x,
                    target,
                    moving,
                } => {
                    if (p.x - *start_x).abs() >= START_DRAG_DISTANCE as f32 {
                        *moving = true;
                    }
                    if *moving {
                        if let Some(t) = view.header.move_target(*section, hx(p)) {
                            *target = t;
                        }
                        let x = header_rect.left() + view.header.position(*target) as f32 - left;
                        header_painter.line_segment(
                            [
                                Pos2::new(x, header_rect.top()),
                                Pos2::new(x, header_rect.bottom()),
                            ],
                            Stroke::new(2.0, visuals.selection.stroke.color),
                        );
                    }
                }
            }
            ui.data_mut(|data| data.insert_temp(drag_key, Some(*d)));
        }
    }
    if header_response.drag_stopped() {
        if let Some(HeaderDrag::Move {
            section,
            target,
            moving: true,
            ..
        }) = drag
        {
            view.header.move_section(section, target);
        }
        ui.data_mut(|d| d.insert_temp::<Option<HeaderDrag>>(drag_key, None));
    }

    ui.data_mut(|d| d.insert_temp(id.with("geometry"), (header_rect, body)));

    // ── Rows ────────────────────────────────────────────────
    let response = ui.interact(body, id, Sense::click_and_drag().union(Sense::FOCUSABLE));
    // QTreeWidget's accessible role.
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::Tree);
        node.set_label(label(""));
    });
    // The caller sees the press and the frame's keys before the table uses
    // them up (the Inspector's undo capture probes every field).
    observe(ui, &response);
    let rows_painter = ui.painter_at(body);
    let left = view.left as f32;
    let page = view.page_rows() + 1;
    let hovered_row = response
        .hover_pos()
        .and_then(|p| view.row_at((p.y - body.top()) as i32));
    for i in 0..page {
        let row = view.top + i;
        if row >= view.rows {
            break;
        }
        let y = body.top() + i as f32 * look.row_height;
        let row_rect = Rect::from_min_size(
            Pos2::new(body.left(), y),
            Vec2::new(body.width(), look.row_height),
        );
        let selected = view.selected == Some(row);
        if selected {
            rows_painter.rect_filled(row_rect, 0.0, visuals.selection.bg_fill);
        } else if hovered_row == Some(row) {
            rows_painter.rect_filled(row_rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
        } else if look.alternating && row % 2 == 1 {
            rows_painter.rect_filled(row_rect, 0.0, visuals.faint_bg_color);
        }
        for v in 0..view.header.count() {
            let l = view.header.logical(v);
            let w = view.header.shown_size(l) as f32;
            if w <= 0.0 {
                continue;
            }
            let x = body.left() + view.header.position(l) as f32 - left;
            let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, look.row_height));
            if rect.right() < body.left() || rect.left() > body.right() {
                continue;
            }
            let cell = Cell {
                row,
                column: l,
                rect,
                selected,
            };
            let cell_painter = rows_painter.with_clip_rect(rect.intersect(body));
            if !paint(&cell_painter, &cell) {
                let colour = if selected {
                    visuals.selection.stroke.color
                } else {
                    visuals.text_color()
                };
                let galley = elided(ui, &text(row, l), font.clone(), colour, w - 6.0);
                cell_painter.galley(
                    Pos2::new(rect.left() + 3.0, rect.center().y - galley.size().y / 2.0),
                    galley,
                    colour,
                );
            }
        }
    }

    // ── Scroll bars ─────────────────────────────────────────
    if v_bar {
        let track = Rect::from_min_max(
            Pos2::new(body.right(), body.top()),
            Pos2::new(inner.right(), body.bottom()),
        );
        let max_top = view.rows.saturating_sub(view.page_rows());
        if let Some(top) = scroll_bar(
            ui,
            id.with("v"),
            track,
            true,
            view.top as f32,
            max_top as f32,
            view.page_rows() as f32,
        ) {
            view.top = (top.round() as usize).min(max_top);
        }
    }
    if h_bar {
        let track = Rect::from_min_max(
            Pos2::new(body.left(), body.bottom()),
            Pos2::new(body.right(), inner.bottom()),
        );
        let max_left = (view.header.length() - view.header.viewport).max(0);
        if let Some(x) = scroll_bar(
            ui,
            id.with("h"),
            track,
            false,
            view.left as f32,
            max_left as f32,
            view.header.viewport as f32,
        ) {
            view.left = (x.round() as i32).clamp(0, max_left);
        }
    }

    // ── Mouse ───────────────────────────────────────────────
    let cell_at = |view: &ItemView, p: Pos2| -> Option<(usize, usize)> {
        let row = view.row_at((p.y - body.top()).floor() as i32)?;
        let column = view.column_at((p.x - body.left()).floor() as i32)?;
        Some((row, column))
    };
    let (pressed, mods) = ui.input(|i| {
        let pressed = if i.pointer.button_pressed(PointerButton::Primary) {
            Some(Button::Left)
        } else if i.pointer.button_pressed(PointerButton::Secondary) {
            Some(Button::Right)
        } else {
            None
        };
        (
            pressed,
            Mods {
                ctrl: i.modifiers.command,
                shift: i.modifiers.shift,
            },
        )
    });
    let mut clicked_in = false;
    if let (Some(button), Some(p)) = (pressed, response.hover_pos()) {
        clicked_in = true;
        response.request_focus();
        let cell = cell_at(view, p);
        match cell {
            Some((row, column)) if look.delegate_columns.contains(&column) => {
                if button == Button::Left {
                    let rect_top = body.top() + (row - view.top) as f32 * look.row_height;
                    out.delegate_press = Some((row, column, (p.y - rect_top) / look.row_height));
                }
            }
            _ => merge(&mut out.reply, view.click(cell, button, mods)),
        }
    }
    if response.double_clicked() {
        if let Some((row, column)) = response
            .interact_pointer_pos()
            .and_then(|p| cell_at(view, p))
        {
            let reply = view.double_click((row, column));
            if look.delegate_columns.contains(&column) {
                out.reply.double_clicked = reply.double_clicked;
            } else {
                merge(&mut out.reply, reply);
            }
        }
    }
    if response.drag_started() {
        // The row under the press, not where the pointer is by now.
        out.drag_row = ui
            .input(|i| i.pointer.press_origin())
            .and_then(|p| view.row_at((p.y - body.top()) as i32));
    }
    if response.hovered() {
        let (lines, shift) = ui.input(|i| {
            let mut lines = Vec2::ZERO;
            for e in &i.events {
                if let Event::MouseWheel { unit, delta, .. } = e {
                    lines += match unit {
                        egui::MouseWheelUnit::Line => *delta,
                        egui::MouseWheelUnit::Page => *delta * view.page_rows() as f32 / 3.0,
                        egui::MouseWheelUnit::Point => *delta / 40.0,
                    };
                }
            }
            (lines, i.modifiers.shift)
        });
        // QApplication::wheelScrollLines: three rows a notch.
        let (dx, dy) = if shift {
            (lines.y, 0.0)
        } else {
            (lines.x, lines.y)
        };
        if dy != 0.0 {
            let max_top = view.rows.saturating_sub(view.page_rows()) as f32;
            view.top = (view.top as f32 - dy * 3.0).round().clamp(0.0, max_top) as usize;
        }
        if dx != 0.0 {
            let max_left = (view.header.length() - view.header.viewport).max(0);
            view.left = (view.left - (dx * 20.0) as i32).clamp(0, max_left);
        }
    }

    // ── Keyboard ────────────────────────────────────────────
    let by_mouse = ui
        .data_mut(|d| d.remove_temp::<bool>(mouse_focus))
        .unwrap_or(false);
    // egui's gained_focus misses a focus requested between two passes, so
    // keep our own "had the focus" flag.
    let had_key = id.with("had-focus");
    let had = ui
        .data_mut(|d| d.get_temp::<bool>(had_key))
        .unwrap_or(false);
    let focused_now = response.has_focus();
    ui.data_mut(|d| d.insert_temp(had_key, focused_now));
    if focused_now && !had && !clicked_in && !by_mouse {
        // Tab or Shift+Tab into the table.
        view.focus_in();
    }
    let has_focus = response.has_focus();
    // Keys held back last frame (after a key the caller acts on) belong to
    // the table only while it keeps the focus: once a dialog or Tab took it,
    // they are dropped, as Qt's blocked main window drops them.
    let pending_key = id.with("pending-keys");
    if !has_focus {
        ui.data_mut(|d| d.remove_temp::<Vec<Event>>(pending_key));
    }
    if has_focus {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    tab: false,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                },
            )
        });
        let now = (ui.input(|i| i.time) * 1000.0) as u64;
        // Keys left over from the last frame (after a key the filter used:
        // see below) come first, as Qt handles each key in order.
        let pending = ui
            .data_mut(|d| d.remove_temp::<Vec<Event>>(pending_key))
            .unwrap_or_default();
        let fresh = ui.input(|i| i.events.clone());
        let carried = pending.len();
        let events: Vec<Event> = pending.into_iter().chain(fresh).collect();
        let mut used: Vec<usize> = Vec::new();
        let mut later: Vec<Event> = Vec::new();
        // Ctrl+C, Ctrl+V and Ctrl+X can come as both the clipboard event and
        // the key: they count once.
        let mut clipboard_done: Vec<egui::Key> = Vec::new();
        for (n, e) in events.iter().enumerate() {
            let (key, m) = match e {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => (*key, *modifiers),
                Event::Copy => (egui::Key::C, Modifiers::COMMAND),
                Event::Paste(_) => (egui::Key::V, Modifiers::COMMAND),
                Event::Cut => (egui::Key::X, Modifiers::COMMAND),
                Event::Text(t) => {
                    for c in t.chars().filter(|c| !c.is_control()) {
                        merge(
                            &mut out.reply,
                            view.key(Key::Text(c), Mods::default(), now, text),
                        );
                    }
                    used.push(n);
                    continue;
                }
                _ => continue,
            };
            let clipboard_key =
                m.command && matches!(key, egui::Key::C | egui::Key::V | egui::Key::X);
            if clipboard_key && clipboard_done.contains(&key) {
                used.push(n);
                continue;
            }
            if clipboard_key {
                clipboard_done.push(key);
            }
            if filter(key, m) {
                used.push(n);
                // The caller acts on the key after this frame, on the row
                // current now. Qt handles it before the next key, so the
                // keys after it wait for the next frame.
                // Ctrl+C and Copy are one press: its twin is used up too.
                let mut twin = clipboard_key;
                for (k, rest) in events.iter().enumerate().skip(n + 1) {
                    let same_press = match rest {
                        Event::Copy => key == egui::Key::C,
                        Event::Paste(_) => key == egui::Key::V,
                        Event::Cut => key == egui::Key::X,
                        Event::Key {
                            key: k2,
                            pressed: true,
                            modifiers,
                            ..
                        } => *k2 == key && modifiers.command && !matches!(e, Event::Key { .. }),
                        _ => false,
                    };
                    if twin && same_press {
                        twin = false;
                        used.push(k);
                        continue;
                    }
                    if matches!(
                        rest,
                        Event::Key { .. }
                            | Event::Text(_)
                            | Event::Copy
                            | Event::Paste(_)
                            | Event::Cut
                    ) {
                        later.push(rest.clone());
                        used.push(k);
                    }
                }
                break;
            }
            let Some(k) = view_key(key, m) else {
                continue;
            };
            if k == Key::Tab || k == Key::Backtab {
                // egui moves the focus on, as Qt does with tabKeyNavigation off.
                used.push(n);
                continue;
            }
            let reply = view.key(
                k,
                Mods {
                    ctrl: m.command,
                    shift: m.shift,
                },
                now,
                text,
            );
            if reply.taken {
                used.push(n);
            }
            merge(&mut out.reply, reply);
        }
        if !used.is_empty() {
            // Indices past the carried-over keys are this frame's input.
            ui.input_mut(|i| {
                let mut n = carried;
                i.events.retain(|_| {
                    let keep = !used.contains(&n);
                    n += 1;
                    keep
                });
            });
        }
        if !later.is_empty() {
            ui.data_mut(|d| d.insert_temp(pending_key, later));
            ui.ctx().request_repaint();
        }
        if out.reply.current_changed || out.reply.taken {
            ui.ctx().request_repaint();
        }
    }
    if let Some(text) = out.reply.copy.clone() {
        ui.ctx().copy_text(text);
    }
    out.has_focus = has_focus;
    out.response = Some(response);
    out
}

/// Text cut to `width` with "…" at the end (`Qt::ElideRight`).
fn elided(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    colour: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, colour);
    job.wrap = egui::text::TextWrapping {
        max_width: width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// A plain scroll bar: returns the new value while its thumb is dragged or
/// its track clicked.
fn scroll_bar(
    ui: &mut Ui,
    id: Id,
    track: Rect,
    vertical: bool,
    value: f32,
    max: f32,
    page: f32,
) -> Option<f32> {
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(track);
    painter.rect_filled(track, 0.0, visuals.extreme_bg_color);
    let length = if vertical {
        track.height()
    } else {
        track.width()
    };
    let total = max + page;
    let thumb_len = (length * page / total.max(1.0)).max(12.0).min(length);
    let travel = (length - thumb_len).max(1.0);
    let pos = if max > 0.0 { value / max * travel } else { 0.0 };
    let thumb = if vertical {
        Rect::from_min_size(
            Pos2::new(track.left() + 2.0, track.top() + pos),
            Vec2::new(track.width() - 4.0, thumb_len),
        )
    } else {
        Rect::from_min_size(
            Pos2::new(track.left() + pos, track.top() + 2.0),
            Vec2::new(thumb_len, track.height() - 4.0),
        )
    };
    let response = ui.interact(track, id, Sense::click_and_drag());
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::ScrollBar);
        node.set_label(if vertical { "Vertical" } else { "Horizontal" });
    });
    painter.rect_filled(
        thumb,
        3.0,
        if response.dragged() {
            visuals.widgets.active.bg_fill
        } else {
            visuals.widgets.inactive.bg_fill
        },
    );
    let p = response.interact_pointer_pos()?;
    if !(response.dragged() || response.clicked()) {
        return None;
    }
    let along = if vertical {
        p.y - track.top()
    } else {
        p.x - track.left()
    };
    Some(((along - thumb_len / 2.0) / travel * max).clamp(0.0, max))
}

/// Where table `id` drew its header and its rows last frame (for tests that
/// click on cells).
pub fn geometry(ctx: &egui::Context, id: Id) -> Option<(Rect, Rect)> {
    ctx.data(|d| d.get_temp(id.with("geometry")))
}

/// The centre of a cell on screen, from the last frame's geometry.
pub fn cell_centre(
    ctx: &egui::Context,
    id: Id,
    view: &ItemView,
    row: usize,
    column: usize,
) -> Option<Pos2> {
    let (_, body) = geometry(ctx, id)?;
    if row < view.top {
        return None;
    }
    let y = body.top()
        + (row - view.top) as f32 * view.row_height as f32
        + view.row_height as f32 / 2.0;
    let x = body.left() + view.header.position(column) as f32 - view.left as f32
        + view.header.shown_size(column) as f32 / 2.0;
    Some(Pos2::new(x, y))
}

/// A header with these titles' sizes, for tests and simple tables.
pub fn header(sizes: &[i32], min_section: i32) -> Header {
    Header::new(sizes, min_section)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qt_table::Header;

    fn run(
        ctx: &egui::Context,
        view: &mut ItemView,
        events: Vec<Event>,
        seen: &mut Vec<(egui::Key, Option<usize>)>,
    ) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let current = view.current.map(|(r, _)| r);
            let mut filter = |key: egui::Key, _: Modifiers| {
                seen.push((key, current));
                key == egui::Key::Delete
            };
            table(
                ui,
                Id::unique("order test"),
                view,
                &["Key", "Value"],
                Vec2::new(300.0, 120.0),
                &TableLook::default(),
                &|_, _| String::new(),
                &mut |_, _| false,
                &mut filter,
                &mut |_, _| {},
            );
        });
        out.textures_delta.clear();
    }

    fn key(key: egui::Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    /// Qt handles each key before the next: a key the caller acts on (Delete)
    /// sees the row current when it was pressed, and a Down pressed after it
    /// in the same frame moves only on the next frame.
    #[test]
    fn keys_after_a_used_key_wait_for_the_next_frame() {
        let ctx = egui::Context::default();
        let mut view = ItemView::new(Header::new(&[100, 100], 36), 4, 18);
        view.set_current_row(Some(1));
        let mut seen = Vec::new();
        ctx.memory_mut(|m| m.request_focus(Id::unique("order test")));
        run(&ctx, &mut view, Vec::new(), &mut seen);
        run(
            &ctx,
            &mut view,
            vec![key(egui::Key::Delete), key(egui::Key::ArrowDown)],
            &mut seen,
        );
        assert_eq!(seen, [(egui::Key::Delete, Some(1))]);
        assert_eq!(
            view.current.map(|(r, _)| r),
            Some(1),
            "Down has not moved yet"
        );
        run(&ctx, &mut view, Vec::new(), &mut seen);
        assert_eq!(
            view.current.map(|(r, _)| r),
            Some(2),
            "Down moved on the next frame"
        );
    }

    /// Held keys go when the table loses the focus (a dialog opened by the
    /// used key took it): they never reach the table later.
    #[test]
    fn held_keys_are_dropped_when_the_focus_leaves() {
        let ctx = egui::Context::default();
        let mut view = ItemView::new(Header::new(&[100, 100], 36), 4, 18);
        view.set_current_row(Some(1));
        let mut seen = Vec::new();
        ctx.memory_mut(|m| m.request_focus(Id::unique("order test")));
        run(&ctx, &mut view, Vec::new(), &mut seen);
        run(
            &ctx,
            &mut view,
            vec![key(egui::Key::Delete), key(egui::Key::ArrowDown)],
            &mut seen,
        );
        ctx.memory_mut(|m| m.surrender_focus(Id::unique("order test")));
        run(&ctx, &mut view, Vec::new(), &mut seen);
        ctx.memory_mut(|m| m.request_focus(Id::unique("order test")));
        run(&ctx, &mut view, Vec::new(), &mut seen);
        run(&ctx, &mut view, Vec::new(), &mut seen);
        assert_eq!(
            view.current.map(|(r, _)| r),
            Some(1),
            "the held Down was dropped"
        );
    }
}
