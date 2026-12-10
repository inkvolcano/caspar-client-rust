//! The Qt tooltip rules, driven frame by frame with a fake clock.

use super::*;
use egui::{Event, Pos2, RawInput, Rect};

/// One window with an enabled and a disabled button, each with a tooltip.
struct Window {
    ctx: Context,
    time: f64,
    ids: Vec<Id>,
    rects: Vec<Rect>,
    long: bool,
}

impl Window {
    fn new() -> Window {
        let ctx = Context::default();
        install(&ctx, 12.0);
        let mut w = Window {
            ctx,
            time: 0.0,
            ids: Vec::new(),
            rects: Vec::new(),
            long: false,
        };
        w.frame(Vec::new());
        w
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            time: Some(self.time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            events,
            ..RawInput::default()
        };
        let mut ids = Vec::new();
        let mut rects = Vec::new();
        // About 600 px at the tooltip font, whichever font is installed:
        // past egui's 500 px wrap, inside the 800 px window.
        let word = self.ctx.fonts_mut(|f| {
            f.layout_no_wrap(
                "word ".to_string(),
                egui::FontId::proportional(12.0),
                Color32::BLACK,
            )
            .size()
            .x
        });
        let long = "word ".repeat((600.0 / word.max(1.0)).ceil() as usize);
        let first = if self.long {
            long.as_str()
        } else {
            "enabled tip"
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            for (enabled, tip) in [(true, first), (false, "disabled tip")] {
                let r = ui
                    .add_enabled(enabled, egui::Button::new("button"))
                    .qt_tooltip(tip);
                ids.push(r.id);
                rects.push(r.rect);
            }
        });
        output.textures_delta.clear();
        self.ids = ids;
        self.rects = rects;
    }

    /// Runs frames every 50 ms for `ms`.
    fn wait(&mut self, ms: u32) {
        for _ in 0..ms / 50 {
            self.time += 0.05;
            self.frame(Vec::new());
        }
    }

    fn move_to(&mut self, p: Pos2) {
        self.time += 0.01;
        self.frame(vec![Event::PointerMoved(p)]);
    }

    fn hover(&mut self, i: usize) {
        let c = self.rects[i].center();
        self.move_to(c);
    }

    fn shown(&self, i: usize) -> bool {
        Tooltip::was_tooltip_open_last_frame(&self.ctx, self.ids[i])
    }

    fn tip_rect(&self, i: usize) -> Rect {
        egui::AreaState::load(&self.ctx, Tooltip::tooltip_id(self.ids[i], 0))
            .expect("a tooltip area")
            .rect()
    }
}

// When tooltips come and go is item 388's qt_timing (in the window); here
// egui's own delay applies, so the tests wait long enough for it.

#[test]
fn a_disabled_widget_shows_its_tooltip() {
    let mut w = Window::new();
    w.hover(1);
    w.wait(800);
    assert!(w.shown(1));
}

#[test]
fn an_enabled_widget_shows_its_tooltip() {
    let mut w = Window::new();
    w.hover(0);
    w.wait(800);
    assert!(w.shown(0));
}

#[test]
fn sits_below_right_of_where_the_pointer_rested_and_stays_there() {
    let mut w = Window::new();
    // On a whole pixel: egui rounds areas to pixels.
    let at = w.rects[0].center().round();
    w.move_to(at);
    w.wait(800);
    assert!(w.shown(0));
    assert_eq!(w.tip_rect(0).min, at + CURSOR_OFFSET);
    // Moving inside the widget leaves it where it is.
    w.move_to(at + egui::vec2(3.0, 1.0));
    w.wait(100);
    assert!(w.shown(0));
    assert_eq!(w.tip_rect(0).min, at + CURSOR_OFFSET);
}

#[test]
fn stays_inside_the_window() {
    // difference: common/tooltips-stay-inside-their-window
    let ctx = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            ..RawInput::default()
        },
        |_| {},
    );
    output.textures_delta.clear();
    // With no size known yet it only stays inside.
    let p = place(&ctx, Id::unique("w"), Pos2::new(790.0, 590.0));
    assert!(p.x <= 800.0 && p.y <= 600.0);
}

#[test]
fn plain_text_is_not_wrapped() {
    let mut w = Window::new();
    w.long = true;
    w.hover(0);
    w.wait(800);
    assert!(w.shown(0));
    // A new area is laid out in an invisible sizing pass first; read the
    // size once it has settled.
    w.wait(200);
    let rect = w.tip_rect(0);
    assert!(
        rect.width() > 520.0,
        "one long line, not egui's 500 px wrap: {rect:?}"
    );
    assert!(rect.height() < 30.0, "{rect:?}");
}

#[test]
fn fusion_look_is_measured() {
    let look = TipLook::FUSION;
    assert_eq!(look.fill, Color32::from_rgb(255, 255, 220));
    assert_eq!(look.border, Color32::BLACK);
    assert_eq!(look.text, Color32::BLACK);
    assert_eq!(look.padding, [4, 4, 3, 3]);
}

