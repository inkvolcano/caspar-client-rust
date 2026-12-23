//! The C++ client's visible timing in the window (work item 388): tooltips,
//! fades, scrolling into view, held clicks, the text cursor and submenus.
//!
//! Qt shows these with the platform's timing and no animation (Fusion on
//! Linux has no UI effects; `QAbstractItemView::scrollTo` jumps); egui has
//! its own: tooltips after 0.5 s with a 0.2 s grace and no expiry, 0.2 s
//! fades on every popup, menu and window, animated `scroll_to_rect`, presses
//! over 0.8 s that are no longer clicks, and submenus that open on the first
//! hovered frame. [`apply_style`] turns egui's off and Qt's on;
//! [`QtTiming::end_pass`] gates egui's tooltips by Qt's tooltip timers
//! ([`caspar_common::qt_timing::TooltipClock`]). The submenu delay is
//! `caspar_common::menu::menu_button`. docs/parity/visible-timing.md has the
//! video measurements of both clients.

use caspar_common::qt_timing::{self, TooltipClock, TooltipInput};
use eframe::egui::{self, emath::TSTransform, Context, LayerId, Order};
use std::collections::{HashMap, HashSet};

/// What the OS says, read once at start: Windows' caret blink and menu show
/// delay (both `None` elsewhere, and on Windows if the call fails).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OsTiming {
    /// `GetCaretBlinkTime()`.
    pub caret_blink_ms: Option<u32>,
    /// `SystemParametersInfo(SPI_GETMENUSHOWDELAY)`.
    pub menu_show_delay_ms: Option<u32>,
}

impl OsTiming {
    /// Reads this OS's settings.
    pub fn read() -> Self {
        os::read()
    }

    /// One whole blink period of a text cursor, as Qt has it here.
    pub fn cursor_flash_ms(&self) -> u32 {
        qt_timing::cursor_flash_ms(self.caret_blink_ms)
    }

    /// `SH_Menu_SubMenuPopupDelay` of this OS's Qt style.
    pub fn submenu_popup_delay_ms(&self) -> u32 {
        qt_timing::submenu_popup_delay_ms(self.menu_show_delay_ms)
    }
}

/// Puts Qt's timing into `ctx`'s styles and input options. Called with the
/// theme (`theme::apply`), after the visuals are set.
pub fn apply_style(ctx: &Context, os: OsTiming) {
    let flash = os.cursor_flash_ms();
    ctx.all_styles_mut(|style| {
        // No fades or slides: menus, popups, combo lists, tooltips, windows
        // and collapsing sections appear and go at once, as with Fusion
        // (QPlatformTheme::UiEffects 0, SH_Widget_Animate off for views).
        style.animation_time = 0.0;
        // QAbstractItemView::scrollTo / QScrollArea::ensureVisible jump.
        style.scroll_animation = egui::style::ScrollAnimation::none();
        // TooltipClock decides; egui shows at once and is hidden until then.
        style.interaction.tooltip_delay = 0.0;
        style.interaction.tooltip_grace_time = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
        let cursor = &mut style.visuals.text_cursor;
        cursor.blink = flash > 0;
        cursor.on_duration = flash as f32 / 2000.0;
        cursor.off_duration = flash as f32 / 2000.0;
    });
    ctx.options_mut(|o| {
        // A press held any time is still a click when released on the
        // widget, and a still press never turns into a drag (Qt starts drags
        // on distance only).
        o.input_options.max_click_duration = f64::INFINITY;
    });
    caspar_common::menu::set_submenu_popup_delay(ctx, os.submenu_popup_delay_ms());
    // The gate runs at the end of every pass of every window, dialogs drawn
    // as their own OS windows included (added once; later calls are no-ops).
    ctx.add_plugin(QtTimingPlugin::default());
}

/// Runs a [`QtTiming`] at the end of each pass of each viewport: egui keeps
/// areas per viewport, so each window needs its own gate.
#[derive(Default)]
struct QtTimingPlugin {
    windows: HashMap<egui::ViewportId, QtTiming>,
}

impl egui::Plugin for QtTimingPlugin {
    fn debug_name(&self) -> &'static str {
        "caspar_ui::qt_timing"
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx();
        self.windows
            .entry(ctx.viewport_id())
            .or_default()
            .end_pass(ctx);
    }
}

