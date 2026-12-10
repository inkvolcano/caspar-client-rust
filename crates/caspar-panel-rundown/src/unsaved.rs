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

use caspar_common::button_box::{Icon, MessageSpec, StandardButton};
use egui::Context;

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

    /// The message box as `QMessageBox` builds it: the Attention picture
    /// (`Attention.png`), Yes | No | Cancel in the platform's order, every
    /// button `Qt::NoFocus`. With no focusable button and no accept-role
    /// button the box has no default, so Enter does nothing; Esc presses
    /// Cancel (checked against Qt by caspar-common's dialogs oracle).
    pub fn spec(&self) -> MessageSpec {
        MessageSpec::new(self.kind.title())
            .icon(Icon::Attention)
            .text(self.kind.text(&self.tab_text))
            .standard_buttons(&[
                StandardButton::Yes,
                StandardButton::No,
                StandardButton::Cancel,
            ])
            .no_focus()
    }

    /// Draws the prompt; `Some` once it is answered.
    pub fn show(&self, ctx: &Context) -> Option<Answer> {
        let id = egui::Id::NULL.with((
            "caspar-unsaved-prompt",
            self.kind.title(),
            self.tab_text.as_str(),
        ));
        let answer = caspar_common::dialog::message_box(ctx, id, || self.spec())?;
        Some(match answer.standard {
            Some(StandardButton::Yes) => Answer::Save,
            Some(StandardButton::No) => Answer::Discard,
            _ => Answer::Cancel,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, Vec2};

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

    #[test]
    fn enter_does_nothing_and_the_order_follows_the_platform() {
        use caspar_common::button_box::{ButtonLayout, Slot};
        let mut spec = UnsavedPrompt::new(PromptKind::CloseRundown, "a").spec();
        spec.layout = ButtonLayout::Win;
        let settled = spec.settle();
        assert_eq!(settled.keys.enter, None);
        assert_eq!(settled.buttons[settled.escape.unwrap()].text, "Cancel");
        let texts: Vec<_> = settled
            .slots
            .iter()
            .filter_map(|s| match s {
                Slot::Button(i) => Some(settled.buttons[*i].text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["Yes", "No", "Cancel"]);
        spec.layout = ButtonLayout::Mac;
        let settled = spec.settle();
        let first = settled.slots.iter().find_map(|s| match s {
            Slot::Button(i) => Some(settled.buttons[*i].text.clone()),
            _ => None,
        });
        assert_eq!(first.as_deref(), Some("Cancel"));
    }
}