#[test]
fn install_keeps_the_font_size() {
    let ctx = Context::default();
    install(&ctx, 16.0);
    assert_eq!(look(&ctx).font_px, 16.0);
    assert_eq!(look(&ctx).fill, TipLook::platform().fill);
}

/// `oracle/tooltips/qt_tooltips.cpp`'s findings, which this module is built on.
#[test]
fn qt_facts_from_the_oracle() {
    let golden = include_str!("../../tests/golden/qt_tooltips.golden");
    let fact = |key: &str| -> String {
        golden
            .lines()
            .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(' ')))
            .unwrap_or_else(|| panic!("{key} missing from qt_tooltips.golden"))
            .to_string()
    };
    // The wake-up/fall-asleep numbers are item 388's (qt_timing); kept here
    // so a Qt that changes them shows up in this oracle too.
    assert_eq!(fact("wake_up_delay_ms"), "700");
    assert_eq!(fact("fall_asleep_ms"), "2000");
    assert_eq!(fact("enabled_at_600ms"), "-");
    assert_eq!(fact("enabled_at_900ms"), "enabled tip");
    // Shown on a disabled widget: why every tip goes through qt_tooltip.
    assert_eq!(fact("disabled"), "disabled tip");
    assert_eq!(fact("child_without_tip"), "parent tip");
    assert_eq!(fact("transparent_for_mouse"), "-");
    // Menus: no tooltip, and the status tip lands in a hidden status bar.
    assert_eq!(fact("menu_action"), "-");
    assert_eq!(fact("status_bar_visible"), "0");
    if !cfg!(windows) {
        assert_eq!(
            fact("offset_from_pointer"),
            format!("{} {}", CURSOR_OFFSET.x, CURSOR_OFFSET.y)
        );
    }
    let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
    for theme in ["Flat", "Curve", "Light"] {
        let look = fact(&format!("look {theme}"));
        let f = TipLook::FUSION;
        assert!(
            look.starts_with(&format!(
                "fill {} border {} text {} margin 3 indent 1",
                hex(f.fill),
                hex(f.border),
                hex(f.text)
            )),
            "{theme}: {look}"
        );
    }
}

#[test]
fn might_be_rich_text_like_qt() {
    // Qt 6.4 Qt::mightBeRichText, printed by a probe against QtGui.
    for (rich, text) in [
        (false, "plain"),
        (true, "a &lt; b"),
        (true, "x<br/>y"),
        (false, "a & b &amp; c"),
        (false, "line\n<b>x</b>"),
        (true, "  <!DOCTYPE html>"),
        (true, "<?xml v?> <p>x"),
        (true, "<b >x"),
        (true, "<b/>"),
        (true, "< b>"),
        (false, "<!-- c -->x"),
        (true, "a<b>c"),
        (false, "<x>"),
        (false, "<section>"),
        (false, "<strike>"),
        (true, "<SPAN>"),
    ] {
        assert_eq!(might_be_rich_text(text), rich, "{text:?}");
    }
}

#[test]
fn a_brief_pause_does_not_pin_the_tip() {
    // Review finding: the tip goes where the pointer rested for the wake-up
    // delay, not where it paused for a moment on the way.
    let mut w = Window::new();
    let r = w.rects[0];
    w.move_to(r.left_center() + egui::vec2(2.0, 0.0));
    w.wait(100);
    let rest = r.center().round();
    w.move_to(rest);
    w.wait(900);
    assert!(w.shown(0));
    let tip = w.tip_rect(0);
    assert_eq!(tip.min, rest + CURSOR_OFFSET, "{tip:?}");
}

#[test]
fn no_tip_before_the_wake_up_delay() {
    let mut w = Window::new();
    w.hover(1);
    w.wait(600);
    assert!(!w.shown(1));
    w.wait(200);
    assert!(w.shown(1));
}

#[test]
fn a_disabled_widget_clipped_away_shows_no_tip() {
    // A disabled button scrolled below a short scroll area: resting on the
    // strip under the area shows nothing (Qt only asks visible widgets).
    let ctx = Context::default();
    install(&ctx, 12.0);
    let mut time = 0.0;
    let mut ids = (Id::NULL, Id::NULL);
    let frame = |events: Vec<Event>, time: f64, ids: &mut (Id, Id)| {
        let mut out = ctx.run_ui(
            RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 400.0))),
                events,
                ..RawInput::default()
            },
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height(100.0)
                    .show(ui, |ui| {
                        ui.add_space(150.0);
                        ids.0 = ui
                            .add_enabled(false, egui::Button::new("hidden"))
                            .qt_tooltip("ghost")
                            .id;
                    });
                ids.1 = ui.label("below").id;
            },
        );
        out.textures_delta.clear();
    };
    frame(Vec::new(), time, &mut ids);
    time += 0.01;
    // Just under the 100 px area, where the hidden button's rect would be.
    frame(
        vec![Event::PointerMoved(Pos2::new(20.0, 165.0))],
        time,
        &mut ids,
    );
    for _ in 0..20 {
        time += 0.05;
        frame(Vec::new(), time, &mut ids);
    }
    assert!(!Tooltip::was_tooltip_open_last_frame(&ctx, ids.0));
}
