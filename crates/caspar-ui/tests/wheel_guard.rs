//! The original's `WheelGuard` stops a wheel over an unfocused spin box,
//! combo box or slider from changing it and passes the wheel to the scroll
//! area. egui's sliders, drag values and combo boxes take no wheel input, so
//! the page scrolls and the value stays; guarded spin boxes are
//! `caspar_widgets::SpinBox::wheel_needs_focus` (tested there).

use eframe::egui::{
    self, pos2, vec2, Event, Modifiers, MouseWheelSource, MouseWheelUnit, RawInput, Rect,
    TouchPhase,
};

struct Page {
    slider: f32,
    drag: i32,
    combo: usize,
    rects: [Rect; 3],
    offset: f32,
}

fn frame(ctx: &egui::Context, page: &mut Page, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let out = egui::ScrollArea::vertical().show(ui, |ui| {
            page.rects[0] = ui
                .add(egui::Slider::new(&mut page.slider, 0.0..=100.0))
                .rect;
            page.rects[1] = ui.add(egui::DragValue::new(&mut page.drag)).rect;
            page.rects[2] = egui::ComboBox::from_id_salt("combo")
                .selected_text(page.combo.to_string())
                .show_ui(ui, |ui| {
                    for i in 0..5 {
                        ui.selectable_value(&mut page.combo, i, i.to_string());
                    }
                })
                .response
                .rect;
            ui.add_space(2000.0);
        });
        page.offset = out.state.clamped_offset().y;
    });
    out.textures_delta.clear();
}

#[test]
fn a_wheel_over_a_slider_drag_value_or_combo_box_scrolls_the_page() {
    for which in 0..3 {
        let ctx = egui::Context::default();
        let mut page = Page {
            slider: 50.0,
            drag: 5,
            combo: 2,
            rects: [Rect::NOTHING; 3],
            offset: 0.0,
        };
        frame(&ctx, &mut page, Vec::new());
        let at = page.rects[which].center();
        frame(&ctx, &mut page, vec![Event::PointerMoved(at)]);
        for _ in 0..3 {
            frame(
                &ctx,
                &mut page,
                vec![
                    Event::PointerMoved(at),
                    Event::MouseWheel {
                        unit: MouseWheelUnit::Line,
                        delta: vec2(0.0, -3.0),
                        phase: TouchPhase::Move,
                        source: MouseWheelSource::Unknown,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        for _ in 0..30 {
            frame(&ctx, &mut page, Vec::new());
        }
        assert_eq!(
            (page.slider, page.drag, page.combo),
            (50.0, 5, 2),
            "widget {which} took the wheel"
        );
        assert!(page.offset > 0.0, "widget {which}: the page did not scroll");
    }
}
