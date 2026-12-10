//! The unsaved-changes prompts of `RundownWidget`: "Close Rundown" when a tab
//! with changes is closed (`closeTab`), and "Quit Application" for each such
//! tab when the client quits (`checkForSaveBeforeQuit`, called from
//! `MainWindow::closeEvent`).
//!
//! Both are a QMessageBox with Yes, No and Cancel whose buttons have no icon
//! and `Qt::NoFocus`. The host knows which tabs have changes (the rundown
//! file I/O) and does the saving; this module only draws the box. The quit
//! flow (which tabs to ask about, in what order) lives with the rundown file
//! I/O (item 49).

use egui::{Align2, Context, Key, RichText, Sense, Vec2};

/// Which prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    /// `RundownWidget::closeTab`.
    CloseRundown,
    /// `RundownWidget::checkForSaveBeforeQuit`.
    QuitApplication,
}

impl PromptKind {
    /// The window title.
    pub fn title(self) -> &'static str {
        match self {
            PromptKind::CloseRundown => "Close Rundown",
            PromptKind::QuitApplication => "Quit Application",
        }
    }

    /// The text, `tab_text` being the tab's title as the tab bar shows it.
    pub fn text(self, tab_text: &str) -> String {
        match self {
            PromptKind::CloseRundown => format!(
                "You have unsaved changes in your {tab_text} rundown. Do you want to save before you close?"
            ),
            PromptKind::QuitApplication => format!(
                "You have unsaved changes in your {tab_text} rundown. Do you want to save it before you quit?"
            ),
        }
    }
}

/// The button pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Yes: save (`saveRundown(false)`), then go on.
    Save,
    /// No: go on without saving.
    Discard,
    /// Cancel: keep the tab open / do not quit.
    Cancel,
}

/// One open prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsavedPrompt {
    /// What is being asked.
    pub kind: PromptKind,
    /// The tab's title.
    pub tab_text: String,
}

impl UnsavedPrompt {
    /// A prompt of `kind` about the tab titled `tab_text`.
    pub fn new(kind: PromptKind, tab_text: impl Into<String>) -> Self {
        UnsavedPrompt {
            kind,
            tab_text: tab_text.into(),
        }
    }

    /// Draws the box over everything, centred; returns the answer once one
    /// is given. Enter presses Yes (QMessageBox's default button) and Escape
    /// presses Cancel (its escape button).
    pub fn show(&self, ctx: &Context) -> Option<Answer> {
        let mut answer = ctx.input(|i| {
            if i.key_pressed(Key::Escape) {
                Some(Answer::Cancel)
            } else if i.key_pressed(Key::Enter) {
                Some(Answer::Save)
            } else {
                None
            }
        });
        egui::Window::new(self.kind.title())
            .id(egui::Id::NULL.with(("caspar-unsaved-prompt", self.kind.title())))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("\u{26a0}").size(28.0));
                    ui.add(egui::Label::new(self.kind.text(&self.tab_text)).wrap());
                });
                ui.add_space(8.0);
                // Sides, not a right-to-left layout of the window's whole
                // height: that left the box twice as tall as its text.
                egui::Sides::new().show(
                    ui,
                    |_| {},
                    |ui| {
                        // Right to left: Cancel, No, Yes appear as Yes No Cancel.
                        for (label, value) in [
                            ("Cancel", Answer::Cancel),
                            ("No", Answer::Discard),
                            ("Yes", Answer::Save),
                        ] {
                            if no_focus_button(ui, label).clicked() {
                                answer = Some(value);
                            }
                        }
                    },
                );
            });
        answer
    }
}

/// A push button that is never a Tab stop (`setFocusPolicy(Qt::NoFocus)`).
fn no_focus_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let padding = ui.spacing().button_padding;
    let galley = egui::WidgetText::from(label).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    let size = (galley.size() + padding * 2.0).max(Vec2::new(75.0, ui.spacing().interact_size.y));
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    let visuals = ui.style().interact(&response);
    ui.painter().rect(
        rect,
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        rect.center() - galley.size() / 2.0,
        galley,
        visuals.text_color(),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_match_the_original() {
        let close = UnsavedPrompt::new(PromptKind::CloseRundown, "evening");
        assert_eq!(close.kind.title(), "Close Rundown");
        assert_eq!(
            close.kind.text(&close.tab_text),
            "You have unsaved changes in your evening rundown. Do you want to save before you close?"
        );
        assert_eq!(PromptKind::QuitApplication.title(), "Quit Application");
        assert_eq!(
            PromptKind::QuitApplication.text("New Rundown"),
            "You have unsaved changes in your New Rundown rundown. Do you want to save it before you quit?"
        );
    }

    #[test]
    fn the_buttons_are_not_tab_stops() {
        let ctx = Context::default();
        let prompt = UnsavedPrompt::new(PromptKind::CloseRundown, "a");
        for events in [
            vec![],
            vec![egui::Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                prompt.show(ui.ctx());
            });
            out.textures_delta.clear();
        }
        assert_eq!(ctx.memory(|m| m.focused()), None);
    }
}