/// Marks the `Order::Tooltip` area `id` as not a tooltip for this pass, so
/// the gate never moves it (the window's input blocker behind file dialogs).
pub fn not_a_tooltip(ctx: &Context, id: egui::Id) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<egui::Id>>(not_a_tooltip_id())
            .push(id)
    });
}

fn not_a_tooltip_id() -> egui::Id {
    egui::Id::unique("caspar_ui::qt_timing::not_a_tooltip")
}

/// Far enough to put a tooltip off every screen while Qt would not show it.
const AWAY: f32 = -1.0e6;

/// Gates egui's tooltips by Qt's tooltip timers; one per window.
/// [`apply_style`] installs one per viewport; [`Self::end_pass`] is public for
/// harnesses that drive a context without the style.
#[derive(Debug)]
pub struct QtTiming {
    clock: TooltipClock,
    focused: Option<egui::Id>,
    hidden: HashSet<LayerId>,
    /// What the shown tip painted last pass, drawn again while it lingers
    /// after the pointer left (`QTipLabel::hideTip`'s 300 ms).
    last_tip: Vec<egui::epaint::ClippedShape>,
}

impl Default for QtTiming {
    fn default() -> Self {
        Self {
            clock: TooltipClock::new(),
            focused: None,
            hidden: HashSet::new(),
            last_tip: Vec::new(),
        }
    }
}

/// The layer a lingering tip is drawn on.
fn linger_layer() -> LayerId {
    LayerId::new(
        Order::Tooltip,
        egui::Id::unique("caspar_ui::qt_timing::linger"),
    )
}

