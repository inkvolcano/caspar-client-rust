//! The unsaved-changes prompts of `RundownWidget`: "Close Rundown" when a tab
//! with changes is closed (`closeTab`), and "Quit Application" for each such
//! tab when the client quits (`checkForSaveBeforeQuit`, called from
//! `MainWindow::closeEvent`).
//!
//! Both are a QMessageBox with Yes, No and Cancel whose buttons have no icon
//! and `Qt::NoFocus`. The host knows which tabs have changes (the rundown
//! file I/O) and does the saving; this module asks and says what to do next.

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
    pub kind: PromptKind,
    pub tab_text: String,
}

impl UnsavedPrompt {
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
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                });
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

/// What the host does after an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuitStep<T> {
    /// Show [`QuitCheck::prompt`] and pass its answer to
    /// [`QuitCheck::answer`].
    Ask,
    /// Save this tab, then call [`QuitCheck::next`].
    Save(T),
    /// Every tab was offered: clear the auto-saves (`clearAutoSaves`) and
    /// quit.
    Quit,
    /// Cancel was pressed: do not quit.
    Abort,
}

/// `checkForSaveBeforeQuit`: one "Quit Application" prompt per tab with
/// unsaved changes, primary pane first, in tab order.
#[derive(Debug, Clone)]
pub struct QuitCheck<T> {
    /// (tab, tab text) of every tab with changes, in order.
    pending: std::collections::VecDeque<(T, String)>,
}

impl<T: Clone> QuitCheck<T> {
    pub fn new(unsaved: impl IntoIterator<Item = (T, String)>) -> Self {
        QuitCheck {
            pending: unsaved.into_iter().collect(),
        }
    }

    /// The prompt to show now, `None` when nothing is left to ask.
    pub fn prompt(&self) -> Option<UnsavedPrompt> {
        self.pending
            .front()
            .map(|(_, text)| UnsavedPrompt::new(PromptKind::QuitApplication, text.clone()))
    }

    /// Takes the answer to the current prompt.
    pub fn answer(&mut self, answer: Answer) -> QuitStep<T> {
        let Some((tab, _)) = self.pending.pop_front() else {
            return QuitStep::Quit;
        };
        match answer {
            Answer::Cancel => QuitStep::Abort,
            Answer::Save => QuitStep::Save(tab),
            Answer::Discard => self.next(),
        }
    }

    /// Where to go from here: at the start and after a save.
    pub fn next(&self) -> QuitStep<T> {
        if self.pending.is_empty() {
            QuitStep::Quit
        } else {
            QuitStep::Ask
        }
    }

    /// True once every tab was offered.
    pub fn done(&self) -> bool {
        self.pending.is_empty()
    }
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
    fn quit_asks_each_tab_and_cancel_stops() {
        let mut check = QuitCheck::new([(1, "a".to_string()), (2, "b".to_string())]);
        assert_eq!(check.prompt().unwrap().tab_text, "a");
        assert_eq!(check.answer(Answer::Save), QuitStep::Save(1));
        assert_eq!(check.prompt().unwrap().tab_text, "b");
        assert_eq!(check.answer(Answer::Cancel), QuitStep::Abort);

        let mut check = QuitCheck::new([(1, "a".to_string()), (2, "b".to_string())]);
        assert_eq!(check.next(), QuitStep::Ask);
        assert_eq!(check.answer(Answer::Discard), QuitStep::Ask);
        assert!(!check.done());
        assert_eq!(check.answer(Answer::Discard), QuitStep::Quit);
        assert!(check.done());

        // Nothing unsaved: quit straight away.
        assert_eq!(QuitCheck::<u8>::new([]).next(), QuitStep::Quit);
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
