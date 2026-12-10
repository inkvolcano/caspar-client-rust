//! What a drag looks and feels like in the C++ client, which gets it from Qt:
//! when a press becomes a drag, what travels with the cursor, how a list
//! scrolls when the cursor holds still near its edge, and how Esc ends it.
//!
//! Qt 6.4.2 facts this follows (read from qtbase, checked where marked):
//!
//! - **Start.** `QApplication::startDragDistance()` is 10 on Windows and on
//!   X11 at up to 100 dpi (`QPlatformTheme::defaultThemeHint`,
//!   `QXcbIntegration::styleHint`). The client's own drag sources start at a
//!   Manhattan distance of 10 or more (`RundownTreeBaseWidget`, the Library
//!   trees, Shotbox rows); `QTabBar` starts moving a tab at more than 10. A
//!   press held still never becomes a drag, however long.
//! - **Picture.** A `QDrag` with no pixmap shows nothing but the drag cursor:
//!   on X11 the shaped pixmap window stays empty, on Windows
//!   `QWindowsOleDropSource::createCursors` uses the plain drag cursors. The
//!   rundown, Library, preset and stored-data drags set none. A Shotbox row
//!   drag shows the row (`frame->grab()`) with Qt's default hot spot
//!   (-10, -10): the picture's top left is 10 px right of and below the
//!   cursor. A rundown tab dragged out of its bar in split view shows the tab
//!   (`tabBar->grab(tabRect)`) centred on the cursor.
//! - **Auto-scroll** ([`AutoScroll`], checked against Qt by
//!   `oracle/drag_look`): see there.
//! - **Esc** ends a drag whatever modifiers are held (`QBasicDrag`'s event
//!   filter on X11, `QueryContinueDrag`'s `fEscapePressed` on Windows).

/// `QApplication::startDragDistance()`: how far, as a Manhattan length in
/// logical pixels, a press has to move before it is a drag.
pub const START_DRAG_DISTANCE: i32 = 10;

/// Whether a press at `from` that is now at `to` has become a drag, as the
/// client's drag sources test it:
/// `(pos - start).manhattanLength() >= QApplication::startDragDistance()`.
/// Positions are rounded to whole pixels first, as Qt's `QPoint`s are.
pub fn drag_distance_reached(from: (f32, f32), to: (f32, f32)) -> bool {
    manhattan(from, to) >= START_DRAG_DISTANCE
}

/// `QTabBar::mouseMoveEvent`'s test for a movable tab: more than
/// `startDragDistance()`, not "at least".
pub fn tab_drag_distance_reached(from: (f32, f32), to: (f32, f32)) -> bool {
    manhattan(from, to) > START_DRAG_DISTANCE
}

fn manhattan(from: (f32, f32), to: (f32, f32)) -> i32 {
    let r = |v: f32| v.round() as i32;
    (r(to.0) - r(from.0)).abs() + (r(to.1) - r(from.1)).abs()
}

/// Qt's default drag hot spot (`QDragPrivate::hotspot`, -10, -10): where the
/// picture's top left sits from the cursor when the source sets no hot spot.
pub const DEFAULT_HOT_SPOT: (f32, f32) = (-10.0, -10.0);

/// `QAbstractItemView`'s auto-scroll margin (`autoScrollMargin`).
pub const AUTO_SCROLL_MARGIN: i32 = 16;

/// The auto-scroll timer's interval in a view that scrolls by pixel
/// (`QAbstractItemViewPrivate::startAutoScroll`; 150 ms for per-item views,
/// which the client's drop targets are not).
pub const AUTO_SCROLL_INTERVAL_MS: u64 = 50;

/// One scroll bar of a view, in pixels: its value, its maximum (the minimum
/// is 0) and its page step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScrollBar {
    /// Where it is.
    pub value: i32,
    /// The furthest it goes.
    pub max: i32,
    /// `pageStep()`: for a per-pixel view, the viewport's size along it.
    pub page_step: i32,
}

impl ScrollBar {
    fn set(&mut self, value: i32) {
        self.value = value.clamp(0, self.max.max(0));
    }
}

/// A scrolling view as auto-scroll sees it: its viewport size and both bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScrollView {
    /// The viewport's width.
    pub width: i32,
    /// The viewport's height.
    pub height: i32,
    /// The vertical bar.
    pub vertical: ScrollBar,
    /// The horizontal bar.
    pub horizontal: ScrollBar,
}