impl QtTiming {
    /// Call at the end of each pass, after everything is drawn: decides
    /// whether this pass's tooltip shows, and asks for a frame when the
    /// answer next changes.
    pub fn end_pass(&mut self, ctx: &Context) {
        let focused = ctx.memory(|m| m.focused());
        let focus_moved = std::mem::replace(&mut self.focused, focused) != focused;
        let (now, mut input, held) = ctx.input(|i| {
            let mut input = TooltipInput {
                active: i.viewport().focused.unwrap_or(true),
                focus: focus_moved,
                ..TooltipInput::default()
            };
            for event in &i.events {
                match event {
                    egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_) => {
                        input.moved |= !i.pointer.any_down();
                    }
                    egui::Event::PointerButton { .. } => input.button = true,
                    egui::Event::MouseWheel { .. } => input.wheel = true,
                    egui::Event::Key { .. } => input.key = true,
                    egui::Event::WindowFocused(_) => input.focus = true,
                    _ => {}
                }
            }
            // A still press is a click and hides the tip like Qt; only a
            // real drag (whose payload may be on a tooltip layer) is let be.
            (i.time * 1000.0, input, i.pointer.is_decidedly_dragging())
        });
        if held {
            input.moved = false;
        }
        // Only egui's own tooltips: the app's own tooltip-order areas, such
        // as the input blocker behind a file dialog, say so with
        // [`not_a_tooltip`], and interactable areas are left too (moving
        // those would let clicks through; a tooltip with links in it is the
        // only egui tooltip that is interactable).
        let exempt: Vec<egui::Id> =
            ctx.data_mut(|d| d.remove_temp(not_a_tooltip_id()).unwrap_or_default());
        let tips: Vec<LayerId> = ctx
            .memory(|m| {
                m.layer_ids()
                    .filter(|l| l.order == Order::Tooltip && m.areas().is_visible(l))
                    .collect::<Vec<_>>()
            })
            .into_iter()
            .filter(|l| {
                !exempt.contains(&l.id)
                    && !egui::AreaState::load(ctx, l.id).is_some_and(|a| a.interactable)
                    // Drawn this pass (`is_visible` also counts last pass's,
                    // which would keep a left tip one frame too long).
                    && ctx.graphics(|g| g.get(*l).is_some_and(|p| !p.is_empty()))
            })
            .collect();
        // A layer that stopped being a tip (gone, or now exempt) goes back.
        self.hidden.retain(|layer| {
            let keep = tips.contains(layer);
            if !keep {
                ctx.set_transform_layer(*layer, TSTransform::IDENTITY);
            }
            keep
        });
        let wanted = tips.first().map(|l| l.id.value());
        // The expiry depends on the length of the text the C++ sets
        // (caspar_common::tool_tip records it for each tip it draws).
        self.clock.set_chars(
            tips.first()
                .and_then(|l| caspar_common::tool_tip::tip_chars(ctx, l.id))
                .unwrap_or(0),
        );
        self.clock.step(now, input, wanted);
        let show = held || self.clock.visible();
        // Tell caspar_common::tool_tip which tip shows, so it pins the tip
        // where the pointer was when it came.
        caspar_common::tool_tip::set_gate(
            ctx,
            if self.clock.visible() {
                tips.first().map(|l| l.id)
            } else {
                None
            },
        );
        if self.clock.visible() {
            if let Some(layer) = tips.first() {
                self.last_tip = ctx.graphics(|g| {
                    g.get(*layer)
                        .map(|list| list.all_entries().cloned().collect())
                        .unwrap_or_default()
                });
            }
        } else if self.clock.lingering() {
            // The tip the pointer left stays up 300 ms, as it was.
            let shapes = self.last_tip.clone();
            ctx.graphics_mut(|g| {
                let list = g.entry(linger_layer());
                for clipped in shapes {
                    list.add(clipped.clip_rect, clipped.shape);
                }
            });
        } else {
            self.last_tip.clear();
        }
        if show {
            for layer in self.hidden.drain() {
                ctx.set_transform_layer(layer, TSTransform::IDENTITY);
            }
        } else {
            for layer in tips {
                if self.hidden.insert(layer) {
                    ctx.set_transform_layer(
                        layer,
                        TSTransform::from_translation(egui::vec2(AWAY, AWAY)),
                    );
                }
            }
        }
        if let Some(at) = self.clock.next_change() {
            let wait = ((at - now) / 1000.0).max(0.0);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }
    }

    /// Whether Qt would show the tooltip egui has now.
    pub fn tooltip_visible(&self) -> bool {
        self.clock.visible()
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // user32 calls: see docs/unsafe.md
mod os {
    use super::OsTiming;
    use std::ffi::c_void;

    const SPI_GETMENUSHOWDELAY: u32 = 0x006A;

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, win_ini: u32) -> i32;
        fn GetCaretBlinkTime() -> u32;
    }

    pub fn read() -> OsTiming {
        let mut delay: u32 = 0;
        // SAFETY: SPI_GETMENUSHOWDELAY writes one DWORD to pvParam, which is
        // `delay`, alive for the call.
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETMENUSHOWDELAY, 0, (&mut delay as *mut u32).cast(), 0)
        };
        // SAFETY: no arguments; returns milliseconds, INFINITE, or 0 on error.
        let blink = unsafe { GetCaretBlinkTime() };
        OsTiming {
            caret_blink_ms: (blink != 0).then_some(blink),
            menu_show_delay_ms: (ok != 0).then_some(delay),
        }
    }
}

