//! Qt's keyboard focus in egui: which widgets are Tab stops and in what
//! order.
//!
//! Qt: every widget with `Qt::TabFocus` in its focus policy is a stop, in the
//! order of the dialog's focus chain (creation order, or `setTabOrder`). A
//! `QTreeWidget`, `QListWidget`, `QScrollArea`, `QTextBrowser` or
//! `QPlainTextEdit` is one stop as a whole; a `Qt::NoFocus` button is none.
//! egui: a widget is a stop when its `Sense` is focusable, in the order the
//! widgets are drawn. [`tab_stop`] makes a region one stop; [`tab_chain`]
//! lists a drawing's stops in order, for tests against the C++ client's
//! recorded chains (docs/parity/dialogs.md).

use egui::{Context, Id, Rect, Response, Sense, Ui};

/// Makes `rect` one Tab stop under `id`, as a Qt item view or scroll area is
/// one stop as a whole. Draws nothing; returns the response (`has_focus`,
/// `gained_focus`) for the caller to draw the focus and take the keys
/// (`crate::item_view` for lists). Call it before the region's own widgets,
/// so the stop comes where the view comes in the focus chain. `label` names
/// it for screen readers and [`tab_chain`].
pub fn tab_stop(ui: &mut Ui, rect: Rect, id: Id, label: &str) -> Response {
    let response = ui.interact(rect, id, Sense::FOCUSABLE);
    let label = label.to_string();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Group, ui.is_enabled(), label.clone())
    });
    response
}

/// Draws a widget with Qt's `Qt::ClickFocus`: a click gives it the focus,
/// Tab and Shift+Tab pass over it to the next or previous stop (the port
/// field of the server and OSC dialogs). `add` draws the widget.
pub fn click_focus(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let key = ui.next_auto_id().with("click-focus-skip");
    if let Some(direction) = ui.data(|d| d.get_temp::<bool>(key)) {
        // Tabbed onto it last pass: hand the focus on, as the widget
        // registers below, the way Qt's focus chain skips it.
        ui.data_mut(|d| d.remove::<bool>(key));
        ui.memory_mut(|m| {
            m.move_focus(if direction {
                egui::FocusDirection::Previous
            } else {
                egui::FocusDirection::Next
            })
        });
    }
    let response = add(ui);
    let by_pointer = ui.input(|i| i.pointer.any_pressed() || i.pointer.any_down());
    if response.gained_focus() && !by_pointer {
        let back = ui.input(|i| i.modifiers.shift);
        ui.data_mut(|d| d.insert_temp(key, back));
        ui.ctx().request_repaint();
    }
    response
}

/// A push or tool button with `Qt::NoFocus`: it clicks, but is never a Tab
/// stop and never takes the focus.
pub fn no_focus_button(ui: &mut Ui, button: egui::Button<'_>) -> Response {
    ui.add(button.sense(Sense::CLICK))
}

/// The Tab stops of what `draw` draws, in order, starting with the widget
/// focused when it opens (if any): presses Tab until the focus comes back
/// (or `limit` presses), and names each stop by its accessible label (`"?"`
/// when it has none). An embedded `egui::Window`'s close button is left out. `draw` is called once a
/// pass with the root `Ui` (its `ctx()` for windows); the first pass settles the focus on open.
pub fn tab_chain(ctx: &Context, mut draw: impl FnMut(&mut Ui), limit: usize) -> Vec<String> {
    let run = |ctx: &Context, input: egui::RawInput, draw: &mut dyn FnMut(&mut Ui)| {
        let mut out = ctx.run_ui(input, |ui| draw(ui));
        out.textures_delta.clear();
        out.platform_output
            .events
            .iter()
            .filter_map(|e| match e {
                egui::output::OutputEvent::FocusGained(info) => {
                    Some(info.label.clone().unwrap_or_else(|| "?".to_string()))
                }
                _ => None,
            })
            .last()
    };
    let first = run(ctx, egui::RawInput::default(), &mut draw);
    let second = run(ctx, egui::RawInput::default(), &mut draw);
    let mut chain: Vec<String> = Vec::new();
    let mut ids = Vec::new();
    // The widget focused on open comes first.
    if let Some(id) = ctx.memory(|m| m.focused()) {
        ids.push(id);
        chain.push(first.or(second).unwrap_or_else(|| "?".to_string()));
    }
    for _ in 0..limit {
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let gained = run(ctx, input, &mut draw);
        // Settle: a focus handed on by Tab lands in the next pass.
        let settled = run(ctx, egui::RawInput::default(), &mut draw);
        let Some(id) = ctx.memory(|m| m.focused()) else {
            break;
        };
        if ids.first() == Some(&id) || ids.contains(&id) {
            break;
        }
        ids.push(id);
        // A stop that says nothing about itself is not a widget: an
        // embedded window's resize edges (the system frame's in the client).
        if let Some(label) = gained.or(settled) {
            chain.push(label);
        }
    }
    // An embedded window's own close button stands for the system title
    // bar's, which is no Tab stop.
    chain.retain(|label| label != "Close window");
    chain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_is_one_stop_in_drawing_order() {
        let ctx = Context::default();
        let mut a = String::new();
        let mut b = String::new();
        let mut c = String::new();
        let chain = tab_chain(
            &ctx,
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut a).hint_text("first"));
                    let rect = ui.allocate_space(egui::vec2(100.0, 50.0)).1;
                    tab_stop(ui, rect, Id::unique("list"), "list");
                    no_focus_button(ui, egui::Button::new("No focus"));
                    click_focus(ui, |ui| ui.add(egui::TextEdit::singleline(&mut c)));
                    ui.add(egui::TextEdit::singleline(&mut b).hint_text("last"));
                });
            },
            10,
        );
        assert_eq!(chain.len(), 3, "{chain:?}");
        assert_eq!(chain[1], "list");
    }
}
