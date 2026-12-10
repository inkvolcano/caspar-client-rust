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