#[cfg(not(windows))]
mod os {
    pub fn read() -> super::OsTiming {
        super::OsTiming::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_common::tool_tip::QtToolTip;
    use egui::{Pos2, RawInput};

    /// A window with one button that has a tooltip, run at 120 frames a
    /// second with [`apply_style`] (which installs the gate), and optionally
    /// an interactable tooltip-order area over it, like the file-dialog
    /// blocker.
    struct Window {
        ctx: Context,
        time: f64,
        button: egui::Rect,
        blocker: bool,
        /// The first button's tooltip.
        tip: String,
        /// Whether last frame drew the first button's tip on screen with no
        /// egui tooltip up: the copy kept while it lingers.
        lingered: std::cell::Cell<bool>,
    }

    impl Window {
        fn new() -> Self {
            let ctx = Context::default();
            apply_style(&ctx, OsTiming::default());
            let mut w = Self {
                ctx,
                time: 0.0,
                button: egui::Rect::NOTHING,
                blocker: false,
                tip: "Refresh the library".to_string(),
                lingered: std::cell::Cell::new(false),
            };
            w.frame(vec![]);
            w
        }

        /// One frame at 120 frames a second.
        fn frame(&mut self, events: Vec<egui::Event>) {
            let input = RawInput {
                time: Some(self.time),
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                ..RawInput::default()
            };
            let mut button = egui::Rect::NOTHING;
            let blocker = self.blocker;
            let tip = self.tip.clone();
            let mut out = self.ctx.run_ui(input, |ui| {
                button = ui.button("Refresh").qt_tooltip(tip.as_str()).rect;
                ui.add_space(40.0);
                let _ = ui.button("Other").qt_tooltip("Another tip");
                if blocker {
                    not_a_tooltip(ui.ctx(), egui::Id::unique("blocker"));
                    egui::Area::new(egui::Id::unique("blocker"))
                        .order(Order::Tooltip)
                        .fixed_pos(Pos2::ZERO)
                        .show(ui.ctx(), |ui| {
                            let rect = ui.ctx().content_rect();
                            ui.allocate_rect(rect, egui::Sense::click_and_drag());
                        });
                }
            });
            out.textures_delta.clear();
            let drawn = out.shapes.iter().any(|c| match &c.shape {
                egui::Shape::Text(t) => t.galley.text() == self.tip && t.pos.x > -1.0e5,
                _ => false,
            });
            self.lingered.set(drawn && !self.tooltip_on_screen());
            self.button = button;
            self.time += 1.0 / 120.0;
        }

        /// Whether last frame drew a tooltip where it can be seen.
        fn tooltip_on_screen(&self) -> bool {
            let layers: Vec<LayerId> = self.ctx.memory(|m| {
                m.layer_ids()
                    .filter(|l| l.order == Order::Tooltip && m.areas().visible_last_frame(l))
                    .collect()
            });
            layers.into_iter().any(|l| {
                self.ctx
                    .layer_transform_to_global(l)
                    .is_none_or(|t| t.translation.x > -1.0e5)
            })
        }

        /// Runs frames until a tooltip is on screen; seconds waited.
        fn wait_for_tip(&mut self, limit: f64) -> Option<f64> {
            let start = self.time;
            while self.time - start < limit {
                self.frame(vec![]);
                if self.tooltip_on_screen() {
                    return Some(self.time - start);
                }
            }
            None
        }
    }

    #[test]
    fn tooltips_come_after_700_ms_at_rest_not_egui_s_500() {
        let mut w = Window::new();
        let at = w.button.center();
        w.frame(vec![egui::Event::PointerMoved(at)]);
        assert!(
            !w.tooltip_on_screen(),
            "egui shows it at once, the gate hides it"
        );
        let waited = w.wait_for_tip(2.0).expect("a tooltip");
        assert!((0.69..0.72).contains(&waited), "after {waited} s");
    }

    #[test]
    fn a_tip_expires_after_10_s_at_rest() {
        let mut w = Window::new();
        w.frame(vec![egui::Event::PointerMoved(w.button.center())]);
        w.wait_for_tip(2.0).expect("a tooltip");
        let mut up = 0.0;
        while w.tooltip_on_screen() && up < 12.0 {
            w.frame(vec![]);
            up += 1.0 / 120.0;
        }
        assert!((9.95..10.05).contains(&up), "up {up} s");
    }

    #[test]
    fn a_tip_comes_where_the_pointer_rested_not_where_it_paused() {
        // One timer: the gate's. The tip is drawn at the pointer of the pass
        // the gate shows it in, then stays.
        let mut w = Window::new();
        let b = w.button;
        w.frame(vec![egui::Event::PointerMoved(
            b.left_center() + egui::vec2(3.0, 0.0),
        )]);
        for _ in 0..12 {
            w.frame(vec![]);
        }
        let rest = b.center().round();
        w.frame(vec![egui::Event::PointerMoved(rest)]);
        let waited = w.wait_for_tip(2.0).expect("a tooltip");
        assert!((0.69..0.72).contains(&waited), "after {waited} s");
        let layer = w.ctx.memory(|m| {
            m.layer_ids()
                .find(|l| l.order == Order::Tooltip && m.areas().visible_last_frame(l))
        });
        let rect = egui::AreaState::load(&w.ctx, layer.expect("tip layer").id)
            .expect("tip area")
            .rect();
        assert_eq!(rect.min, rest + caspar_common::tool_tip::CURSOR_OFFSET);
        // Moving inside the widget keeps it there.
        w.frame(vec![egui::Event::PointerMoved(
            rest + egui::vec2(10.0, 0.0),
        )]);
        w.frame(vec![]);
        let again = egui::AreaState::load(&w.ctx, layer.unwrap().id)
            .unwrap()
            .rect();
        assert_eq!(again.min, rect.min);
    }

    #[test]
    fn a_long_tip_stays_up_its_qt_time() {
        // 150 characters: 10 s + 40 ms x 50 = 12 s.
        let mut w = Window::new();
        w.tip = "x".repeat(150);
        w.frame(vec![egui::Event::PointerMoved(w.button.center())]);
        w.wait_for_tip(2.0).expect("a tooltip");
        let mut up = 0.0;
        while w.tooltip_on_screen() && up < 14.0 {
            w.frame(vec![]);
            up += 1.0 / 120.0;
        }
        assert!((11.95..12.05).contains(&up), "up {up} s");
    }

    #[test]
    fn a_tip_lingers_300_ms_after_the_pointer_leaves() {
        let mut w = Window::new();
        w.frame(vec![egui::Event::PointerMoved(w.button.center())]);
        w.wait_for_tip(2.0).expect("a tooltip");
        w.frame(vec![]);
        // Off every widget.
        w.frame(vec![egui::Event::PointerMoved(Pos2::new(390.0, 290.0))]);
        let mut up = 0.0;
        while w.lingered.get() && up < 1.0 {
            w.frame(vec![]);
            up += 1.0 / 120.0;
        }
        assert!((0.28..0.31).contains(&up), "lingered {up} s");
        // A click hides it at once.
        w.frame(vec![egui::Event::PointerMoved(w.button.center())]);
        w.wait_for_tip(2.0).expect("a tooltip again");
        w.frame(vec![]);
        let away = Pos2::new(390.0, 290.0);
        w.frame(vec![egui::Event::PointerMoved(away)]);
        assert!(w.lingered.get());
        w.frame(vec![egui::Event::PointerButton {
            pos: away,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(!w.lingered.get());
    }

    // Qt: a press hides the tip and stops its timers (QTipLabel::eventFilter).
    #[test]
    fn a_still_press_shows_no_tip_and_hides_a_shown_one() {
        let mut w = Window::new();
        let at = w.button.center();
        w.frame(vec![egui::Event::PointerMoved(at)]);
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        w.frame(vec![press(true)]);
        for _ in 0..120 {
            w.frame(vec![]);
            assert!(!w.tooltip_on_screen(), "no tip while held");
        }
        w.frame(vec![press(false)]);
        // egui keeps a clicked widget's tip back until a move 0.1 s after
        // the click.
        for _ in 0..24 {
            w.frame(vec![]);
        }
        w.frame(vec![egui::Event::PointerMoved(at + egui::vec2(1.0, 0.0))]);
        w.wait_for_tip(2.0).expect("back after a move");
        w.frame(vec![press(true)]);
        assert!(!w.tooltip_on_screen(), "a press hides the shown tip");
    }

    #[test]
    fn an_interactable_tooltip_order_area_is_never_moved() {
        let mut w = Window::new();
        w.blocker = true;
        w.frame(vec![egui::Event::PointerMoved(w.button.center())]);
        for _ in 0..10 {
            w.frame(vec![]);
        }
        let layer = LayerId::new(Order::Tooltip, egui::Id::unique("blocker"));
        let moved = w
            .ctx
            .layer_transform_to_global(layer)
            .is_some_and(|t| t.translation.x < -1.0e5);
        assert!(!moved, "the blocker stays over the window");
        assert_eq!(
            w.ctx.layer_id_at(w.button.center()),
            Some(layer),
            "clicks still land on the blocker"
        );
    }

    #[test]
    fn the_style_has_no_animations_and_qt_s_cursor_blink() {
        let ctx = Context::default();
        apply_style(&ctx, OsTiming::default());
        let style = ctx.global_style();
        assert_eq!(style.animation_time, 0.0);
        assert_eq!(style.scroll_animation, egui::style::ScrollAnimation::none());
        assert_eq!(style.visuals.text_cursor.on_duration, 0.5);
        assert_eq!(style.visuals.text_cursor.off_duration, 0.5);
        assert!(ctx.options(|o| o.input_options.max_click_duration.is_infinite()));
        let delay = if cfg!(windows) {
            0.4 // QWindowsStyle's own, with nothing read
        } else if cfg!(target_os = "macos") {
            0.1
        } else {
            0.225
        };
        assert_eq!(caspar_common::menu::submenu_popup_delay(&ctx), delay);
    }
}
