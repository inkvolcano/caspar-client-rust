//! Beeps and window attention, at the moments the C++ client gets them
//! (work item 428, docs/parity/attention.md).
//!
//! The C++ client never calls `QApplication::beep` or `QApplication::alert`.
//! What it does get comes from Qt itself, and from three dialogs that raise
//! themselves:
//!
//! - **Message boxes play a system sound on Windows.** `QMessageBox::showEvent`
//!   sends `QAccessible::Alert`; Qt's Windows platform plugin answers it with
//!   `PlaySound("SystemAsterisk" | "SystemExclamation" | "SystemHand")` for an
//!   Information, Warning or Critical box. Question boxes and boxes with a
//!   picture (`setIconPixmap`, which sets the icon to `NoIcon`) are silent.
//! - **Menus play "MenuPopup" on Windows** (`QMenu::popup` sends
//!   `QAccessible::PopupMenuStart`), each submenu too. Windows' own sound
//!   schemes leave that sound empty, so only an operator who set one hears it.
//! - Both only once a UI Automation client has asked for the window's tree
//!   (`QWindowsUiaAccessibility::m_accessibleActive`), and only when the
//!   sound has a file in `HKCU\AppEvents\Schemes\Apps\.Default\<name>\.Current`
//!   (`SND_NODEFAULT`: no fallback ding). The Rust window has the same gate:
//!   AccessKit turns on at that same first request ([`accessibility_active`]).
//!   Linux and macOS: Qt plays nothing.
//! - **Show Log..., Server Config... and Download Server... are one window
//!   each**: asking again while one is open calls `raise()` and
//!   `activateWindow()` on it ([`raise_window`]).
//! - **Readiness Show** selects the row and calls `activateWindow()` on the
//!   main window, so the keys go to the rundown ([`activate_main_window`]).
//!
//! This module only decides and queues; `caspar_ui::attention` plays the
//! queued sounds through `caspar_screens::sound` once a frame.

use egui::{accesskit::Role, Context, Id, LayerId, Order, ViewportCommand};

use crate::button_box::Icon;

/// A Windows system sound, played by its registry alias as Qt plays it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SystemSound {
    /// "Menu pop-up": a menu or submenu opened.
    MenuPopup,
    /// "Asterisk": an Information message box.
    Asterisk,
    /// "Exclamation": a Warning message box.
    Exclamation,
    /// "Critical Stop": a Critical message box.
    Hand,
}

impl SystemSound {
    /// The alias `PlaySound(.., SND_ALIAS)` takes, and the key under
    /// `AppEvents\Schemes\Apps\.Default`.
    pub fn alias(self) -> &'static str {
        match self {
            SystemSound::MenuPopup => "MenuPopup",
            SystemSound::Asterisk => "SystemAsterisk",
            SystemSound::Exclamation => "SystemExclamation",
            SystemSound::Hand => "SystemHand",
        }
    }

    /// `alertSound` of Qt's Windows plugin for a message box with `icon`:
    /// none for Question, no icon, or a picture of the client's own.
    pub fn for_message_box(icon: Icon) -> Option<SystemSound> {
        match icon {
            Icon::Information => Some(SystemSound::Asterisk),
            Icon::Warning => Some(SystemSound::Exclamation),
            Icon::Critical => Some(SystemSound::Hand),
            Icon::None | Icon::Question | Icon::Attention | Icon::InformationPicture => None,
        }
    }
}

fn queue_id() -> Id {
    Id::unique("caspar-attention-sounds")
}

fn menus_id() -> Id {
    Id::unique("caspar-attention-menus")
}

/// Whether an accessibility client (UI Automation on Windows) has asked for
/// the window's tree yet: Qt's `m_accessibleActive`, the gate on its sounds.
/// eframe turns AccessKit on at that same first request.
pub fn accessibility_active(ctx: &Context) -> bool {
    ctx.accesskit_node_builder(egui::accesskit_root_id(), |_| ())
        .is_some()
}

/// Queues `sound` to play after this frame, when Qt would play it: only once
/// [`accessibility_active`].
pub fn play(ctx: &Context, sound: SystemSound) {
    if accessibility_active(ctx) {
        ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<Vec<SystemSound>>(queue_id())
                .push(sound)
        });
    }
}

/// A message box with `icon` has just appeared (`QMessageBox::showEvent`).
pub fn message_box_shown(ctx: &Context, icon: Icon) {
    if let Some(sound) = SystemSound::for_message_box(icon) {
        play(ctx, sound);
    }
}

/// The sounds queued since the last call, in order.
pub fn take_sounds(ctx: &Context) -> Vec<SystemSound> {
    ctx.data_mut(|d| d.remove_temp::<Vec<SystemSound>>(queue_id()))
        .unwrap_or_default()
}

