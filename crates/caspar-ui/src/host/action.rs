//! The Action panel (`Widgets/Action/ActionWidget`, `caspar-panel-action`)
//! in the window.
//!
//! `MainWindow.ui` puts `widgetAction` under the rundown, and the
//! constructor hides it (`widgetAction->setVisible(false)`); nothing shows
//! it again and nothing posts the `AddActionItemEvent` that would fill it.
//! The shell keeps exactly that: [`HostedAction`] owns the panel under the
//! rundown, follows the window's theme, starts hidden
//! ([`caspar_panel_action::SHOWN_BY_DEFAULT`]) and adds a tile for each
//! [`AddActionItemEvent`] handed to [`HostedAction::handle`].

use caspar_core::events::AddActionItemEvent;
use caspar_panel_action::{ActionList, ActionPanel, Theme as ActionTheme};
use eframe::egui::{self, Ui};

use crate::theme::Theme;

/// The panel under the rundown.
pub struct HostedAction {
    /// The Action panel over the action list.
    pub panel: ActionPanel<ActionList>,
    /// `widgetAction->isVisible()`.
    pub visible: bool,
}

impl Default for HostedAction {
    fn default() -> Self {
        Self::new(Theme::Flat)
    }
}

/// The window's theme as the Action panel's.
pub fn action_theme(theme: Theme) -> ActionTheme {
    ActionTheme::from_name(theme.name()).unwrap_or_default()
}

impl HostedAction {
    /// A host with an empty action list.
    pub fn new(theme: Theme) -> Self {
        Self {
            panel: ActionPanel::new(ActionList::new(action_theme(theme))),
            visible: caspar_panel_action::SHOWN_BY_DEFAULT,
        }
    }

    /// The window's theme changed (Settings OK reloads the style sheet).
    pub fn set_theme(&mut self, theme: Theme) {
        self.panel.model.theme = action_theme(theme);
    }

    /// `AddActionItemEvent`: one more tile.
    pub fn handle(&mut self, event: &AddActionItemEvent) {
        self.panel.model.add_item(&event.action);
    }

    /// Draws the panel at the bottom of the rundown's area when it is shown;
    /// `rundown` draws the rundown in what is left.
    pub fn below(&mut self, ui: &mut Ui, rundown: impl FnOnce(&mut Ui)) {
        if !self.visible {
            rundown(ui);
            return;
        }
        let (min_w, min_h) = caspar_panel_action::panel::MINIMUM_SIZE;
        egui::Panel::bottom(ui.scope_id().with("widgetAction"))
            .resizable(true)
            .min_size(min_h)
            .default_size(min_h)
            .show(ui, |ui| {
                ui.set_min_width(min_w);
                self.panel.ui(ui);
            });
        rundown(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_hidden_and_empty_like_main_window() {
        let action = HostedAction::default();
        assert!(!action.visible);
        assert!(action.panel.model.labels.is_empty());
        assert_eq!(action.panel.model.theme, ActionTheme::Flat);
    }

    #[test]
    fn follows_the_window_theme() {
        let mut action = HostedAction::new(Theme::Light);
        assert_eq!(action.panel.model.theme, ActionTheme::Light);
        action.set_theme(Theme::Curve);
        assert_eq!(action.panel.model.theme, ActionTheme::Curve);
    }

    #[test]
    fn an_add_action_item_event_adds_a_tile() {
        let mut action = HostedAction::default();
        action.handle(&AddActionItemEvent::new("Take\nOne"));
        action.handle(&AddActionItemEvent::new("Two"));
        assert_eq!(action.panel.model.labels, ["Take\nOne", "Two"]);
    }

    #[test]
    fn draws_under_the_rundown_when_shown() {
        let ctx = egui::Context::default();
        for visible in [false, true] {
            let mut action = HostedAction {
                visible,
                ..HostedAction::default()
            };
            action.handle(&AddActionItemEvent::new("A"));
            let mut rundown_drawn = false;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                action.below(ui, |_| rundown_drawn = true);
            });
            output.textures_delta.clear();
            assert!(rundown_drawn);
        }
    }
}
