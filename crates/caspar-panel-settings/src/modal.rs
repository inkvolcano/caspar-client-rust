//! The message boxes and input dialogs the original opens with
//! `QMessageBox` and `QInputDialog`, as egui modals. A dialog keeps one of
//! these while it waits, and acts on the answer when it comes. Drawing, the
//! platform button order, the default button and the Enter/Esc keys come from
//! `caspar_common::dialog` (checked against Qt by `oracle/dialogs`).

use caspar_common::button_box::{ButtonBoxSpec, Icon, MessageSpec, StandardButton};
use caspar_common::dialog::{ButtonBox, MessageBox};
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

impl Buttons {
    fn standard(&self) -> &'static [StandardButton] {
        match self {
            Buttons::Ok => &[StandardButton::Ok],
            Buttons::YesNo => &[StandardButton::Yes, StandardButton::No],
            Buttons::YesCancel => &[StandardButton::Yes, StandardButton::Cancel],
            Buttons::SaveDiscardCancel => &[
                StandardButton::Save,
                StandardButton::Discard,
                StandardButton::Cancel,
            ],
        }
    }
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
    /// The icon (`QMessageBox::question` shows Question, `information`
    /// Information, `warning` Warning).
    pub icon: Icon,
    /// The default button passed to `QMessageBox::question`, if any.
    pub default: Option<Answer>,
    /// `setInformativeText`, shown under the text.
    pub informative: String,
    shown: Option<Box<MessageBox>>,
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

impl Answer {
    fn standard(&self) -> Option<StandardButton> {
        Some(match self {
            Answer::Ok => StandardButton::Ok,
            Answer::Yes => StandardButton::Yes,
            Answer::No => StandardButton::No,
            Answer::Cancel => StandardButton::Cancel,
            Answer::Save => StandardButton::Save,
            Answer::Discard => StandardButton::Discard,
            Answer::Text(_) => return None,
        })
    }

    fn from_standard(button: StandardButton) -> Answer {
        match button {
            StandardButton::Yes => Answer::Yes,
            StandardButton::No => Answer::No,
            StandardButton::Cancel => Answer::Cancel,
            StandardButton::Save => Answer::Save,
            StandardButton::Discard => Answer::Discard,
            _ => Answer::Ok,
        }
    }
}

impl Prompt {
    /// An information box with OK.
    pub fn info(title: &str, text: impl Into<String>) -> Self {
        Prompt {
            title: title.into(),
            text: text.into(),
            buttons: Buttons::Ok,
            input: None,
            icon: Icon::Information,
            default: None,
            informative: String::new(),
            shown: None,
        }
    }

    /// A warning box with OK (`QMessageBox::warning`).
    pub fn warning(title: &str, text: impl Into<String>) -> Self {
        Prompt {
            icon: Icon::Warning,
            ..Self::info(title, text)
        }
    }

    /// A box with OK and the client's `Attention.png` (`setIconPixmap`).
    pub fn attention(title: &str, text: impl Into<String>) -> Self {
        Prompt {
            icon: Icon::Attention,
            ..Self::info(title, text)
        }
    }

    /// A box with OK and the client's `Information.png` (`setIconPixmap`).
    pub fn information_picture(title: &str, text: impl Into<String>) -> Self {
        Prompt {
            icon: Icon::InformationPicture,
            ..Self::info(title, text)
        }
    }

    /// A Yes/No question.
    pub fn question(title: &str, text: impl Into<String>) -> Self {
        Prompt {
            title: title.into(),
            text: text.into(),
            buttons: Buttons::YesNo,
            input: None,
            icon: Icon::Question,
            default: None,
            informative: String::new(),
            shown: None,
        }
    }

    /// An input box with a label and a starting value.
    pub fn input(title: &str, label: impl Into<String>, value: impl Into<String>) -> Self {
        Prompt {
            title: title.into(),
            text: label.into(),
            buttons: Buttons::Ok,
            input: Some(value.into()),
            icon: Icon::None,
            default: None,
            informative: String::new(),
            shown: None,
        }
    }

    /// The same prompt with other buttons.
    pub fn with_buttons(mut self, buttons: Buttons) -> Self {
        self.buttons = buttons;
        self
    }

    /// The same prompt with a default button (`QMessageBox::question`'s last
    /// argument).
    pub fn with_default(mut self, default: Answer) -> Self {
        self.default = Some(default);
        self
    }

    /// The same prompt with informative text under the text.
    pub fn with_informative(mut self, informative: impl Into<String>) -> Self {
        self.informative = informative.into();
        self
    }

    /// The message box this prompt is, as Qt lays it out here.
    pub fn spec(&self) -> MessageSpec {
        let default = self.default.as_ref().and_then(Answer::standard);
        MessageSpec::standard(
            self.icon,
            self.title.clone(),
            self.text.clone(),
            self.buttons.standard(),
            default,
        )
        .informative(self.informative.clone())
    }

    /// Draws the prompt over everything; `Some` once it is answered.
    pub fn show(&mut self, ctx: &Context, id: Id) -> Option<Answer> {
        if let Some(text) = self.input.as_mut() {
            return input_dialog(ctx, id, &self.title, &self.text, text);
        }
        let spec = self.spec();
        let shown = self
            .shown
            .get_or_insert_with(|| Box::new(MessageBox::new(spec)));
        let answer = shown.show(ctx, id)?;
        self.shown = None;
        Some(Answer::from_standard(
            answer.standard.unwrap_or(StandardButton::Ok),
        ))
    }
}

/// `QInputDialog::getText`: a label, a field with focus, and OK/Cancel in a
/// `QDialogButtonBox` (Enter presses OK, Esc cancels).
fn input_dialog(
    ctx: &Context,
    id: Id,
    title: &str,
    label: &str,
    text: &mut String,
) -> Option<Answer> {
    let mut answer = None;
    Modal::new(id).show(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.label(RichText::new(title).strong());
        ui.add_space(6.0);
        ui.label(label);
        let edit = ui.add(caspar_common::text_field::TextField::singleline(text));
        if ui.memory(|m| m.focused().is_none()) {
            edit.request_focus();
        }
        ui.add_space(8.0);
        let spec = ButtonBoxSpec::new(&[StandardButton::Ok, StandardButton::Cancel]);
        let response = ButtonBox::new(&spec).field_first(true).show(ui);
        if response.rejected {
            answer = Some(Answer::Cancel);
        } else if response.accepted {
            answer = Some(Answer::Text(text.clone()));
        }
    });
    answer
}