impl ScrollView {
    /// `QAbstractItemViewPrivate::offset()`: how far the content is scrolled.
    fn offset(&self) -> (i32, i32) {
        (self.horizontal.value, self.vertical.value)
    }

    /// `shouldAutoScroll`: whether `pos` (viewport coordinates) is in the
    /// margin. The viewport rectangle's right and bottom are inclusive
    /// (`QRect`), so the bottom margin is `height - 1 - y < 16`.
    fn in_margin(&self, (x, y): (i32, i32)) -> bool {
        let (right, bottom) = (self.width - 1, self.height - 1);
        y < AUTO_SCROLL_MARGIN
            || bottom - y < AUTO_SCROLL_MARGIN
            || x < AUTO_SCROLL_MARGIN
            || right - x < AUTO_SCROLL_MARGIN
    }
}

/// `QAbstractItemView`'s auto-scroll under a drag, as the C++ rundown tree
/// gets it (`oracle/drag_look`, `tests/golden/drag_autoscroll.golden`).
///
/// Every drag move inside the 16 px margin (re)starts a 50 ms timer and sets
/// the step back to 0. Each tick adds 1 to the step (up to the larger page
/// step) and scrolls by it towards the edge the cursor is near. The tick reads
/// the cursor from where the last move put it in the *content*: the rundown
/// tree takes drags without entering `DraggingState`, so `doAutoScroll` never
/// moves that point along with the scroll, and the cursor seems to drift
/// away from the edge as the view scrolls. Once it is out of the margin
/// nothing scrolls, and a tick that changes nothing stops the timer. So in
/// the C++ client a cursor held still at the very edge scrolls about 21 px
/// and stops, and the next move of the mouse scrolls again. A cursor that
/// keeps moving faster than every 50 ms does not scroll at all.
///
/// Leaving the view and dropping stop it (`dragLeaveEvent`, `dropEvent`). A
/// move out of the margin does not: the next tick finds nothing to do and
/// stops.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoScroll {
    /// `draggedPosition`: the last move's position plus the offset then.
    dragged: (i32, i32),
    /// `autoScrollCount`.
    count: i32,
    /// When the timer fires next (ms, the caller's clock), if it runs.
    next_tick: Option<u64>,
}

impl AutoScroll {
    /// A view nothing is dragged over.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the timer runs.
    pub fn running(&self) -> bool {
        self.next_tick.is_some()
    }

    /// When the timer fires next, if it runs.
    pub fn next_tick(&self) -> Option<u64> {
        self.next_tick
    }

    /// A drag move (or the move that follows a drag enter) at `pos` in the
    /// viewport at `now_ms` (`QAbstractItemView::dragMoveEvent`).
    pub fn drag_move(&mut self, now_ms: u64, pos: (i32, i32), view: &ScrollView) {
        let (ox, oy) = view.offset();
        self.dragged = (pos.0 + ox, pos.1 + oy);
        if view.in_margin(pos) {
            self.count = 0;
            self.next_tick = Some(now_ms + AUTO_SCROLL_INTERVAL_MS);
        }
    }

    /// The drag left the view or was dropped on it (`stopAutoScroll`).
    pub fn stop(&mut self) {
        self.next_tick = None;
        self.count = 0;
    }

    /// One tick of the timer (`QAbstractItemView::doAutoScroll`): scrolls
    /// `view` and says whether anything moved. A tick that moves nothing
    /// stops the timer.
    pub fn tick(&mut self, view: &mut ScrollView) -> bool {
        if self.count < view.vertical.page_step.max(view.horizontal.page_step) {
            self.count += 1;
        }
        let (ox, oy) = view.offset();
        let (x, y) = (self.dragged.0 - ox, self.dragged.1 - oy);
        let (right, bottom) = (view.width - 1, view.height - 1);
        let before = (view.vertical.value, view.horizontal.value);
        if y < AUTO_SCROLL_MARGIN {
            view.vertical.set(before.0 - self.count);
        } else if bottom - y < AUTO_SCROLL_MARGIN {
            view.vertical.set(before.0 + self.count);
        }
        if x < AUTO_SCROLL_MARGIN {
            view.horizontal.set(before.1 - self.count);
        } else if right - x < AUTO_SCROLL_MARGIN {
            view.horizontal.set(before.1 + self.count);
        }
        let moved = before != (view.vertical.value, view.horizontal.value);
        if !moved {
            self.stop();
        }
        moved
    }

