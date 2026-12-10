//! The message boxes and input dialogs the original opens with
//! `QMessageBox` and `QInputDialog`, as egui modals. A dialog keeps one of
//! these while it waits, and acts on the answer when it comes.

use egui::{Context, Id, Modal, RichText};

#[derive(Clone, Debug, PartialEq, Eq)]
/// Which buttons a prompt shows.
pub enum Buttons {
    /// OK.
    Ok,
    /// Yes and No.
    YesNo,
    /// Yes and Cancel.
    YesCancel,
    /// Save, Discard and Cancel.
    SaveDiscardCancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// A message box or input box.
pub struct Prompt {
    /// Window title.
    pub title: String,
    /// Message text.
    pub text: String,
    /// Buttons shown.
    pub buttons: Buttons,
    /// `Some` for an input dialog: the text being typed.
    pub input: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// The button pressed.
pub enum Answer {
    /// OK.
    Ok,
    /// Yes.
    Yes,
    /// No.
    No,
    /// Cancel.
    Cancel,
    /// Save.
    Save,
    /// Discard.
    Discard,
    /// An input dialog's OK, with the text.
    Text(String),
}

impl Prompt {
    /// An information box with OK.
    pub fn info(title: &str, text: impl Into<String>) -> Self {
        Prompt {
            title: title.into(),
            text: text.into(),
            buttons: Buttons::Ok,
            input: None,
        }
    }

    /// A Yes/No question.
    pub fn question(title: &str, text: impl Into<String>) -> Self {
        Prompt {
            title: title.into(),
            text: text.into(),
            buttons: Buttons::YesNo,
            input: None,
        }
    }

    /// An input box with a label and a starting value.
    pub fn input(title: &str, label: impl Into<String>, value: impl Into<String>) -> Self {
        Prompt {
            title: title.into(),
            text: label.into(),
            buttons: Buttons::Ok,
            input: Some(value.into()),
        }
    }

    /// The same prompt with other buttons.
    pub fn with_buttons(mut self, buttons: Buttons) -> Self {
        self.buttons = buttons;
        self
    }

    /// Draws the prompt over everything; `Some` once it is answered.
    pub fn show(&mut self, ctx: &Context, id: Id) -> Option<Answer> {
        let mut answer = None;
        let response = Modal::new(id).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.label(RichText::new(&self.title).strong());
            ui.add_space(6.0);
            ui.label(&self.text);
            if let Some(text) = self.input.as_mut() {
                let edit = ui.text_edit_singleline(text);
                if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    answer = Some(Answer::Text(text.clone()));
                }
                edit.request_focus();
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let mut button = |ui: &mut egui::Ui, text: &str, a: Answer| {
                    if ui.button(text).clicked() {
                        answer = Some(a);
                    }
                };
                match (&self.buttons, &self.input) {
                    (_, Some(text)) => {
                        let text = text.clone();
                        button(ui, "OK", Answer::Text(text));
                        button(ui, "Cancel", Answer::Cancel);
                    }
                    (Buttons::Ok, None) => button(ui, "OK", Answer::Ok),
                    (Buttons::YesNo, None) => {
                        button(ui, "Yes", Answer::Yes);
                        button(ui, "No", Answer::No);
                    }
                    (Buttons::YesCancel, None) => {
                        button(ui, "Yes", Answer::Yes);
                        button(ui, "Cancel", Answer::Cancel);
                    }
                    (Buttons::SaveDiscardCancel, None) => {
                        button(ui, "Save", Answer::Save);
                        button(ui, "Discard", Answer::Discard);
                        button(ui, "Cancel", Answer::Cancel);
                    }
                }
            });
        });
        if answer.is_none() && response.should_close() {
            answer = Some(match self.buttons {
                Buttons::YesNo => Answer::No,
                Buttons::Ok if self.input.is_none() => Answer::Ok,
                _ => Answer::Cancel,
            });
        }
        answer
    }
}
