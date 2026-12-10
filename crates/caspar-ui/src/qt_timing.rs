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
use eframe::egui::{self, emath::TSTransform, Context, Event, LayerId, Order};
use std::collections::HashSet;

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
}

/// Far enough to put a tooltip off every screen while Qt would not show it.
const AWAY: f32 = -1.0e6;

/// Gates egui's tooltips by Qt's tooltip timers; one per window.
#[derive(Debug)]
pub struct QtTiming {
    clock: TooltipClock,
    focused: Option<egui::Id>,
    hidden: HashSet<LayerId>,
}

impl Default for QtTiming {
    fn default() -> Self {
        Self {
            clock: TooltipClock::new(),
            focused: None,
            hidden: HashSet::new(),
        }
    }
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
                    Event::PointerMoved(_) | Event::MouseMoved(_) => {
                        input.moved |= !i.pointer.any_down();
                    }
                    Event::PointerButton { .. } => input.button = true,
                    Event::MouseWheel { .. } => input.wheel = true,
                    Event::Key { .. } => input.key = true,
                    Event::WindowFocused(_) => input.focus = true,
                    _ => {}
                }
            }
            (i.time * 1000.0, input, i.pointer.any_down())
        });
        // A drag's payload is drawn on a tooltip layer too: leave it be.
        if held {
            input.moved = false;
        }
        let tips: Vec<LayerId> = ctx.memory(|m| {
            m.layer_ids()
                .filter(|l| l.order == Order::Tooltip && m.areas().is_visible(l))
                .collect()
        });
        let wanted = tips.first().map(|l| l.id.value());
        self.clock.step(now, input, wanted);
        let show = held || self.clock.visible();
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
    use egui::{Pos2, RawInput};

    /// A window with one button that has a tooltip, run at 120 frames a
    /// second with [`apply_style`] and the gate.
    struct Window {
        ctx: Context,
        timing: QtTiming,
        time: f64,
        button: egui::Rect,
    }

    impl Window {
        fn new() -> Self {
            let ctx = Context::default();
            apply_style(&ctx, OsTiming::default());
            let mut w = Self {
                ctx,
                timing: QtTiming::default(),
                time: 0.0,
                button: egui::Rect::NOTHING,
            };
            w.frame(vec![]);
            w
        }

        /// One frame at 120 frames a second.
        fn frame(&mut self, events: Vec<Event>) {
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
            let mut timing = std::mem::take(&mut self.timing);
            let mut out = self.ctx.run_ui(input, |ui| {
                button = ui
                    .button("Refresh")
                    .on_hover_text("Refresh the library")
                    .rect;
                ui.add_space(40.0);
                let _ = ui.button("Other").on_hover_text("Another tip");
                timing.end_pass(ui.ctx());
            });
            out.textures_delta.clear();
            self.timing = timing;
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
        w.frame(vec![Event::PointerMoved(at)]);
        assert!(
            !w.tooltip_on_screen(),
            "egui shows it at once, the gate hides it"
        );
        let waited = w.wait_for_tip(2.0).expect("a tooltip");
        assert!((0.69..0.72).contains(&waited), "after {waited} s");
    }

    // difference: ui/tooltip-expiry-10-s-every-length
    #[test]
    fn a_tip_expires_after_10_s_at_rest() {
        let mut w = Window::new();
        w.frame(vec![Event::PointerMoved(w.button.center())]);
        w.wait_for_tip(2.0).expect("a tooltip");
        let mut up = 0.0;
        while w.tooltip_on_screen() && up < 12.0 {
            w.frame(vec![]);
            up += 1.0 / 120.0;
        }
        assert!((9.95..10.05).contains(&up), "up {up} s");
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
        assert_eq!(caspar_common::menu::submenu_popup_delay(&ctx), 0.225);
    }
}