    /// Fires every tick due by `now_ms` and says whether the view scrolled.
    /// Ticks come every 50 ms from the last (re)start, as a `QBasicTimer`'s.
    pub fn advance(&mut self, now_ms: u64, view: &mut ScrollView) -> bool {
        let mut moved = false;
        while let Some(due) = self.next_tick.filter(|due| *due <= now_ms) {
            moved |= self.tick(view);
            if let Some(next) = self.next_tick.as_mut() {
                *next = due + AUTO_SCROLL_INTERVAL_MS;
            }
        }
        moved
    }
}

#[cfg(feature = "egui")]
pub use ui::*;

#[cfg(feature = "egui")]
mod ui {
    use super::*;
    use egui::{Context, Id, LayerId, Order, Pos2, Response, Vec2};

    /// Whether the press on `response` became a drag this frame, by Qt's rule
    /// ([`drag_distance_reached`]) rather than egui's (6 px, or 0.8 s held
    /// still). True on one frame per press.
    pub fn drag_started(response: &Response) -> bool {
        started(response, drag_distance_reached)
    }

    /// [`drag_started`] with `QTabBar`'s "more than" test
    /// ([`tab_drag_distance_reached`]).
    pub fn tab_drag_started(response: &Response) -> bool {
        started(response, tab_drag_distance_reached)
    }