/// Queues "MenuPopup" for every menu that appeared this frame (a menu bar
/// menu, a context menu, a tool button's menu or a submenu), as each
/// `QMenu::popup` does. Combo box lists are not menus in Qt and stay silent:
/// their popup's role is a list box, not a menu.
/// Call once a frame, after everything is drawn. Allocates nothing while no
/// popup is up.
pub fn watch_menus(ctx: &Context) {
    // Only layers that drew something this pass: egui keeps an empty list for
    // every layer it has ever seen, so after the first popup every idle frame
    // would otherwise go through all of them.
    let menus: Vec<LayerId> = if accessibility_active(ctx) {
        let foreground: Vec<LayerId> = ctx.viewport(|v| {
            let widgets = &v.this_pass.widgets;
            widgets
                .layer_ids()
                .filter(|l| l.order == Order::Foreground && widgets.get_layer(*l).next().is_some())
                .collect()
        });
        foreground
            .into_iter()
            .filter(|l| role_of(ctx, l.id) == Some(Role::Menu))
            .collect()
    } else {
        Vec::new()
    };
    let before = ctx
        .data_mut(|d| d.remove_temp::<Vec<LayerId>>(menus_id()))
        .unwrap_or_default();
    if menus.is_empty() && before.is_empty() {
        return;
    }
    for _ in menus.iter().filter(|l| !before.contains(l)) {
        play(ctx, SystemSound::MenuPopup);
    }
    ctx.data_mut(|d| d.insert_temp(menus_id(), menus));
}

/// A drop-down list that is a `QComboBox` in the C++ client but is drawn
/// with an egui menu (`menu_button`, `Popup::menu`): call while its popup
/// `popup_id` is open. Its popup gets the list box role, as `egui::ComboBox`
/// gives its own, so it is read out as a list and [`watch_menus`] leaves it
/// silent, as Qt does for a combo box.
pub fn combo_list(ctx: &Context, popup_id: Id) {
    ctx.accesskit_node_builder(popup_id, |node| node.set_role(Role::ListBox));
}

/// A window that stands in for a `QMessageBox` (an `AlertMessage` to screen
/// readers): call inside the window while it shows the box's content, and
/// screen readers announce it as an alert dialog.
pub fn alert_window(ui: &egui::Ui) {
    ui.ctx()
        .accesskit_node_builder(ui.layer_id().id, |node| node.set_role(Role::AlertDialog));
}

/// [`combo_list`] for a `menu_button`'s popup, after the call that drew it.
pub fn combo_list_button<R>(ctx: &Context, menu: &egui::InnerResponse<Option<R>>) {
    if menu.inner.is_some() {
        combo_list(ctx, egui::Popup::default_response_id(&menu.response));
    }
}

/// The AccessKit role of the node `id` has this frame, if it has one.
fn role_of(ctx: &Context, id: Id) -> Option<Role> {
    if !ctx.has_accesskit_node(id) {
        return None;
    }
    ctx.accesskit_node_builder(id, |node| node.role())
}

/// `raise()` + `activateWindow()` on a dialog that is already open: the
/// egui window `id` comes to the front, and the client's OS window is
/// activated if another application has it.
pub fn raise_window(ctx: &Context, id: Id) {
    ctx.move_to_top(LayerId::new(Order::Middle, id));
    activate_main_window(ctx);
}