    fn started(response: &Response, reached: fn((f32, f32), (f32, f32)) -> bool) -> bool {
        let key = response.id.with("caspar-qt-drag-started");
        let ctx = &response.ctx;
        if !response.is_pointer_button_down_on() || !ctx.input(|i| i.pointer.primary_down()) {
            ctx.data_mut(|d| d.remove::<bool>(key));
            return false;
        }
        if ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or(false) {
            return false;
        }
        let (Some(from), Some(to)) =
            ctx.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()))
        else {
            return false;
        };
        if !reached((from.x, from.y), (to.x, to.y)) {
            return false;
        }
        ctx.data_mut(|d| d.insert_temp(key, true));
        true
    }

    /// Esc ends a drag whatever modifiers are held, as Qt's does. egui ends
    /// one on a bare Esc only; the shell calls this at the start of each
    /// frame, before anything reads keys.
    pub fn cancel_on_escape(ctx: &Context) {
        if !egui::DragAndDrop::has_any_payload(ctx) {
            return;
        }
        let pressed = ctx.input_mut(|i| {
            let mut hit = false;
            i.events.retain(|e| {
                let esc = matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        ..
                    }
                );
                hit |= esc;
                !esc
            });
            hit
        });
        if pressed {
            egui::DragAndDrop::clear_payload(ctx);
        }
    }

    /// Where the shapes painted so far on a layer end; pass two of these to
    /// [`show_picture`] to carry what was painted between them.
    pub fn mark(ctx: &Context, layer: LayerId) -> usize {
        ctx.graphics(|g| g.get(layer).map_or(0, |list| list.next_idx().0))
    }

    /// Moves what `layer` painted between `from` and `to` by `delta` and
    /// clips it to `clip` (a tab drawn off its place, within its bar). With
    /// `raise` it is also put above everything painted so far on the layer,
    /// as `QTabBar`'s moving tab is a widget above the bar.
    pub fn shift_painted(
        ctx: &Context,
        layer: LayerId,
        (from, to): (usize, usize),
        delta: Vec2,
        clip: egui::Rect,
        raise: bool,
    ) {
        let moved: Vec<egui::epaint::ClippedShape> = ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            let mut moved = Vec::new();
            for i in from..to {
                list.mutate_shape(egui::layers::ShapeIdx(i), |c| {
                    c.shape.translate(delta);
                    c.clip_rect = c.clip_rect.intersect(clip);
                    if raise {
                        moved.push(c.clone());
                        c.shape = egui::Shape::Noop;
                    }
                });
            }
            moved
        });
        if raise {
            ctx.graphics_mut(|g| {
                let list = g.entry(layer);
                for c in moved {
                    list.add(c.clip_rect, c.shape);
                }
            });
        }
    }

    /// An item of a `QListWidget`-style list that drags `payload` the way
    /// `QAbstractItemView::startDrag` does: the drag starts at Qt's 10 px,
    /// the item stays in its list, and a picture of it drawn selected
    /// (`renderToPixmap` with `State_Selected`) follows the cursor at the
    /// offset it was grabbed (`setHotSpot(pressedPosition - rect.topLeft())`).
    pub fn list_drag_source<P: std::any::Any + Send + Sync>(
        ui: &mut egui::Ui,
        id: Id,
        payload: impl FnOnce() -> P,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) -> Response {
        let layer = ui.layer_id();
        let from = mark(ui.ctx(), layer);
        let inner = ui.scope(add_contents);
        let to = mark(ui.ctx(), layer);
        let rect = inner.response.rect;
        let response = ui.interact(rect, id, egui::Sense::drag()) | inner.response;
        let ctx = ui.ctx().clone();
        let source = Id::unique("caspar-list-drag-source");
        if drag_started(&response) {
            egui::DragAndDrop::set_payload(&ctx, payload());
            let grab = ctx
                .input(|i| i.pointer.press_origin())
                .map_or(Vec2::ZERO, |o| o - rect.min);
            ctx.data_mut(|d| d.insert_temp(source, (id, grab)));
        }
        if !egui::DragAndDrop::has_any_payload(&ctx) {
            ctx.data_mut(|d| d.remove::<(Id, Vec2)>(source));
        } else if let Some((_, grab)) = ctx
            .data(|d| d.get_temp::<(Id, Vec2)>(source))
            .filter(|(s, _)| *s == id)
        {
            if let Some(pointer) = ctx.pointer_latest_pos() {
                let picture = id.with("picture");
                let top_left = pointer - grab;
                ctx.layer_painter(LayerId::new(Order::Tooltip, picture))
                    .rect_filled(
                        egui::Rect::from_min_size(top_left, rect.size()),
                        0.0,
                        ui.visuals().selection.bg_fill,
                    );
                show_picture(&ctx, picture, layer, (from, to), rect.min, pointer, grab);
            }
        }
        response
    }

    /// What a `QDrag` with a pixmap shows: a copy of what `layer` painted
    /// between `from` and `to` (see [`mark`]), drawn above everything with its
    /// top left at `pointer - hot_spot`. `source_top_left` is where that top
    /// left was painted. The copy is not clipped to the list it came from, as
    /// `QWidget::grab` is not.
    pub fn show_picture(
        ctx: &Context,
        id: Id,
        layer: LayerId,
        (from, to): (usize, usize),
        source_top_left: Pos2,
        pointer: Pos2,
        hot_spot: Vec2,
    ) {
        let shapes: Vec<egui::Shape> = ctx.graphics(|g| {
            g.get(layer).map_or_else(Vec::new, |list| {
                list.all_entries()
                    .skip(from)
                    .take(to.saturating_sub(from))
                    .map(|c| c.shape.clone())
                    .collect()
            })
        });
        let delta = (pointer - hot_spot) - source_top_left;
        let painter = ctx
            .layer_painter(LayerId::new(Order::Tooltip, id))
            .with_clip_rect(ctx.content_rect());
        for mut shape in shapes {
            shape.translate(delta);
            painter.add(shape);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_starts_at_a_manhattan_distance_of_ten() {
        assert!(!drag_distance_reached((0.0, 0.0), (9.0, 0.0)));
        assert!(drag_distance_reached((0.0, 0.0), (10.0, 0.0)));
        // 5 + 5: euclidean 7.1, which egui would already call a drag at 6.
        assert!(drag_distance_reached((0.0, 0.0), (5.0, 5.0)));
        assert!(!drag_distance_reached((0.0, 0.0), (4.4, 4.4)));
        assert!(!tab_drag_distance_reached((0.0, 0.0), (10.0, 0.0)));
        assert!(tab_drag_distance_reached((0.0, 0.0), (6.0, 5.0)));
    }

    #[test]
    fn ticks_come_every_fifty_ms_from_the_last_move() {
        let mut view = ScrollView {
            width: 386,
            height: 300,
            vertical: ScrollBar {
                value: 0,
                max: 2700,
                page_step: 300,
            },
            horizontal: ScrollBar {
                value: 0,
                max: 0,
                page_step: 386,
            },
        };
        let mut auto = AutoScroll::new();
        auto.drag_move(1000, (200, 299), &view);
        assert!(!auto.advance(1049, &mut view));
        assert!(auto.advance(1050, &mut view));
        assert_eq!(view.vertical.value, 1);
        assert!(auto.advance(1120, &mut view));
        assert_eq!(view.vertical.value, 3);
        assert_eq!(auto.next_tick(), Some(1150));
        // A move restarts the timer and the step.
        auto.drag_move(1140, (200, 299), &view);
        assert!(!auto.advance(1150, &mut view));
        assert!(auto.advance(1190, &mut view));
        assert_eq!(view.vertical.value, 4);
    }

    #[cfg(feature = "egui")]
    #[test]
    fn esc_with_any_modifier_ends_a_drag_and_is_not_seen_after() {
        let ctx = egui::Context::default();
        for modifiers in [
            egui::Modifiers::CTRL,
            egui::Modifiers::SHIFT,
            egui::Modifiers::NONE,
        ] {
            egui::DragAndDrop::set_payload(&ctx, 7_u32);
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            };
            let mut seen = true;
            let mut out = ctx.run_ui(input, |ui| {
                cancel_on_escape(ui.ctx());
                seen = ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
            out.textures_delta.clear();
            assert!(!egui::DragAndDrop::has_any_payload(&ctx), "{modifiers:?}");
            assert!(!seen, "{modifiers:?}");
        }
    }

    #[cfg(feature = "egui")]
    #[test]
    fn a_picture_is_what_was_painted_moved_to_the_hot_spot() {
        let ctx = egui::Context::default();
        let mut copied = Vec::new();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let layer = ui.layer_id();
            let from = mark(ui.ctx(), layer);
            let rect = egui::Rect::from_min_size(egui::pos2(40.0, 50.0), egui::vec2(100.0, 30.0));
            ui.painter().rect_filled(rect, 0.0, egui::Color32::RED);
            let to = mark(ui.ctx(), layer);
            show_picture(
                ui.ctx(),
                egui::Id::unique("picture"),
                layer,
                (from, to),
                rect.min,
                egui::pos2(300.0, 200.0),
                egui::Vec2::from(DEFAULT_HOT_SPOT),
            );
            let tooltip = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("picture"));
            copied = ui.ctx().graphics(|g| {
                g.get(tooltip)
                    .map(|l| {
                        l.all_entries()
                            .map(|c| c.shape.visual_bounding_rect())
                            .collect()
                    })
                    .unwrap_or_default()
            });
        });
        out.textures_delta.clear();
        // Qt's default hot spot (-10, -10): top left 10 px right of and
        // below the cursor.
        assert_eq!(
            copied,
            [egui::Rect::from_min_size(
                egui::pos2(310.0, 210.0),
                egui::vec2(100.0, 30.0)
            )]
        );
    }
}

/// `QTabBar::setMovable(true)`: a tab dragged along its bar slides with the
/// cursor and changes places live, and the tab it passes slides into the
/// gap over 250 ms (`QTabBarPrivate::slide`, `ANIMATION_DURATION`). Let go,
/// the tab slides home over up to 250 ms, shorter the less it was off
/// (`mouseReleaseEvent`). Ported from qtbase 6.4.2 `qtabbar.cpp` for a
/// horizontal, left-to-right bar.
///
/// Tabs are named by a key that survives reordering (`K`), and their places
/// come in each frame as laid out (left and right edge, in order), so the
/// owner applies each move before the next frame.
#[derive(Debug, Clone, PartialEq)]
pub struct TabSlide<K> {
    pressed: Option<Pressed<K>>,
    anims: Vec<(K, TabAnim)>,
}

#[derive(Debug, Clone, PartialEq)]
struct Pressed<K> {
    key: K,
    start: (f32, f32),
    in_progress: bool,
    /// From the tab's place in the layout after the moves made so far.
    offset: f32,
    /// From its place in the layout `drag` was last given (where the owner
    /// drew it that frame).
    drawn: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TabAnim {
    from: f32,
    start_ms: u64,
    duration_ms: u64,
}

/// `ANIMATION_DURATION` in `qtabbar_p.h`.
pub const TAB_ANIMATION_MS: u64 = 250;

impl<K> Default for TabSlide<K> {
    fn default() -> Self {
        Self {
            pressed: None,
            anims: Vec::new(),
        }
    }
}

impl<K: Copy + PartialEq> TabSlide<K> {
    /// A new bar.
    pub fn new() -> Self {
        Self::default()
    }