/// `activateWindow()` on the main window: activates the OS window when it is
/// not the active one. Unlike Qt's plain `SetForegroundWindow` (which lets
/// Windows flash the taskbar button instead when another application is in
/// front), winit's `focus_window` forces the window to the front on Windows
/// (a synthetic Alt press, then `SetForegroundWindow`). Call it only at the
/// operator's own click in the client, never from a moment that can happen
/// from behind (a remote trigger, a finished download).
pub fn activate_main_window(ctx: &Context) {
    if !ctx.input(|i| i.focused) {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Focus);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &Context, mut draw: impl FnMut(&mut egui::Ui)) {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| draw(ui));
        output.textures_delta.clear();
    }

    #[test]
    fn message_box_sounds_follow_qt_alert_sound() {
        use SystemSound::*;
        let cases = [
            (Icon::Information, Some(Asterisk)),
            (Icon::Warning, Some(Exclamation)),
            (Icon::Critical, Some(Hand)),
            (Icon::Question, None),
            (Icon::None, None),
            (Icon::Attention, None),
            (Icon::InformationPicture, None),
        ];
        for (icon, sound) in cases {
            assert_eq!(SystemSound::for_message_box(icon), sound, "{icon:?}");
        }
        assert_eq!(Asterisk.alias(), "SystemAsterisk");
        assert_eq!(Exclamation.alias(), "SystemExclamation");
        assert_eq!(Hand.alias(), "SystemHand");
        assert_eq!(MenuPopup.alias(), "MenuPopup");
    }

    #[test]
    fn nothing_plays_before_an_accessibility_client_asked() {
        let ctx = Context::default();
        frame(&ctx, |ui| message_box_shown(ui.ctx(), Icon::Warning));
        assert!(take_sounds(&ctx).is_empty());
        ctx.enable_accesskit();
        frame(&ctx, |ui| {
            assert!(accessibility_active(ui.ctx()));
            message_box_shown(ui.ctx(), Icon::Warning);
            message_box_shown(ui.ctx(), Icon::Question);
            message_box_shown(ui.ctx(), Icon::Information);
        });
        assert_eq!(
            take_sounds(&ctx),
            [SystemSound::Exclamation, SystemSound::Asterisk]
        );
        assert!(take_sounds(&ctx).is_empty());
    }

    /// Draws a button with a menu (open while `open`) and a combo box (its
    /// list open while `combo`), then watches the menus.
    fn menus_frame(ctx: &Context, open_menu: bool, open_sub: bool, open_combo: bool) {
        frame(ctx, |ui| {
            let menu_button = ui.button("Rundown");
            let menu_id = egui::Popup::default_response_id(&menu_button);
            if open_menu {
                egui::Popup::open_id(ui.ctx(), menu_id);
            }
            egui::Popup::menu(&menu_button).show(|ui| {
                ui.label("Play");
                if open_sub {
                    let sub = ui.button("Auto-Loop");
                    egui::Popup::from_response(&sub)
                        .kind(egui::PopupKind::Menu)
                        .id(sub.id.with("sub"))
                        .open(true)
                        .show(|ui| ui.label("Off"));
                }
            });
            let mut chosen = 0;
            let combo = egui::ComboBox::from_id_salt("day")
                .selected_text("Today")
                .show_ui(ui, |ui| ui.selectable_value(&mut chosen, 1, "Yesterday"));
            let list = combo.response.id.with("popup");
            if open_combo && !egui::Popup::is_id_open(ui.ctx(), list) {
                egui::Popup::open_id(ui.ctx(), list);
            }
            watch_menus(ui.ctx());
        });
    }

    #[test]
    fn every_menu_that_opens_plays_menu_popup_once() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        menus_frame(&ctx, false, false, false);
        assert!(take_sounds(&ctx).is_empty());
        // The popup is laid out in an invisible sizing pass first.
        for _ in 0..3 {
            menus_frame(&ctx, true, false, false);
        }
        assert_eq!(take_sounds(&ctx), [SystemSound::MenuPopup]);
        for _ in 0..3 {
            menus_frame(&ctx, false, true, false);
        }
        assert_eq!(take_sounds(&ctx), [SystemSound::MenuPopup], "the submenu");
        egui::Popup::close_all(&ctx);
        menus_frame(&ctx, false, false, false);
        menus_frame(&ctx, false, false, false);
        for _ in 0..3 {
            menus_frame(&ctx, true, false, false);
        }
        assert_eq!(take_sounds(&ctx), [SystemSound::MenuPopup], "again");
    }

    #[test]
    fn a_combo_list_is_not_a_menu() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        for _ in 0..4 {
            menus_frame(&ctx, false, false, true);
        }
        assert!(take_sounds(&ctx).is_empty());
    }

    #[test]
    fn menus_are_silent_until_an_accessibility_client_asked() {
        let ctx = Context::default();
        for _ in 0..3 {
            menus_frame(&ctx, true, false, false);
        }
        assert!(take_sounds(&ctx).is_empty());
    }

    #[test]
    fn activating_asks_the_os_only_when_another_window_is_active() {
        let ctx = Context::default();
        let commands = |focused: bool| {
            let input = egui::RawInput {
                focused,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| activate_main_window(ui.ctx()));
            out.textures_delta.clear();
            out.viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.commands.clone())
                .unwrap_or_default()
        };
        assert!(!commands(true).contains(&ViewportCommand::Focus));
        assert!(commands(false).contains(&ViewportCommand::Focus));
    }

    #[test]
    fn a_drop_down_drawn_as_a_menu_but_marked_a_combo_list_is_silent() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let draw = |open: bool| {
            frame(&ctx, |ui| {
                let menu = crate::menu::menu_button(ui, "\u{25be}", |ui| ui.label("NDI source"));
                if open && menu.inner.is_none() {
                    egui::Popup::open_id(
                        ui.ctx(),
                        egui::Popup::default_response_id(&menu.response),
                    );
                }
                combo_list_button(ui.ctx(), &menu);
                watch_menus(ui.ctx());
            })
        };
        for _ in 0..4 {
            draw(true);
        }
        assert!(take_sounds(&ctx).is_empty());
    }

    #[test]
    fn a_window_marked_an_alert_is_an_alert_dialog() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let roles = || {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::Window::new("Bug Report").show(ui.ctx(), |ui| {
                    ui.label("Collected to");
                    alert_window(ui);
                });
            });
            out.textures_delta.clear();
            let update = out
                .platform_output
                .accesskit_update
                .expect("accesskit is on");
            update
                .nodes
                .iter()
                .map(|(_, n)| n.role())
                .collect::<Vec<_>>()
        };
        roles();
        assert!(roles().contains(&Role::AlertDialog));
    }

    #[test]
    fn idle_frames_after_a_menu_find_no_menus() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        for _ in 0..3 {
            menus_frame(&ctx, true, false, false);
        }
        assert_eq!(take_sounds(&ctx), [SystemSound::MenuPopup]);
        egui::Popup::close_all(&ctx);
        for _ in 0..3 {
            menus_frame(&ctx, false, false, false);
        }
        let stored = ctx.data_mut(|d| d.get_temp::<Vec<LayerId>>(menus_id()));
        assert!(
            stored.is_none(),
            "nothing kept once the menu closed: {stored:?}"
        );
    }
}