    /// The left button went down on tab `key` at `pos` (`mousePressEvent`).
    pub fn press(&mut self, key: K, pos: (f32, f32)) {
        self.pressed = Some(Pressed {
            key,
            start: pos,
            in_progress: false,
            offset: 0.0,
            drawn: 0.0,
        });
    }

    /// The tab being slid by the cursor now, drawn above the others
    /// (`QMovableTabWidget`).
    pub fn sliding(&self) -> Option<K> {
        self.pressed
            .as_ref()
            .filter(|p| p.in_progress)
            .map(|p| p.key)
    }

    /// The tab pressed, slid or not.
    pub fn pressed(&self) -> Option<K> {
        self.pressed.as_ref().map(|p| p.key)
    }

    /// The cursor moved to `pos` with the button held (`mouseMoveEvent`).
    /// `tabs` are the tabs as laid out now: key, left, right. Returns the
    /// moves to make (`from`, `to`), in order: each is `QTabBar::moveTab`.
    pub fn drag(
        &mut self,
        pos: (f32, f32),
        tabs: &[(K, f32, f32)],
        now_ms: u64,
    ) -> Vec<(usize, usize)> {
        let mut moves = Vec::new();
        let Some(pressed) = self.pressed.as_mut() else {
            return moves;
        };
        let Some(mut p) = tabs.iter().position(|t| t.0 == pressed.key) else {
            self.pressed = None;
            return moves;
        };
        if !pressed.in_progress && tab_drag_distance_reached(pressed.start, pos) {
            pressed.in_progress = true;
        }
        if !pressed.in_progress {
            return moves;
        }
        let distance = (pos.0 - pressed.start.0).round();
        pressed.offset = distance;
        pressed.drawn = distance;
        // Where the tabs are as the moves go (the owner's layout lags a frame).
        let mut rects = contiguous(tabs);
        let gap = |r: &[(K, f32, f32)], i: usize| {
            if i + 1 < r.len() {
                r[i + 1].1 - r[i].2
            } else {
                0.0
            }
        };
        let (left, right) = (rects[p].1 + distance, rects[p].2 + distance);
        // `tabAt` on the leading edge (QRect's right is inclusive).
        let edge = if distance < 0.0 { left } else { right - 1.0 };
        let Some(over) = rects.iter().position(|t| edge >= t.1 && edge < t.2) else {
            return moves;
        };
        if over == p {
            return moves;
        }
        let step: isize = if distance < 0.0 { -1 } else { 1 };
        let needs_to_be_over = |r: &[(K, f32, f32)]| ((r[over].2 - r[over].1) as i32 / 2) as f32;
        let mut i = p as isize;
        while (step > 0 && i < over as isize) || (step < 0 && i > over as isize) {
            if distance.abs() > needs_to_be_over(&rects) {
                let from = (i + step) as usize;
                if from >= rects.len() || p == from {
                    break;
                }
                // `slide(from, pressed)`: the neighbour takes the pressed
                // tab's place and slides there from where it was.
                let (a, b) = if from < p { (from, p) } else { (p, from) };
                let g = gap(&rects, a);
                let (wa, wb) = (rects[a].2 - rects[a].1, rects[b].2 - rects[b].1);
                let a_left = rects[a].1;
                let neighbour = rects[from].0;
                let neighbour_was = rects[from].1;
                // Swap the two in the local layout.
                rects.swap(a, b);
                rects[a].1 = a_left;
                rects[a].2 = a_left + wb;
                rects[b].1 = a_left + wb + g;
                rects[b].2 = rects[b].1 + wa;
                let neighbour_now = rects[p].1;
                // dragStartPosition follows the pressed tab's new place.
                let pressed_left_before = if from < p { a_left + wa + g } else { a_left };
                let pressed_left_after = rects[from].1;
                pressed.start.0 += pressed_left_after - pressed_left_before;
                // `QTabBar::moveTab` shifts `dragOffset` with
                // `dragStartPosition`: a release next frame slides home from
                // where the tab is drawn.
                pressed.offset -= pressed_left_after - pressed_left_before;
                let length = neighbour_now - neighbour_was;
                let current = self
                    .anims
                    .iter()
                    .find(|(k, _)| *k == neighbour)
                    .map(|(_, a)| a.value(now_ms))
                    .unwrap_or(0.0);
                self.anims.retain(|(k, _)| *k != neighbour);
                self.anims.push((
                    neighbour,
                    TabAnim {
                        from: current - length,
                        start_ms: now_ms,
                        duration_ms: TAB_ANIMATION_MS,
                    },
                ));
                moves.push((p, from));
                p = from;
            }
            i += step;
        }
        moves
    }

    /// How far the sliding tab is from the place it had in the layout
    /// [`TabSlide::drag`] was last given: where to draw it in a frame whose
    /// shapes are still in that order (the moves are applied after it).
    pub fn drawn_offset(&self) -> Option<f32> {
        self.pressed
            .as_ref()
            .filter(|p| p.in_progress)
            .map(|p| p.drawn)
    }

    /// Forget the press without sliding home (the tab bar went away).
    pub fn forget(&mut self) {
        self.pressed = None;
    }

    /// The button came up, or the drag left the bar for another pane
    /// (`mouseReleaseEvent`): a slid tab goes home over
    /// `min(250, |offset| * 250 / width)` ms.
    pub fn release(&mut self, tabs: &[(K, f32, f32)], now_ms: u64) {
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        if !pressed.in_progress {
            return;
        }
        let Some(tab) = tabs.iter().find(|t| t.0 == pressed.key) else {
            return;
        };
        let width = ((tab.2 - tab.1) as i64).max(1);
        let duration = (TAB_ANIMATION_MS as i64)
            .min((pressed.offset.abs() as i64 * TAB_ANIMATION_MS as i64) / width);
        self.anims.retain(|(k, _)| *k != pressed.key);
        if duration > 0 {
            self.anims.push((
                pressed.key,
                TabAnim {
                    from: pressed.offset,
                    start_ms: now_ms,
                    duration_ms: duration as u64,
                },
            ));
        }
    }

    /// How far tab `key` is drawn from its place at `now_ms`.
    pub fn offset(&self, key: K, now_ms: u64) -> f32 {
        if let Some(p) = self
            .pressed
            .as_ref()
            .filter(|p| p.in_progress && p.key == key)
        {
            return p.offset;
        }
        self.anims
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(0.0, |(_, a)| a.value(now_ms))
    }

    /// Whether anything still moves at `now_ms` (to ask for frames).
    pub fn animating(&mut self, now_ms: u64) -> bool {
        self.anims
            .retain(|(_, a)| now_ms < a.start_ms + a.duration_ms);
        !self.anims.is_empty() || self.sliding().is_some()
    }
}

/// Qt's tabs touch: each tab's slot runs to where the next one starts, so a
/// gap between drawn tabs counts as the tab before it.
fn contiguous<K: Copy>(tabs: &[(K, f32, f32)]) -> Vec<(K, f32, f32)> {
    let mut out = tabs.to_vec();
    for i in 0..out.len().saturating_sub(1) {
        out[i].2 = out[i + 1].1;
    }
    out
}

impl TabAnim {
    /// `QVariantAnimation` from `from` to 0, linear (its default curve).
    fn value(&self, now_ms: u64) -> f32 {
        if self.duration_ms == 0 {
            return 0.0;
        }
        let t = (now_ms.saturating_sub(self.start_ms) as f32 / self.duration_ms as f32).min(1.0);
        (self.from * (1.0 - t)).round()
    }
}

#[cfg(all(test, feature = "egui"))]
mod list_drag_tests {
    use super::*;

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, time: f64) -> Vec<egui::Rect> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 300.0),
            )),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut shapes = Vec::new();
        let mut out = ctx.run_ui(input, |ui| {
            ui.add_space(50.0);
            list_drag_source(
                ui,
                egui::Id::unique("item"),
                || 1_u8,
                |ui| {
                    ui.label("Library");
                },
            );
            let picture = egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("item").with("picture"),
            );
            shapes = ui.ctx().graphics(|g| {
                g.get(picture)
                    .map(|l| {
                        l.all_entries()
                            .map(|c| c.shape.visual_bounding_rect())
                            .collect()
                    })
                    .unwrap_or_default()
            });
        });
        out.textures_delta.clear();
        shapes
    }

    #[test]
    fn the_item_stays_and_its_picture_keeps_the_grab_offset() {
        let ctx = egui::Context::default();
        frame(&ctx, Vec::new(), 0.0);
        let at = egui::pos2(20.0, 58.0);
        let press = egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, vec![egui::Event::PointerMoved(at), press], 0.1);
        assert!(!egui::DragAndDrop::has_any_payload(&ctx));
        let to = at + egui::vec2(100.0, 40.0);
        frame(&ctx, vec![egui::Event::PointerMoved(to)], 0.2);
        assert!(egui::DragAndDrop::has_any_payload(&ctx));
        let picture = frame(&ctx, Vec::new(), 0.3);
        // The selected background first: where the item was, moved with
        // the cursor.
        let background = picture[0];
        assert_eq!(background.min.x, 100.0);
        assert!(background.contains(to));
        assert!(picture.len() > 1, "the label is copied too");
    }
}

#[cfg(test)]
mod tab_slide_tests {
    use super::*;

    // Three tabs 100, 60 and 80 wide, 2 px apart.
    fn bar(order: [u8; 3]) -> Vec<(u8, f32, f32)> {
        let width = |k: u8| match k {
            0 => 100.0,
            1 => 60.0,
            _ => 80.0,
        };
        let mut x = 0.0;
        order
            .iter()
            .map(|&k| {
                let t = (k, x, x + width(k));
                x += width(k) + 2.0;
                t
            })
            .collect()
    }

    #[test]
    fn a_tab_starts_sliding_past_ten_pixels_and_follows_the_cursor() {
        let mut slide = TabSlide::new();
        let tabs = bar([0, 1, 2]);
        slide.press(0, (50.0, 10.0));
        assert!(slide.drag((60.0, 10.0), &tabs, 0).is_empty());
        assert_eq!(slide.sliding(), None);
        assert!(slide.drag((61.0, 10.0), &tabs, 0).is_empty());
        assert_eq!(slide.sliding(), Some(0));
        assert_eq!(slide.offset(0, 0), 11.0);
    }

    #[test]
    fn it_changes_places_past_half_the_neighbour_and_the_neighbour_slides_over() {
        let mut slide = TabSlide::new();
        let tabs = bar([0, 1, 2]);
        slide.press(0, (50.0, 10.0));
        // Moving right, it changes places once it is more than half the
        // next tab's slot (62 / 2 = 31) along.
        assert!(slide.drag((81.0, 10.0), &tabs, 0).is_empty());
        assert_eq!(slide.drag((82.0, 10.0), &tabs, 0), [(0, 1)]);
        // Laid out again: 1 at 0, 0 at 62. The neighbour starts where it was.
        let tabs = bar([1, 0, 2]);
        assert_eq!(slide.offset(1, 0), 102.0);
        assert_eq!(slide.offset(1, 125), 51.0);
        assert_eq!(slide.offset(1, 250), 0.0);
        // The pressed tab stays under the cursor: 32 - 62 = -30 off its new
        // place, and does not swap back.
        assert!(slide.drag((82.0, 10.0), &tabs, 0).is_empty());
        assert_eq!(slide.offset(0, 0), -30.0);
    }

    /// Let go in the frame after it changed places, it slides home from
    /// where it is drawn (32 px right of its old place, 30 px left of its
    /// new one), not from its old offset.
    #[test]
    fn let_go_right_after_a_swap_it_slides_home_from_where_it_is() {
        let mut slide = TabSlide::new();
        let tabs = bar([0, 1, 2]);
        slide.press(0, (50.0, 10.0));
        assert_eq!(slide.drag((82.0, 10.0), &tabs, 0), [(0, 1)]);
        assert_eq!(slide.drawn_offset(), Some(32.0));
        assert_eq!(slide.offset(0, 0), -30.0);
        slide.release(&bar([1, 0, 2]), 16);
        assert_eq!(slide.offset(0, 16), -30.0);
    }

    #[test]
    fn let_go_it_slides_home_shorter_the_closer_it_was() {
        let mut slide = TabSlide::new();
        let tabs = bar([0, 1, 2]);
        slide.press(2, (200.0, 10.0));
        slide.drag((180.0, 10.0), &tabs, 0);
        assert_eq!(slide.offset(2, 0), -20.0);
        slide.release(&tabs, 1000);
        // min(250, 20 * 250 / 80) = 62 ms.
        assert_eq!(slide.offset(2, 1000), -20.0);
        assert_eq!(slide.offset(2, 1031), -10.0);
        assert_eq!(slide.offset(2, 1062), 0.0);
        assert!(!slide.animating(1062));
    }
}
