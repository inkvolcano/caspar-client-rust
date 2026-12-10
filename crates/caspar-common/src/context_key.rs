//! Context menus opened from the keyboard, as Qt opens them (work item 423).
//!
//! In the C++ client the Menu key (and on Windows Shift+F10) gives the
//! focused widget a keyboard `QContextMenuEvent` (`QWidgetWindow::
//! handleContextMenuEvent`): the widget then shows the menu a right click
//! shows, with its top left corner at the centre of the widget's
//! `ImCursorRectangle`. For a tree that is the centre of the current row
//! (`QAbstractItemView::inputMethodQuery` gives `visualRect(currentIndex())`,
//! the first row once the view has had the focus), for a text field the
//! centre of the text cursor, for any other widget the centre of the widget.
//! Which keys do it depends on the system (Qt 6.4 platform plugins):
//!
//! - X11 and Wayland: the Menu key (`QXcbKeyboard::handleKeyEvent`,
//!   `QWaylandInputDevice`). Shift+F10 is an ordinary key.
//! - Windows: the Menu key and Shift+F10, which `QWindowsKeyMapper` hands to
//!   Windows (no key event) unless a shortcut uses Shift+F10, and Windows
//!   answers with `WM_CONTEXTMENU`.
//! - macOS: neither (the Cocoa plugin makes no keyboard context menu event).
//!
//! The menu opens with nothing highlighted; Down highlights the first
//! enabled entry and Up the last, both wrap round and skip disabled entries,
//! Return runs the highlighted one, and Esc closes the menu and leaves the
//! keyboard with the widget (all checked against Qt 6.4, see
//! docs/parity/context-menu-keys.md).
//!
//! [`show`] draws such a menu for a widget of a panel; [`ContextMenus`] is
//! the window's egui plugin that turns Shift+F10 into the Menu key on
//! Windows and gives every text field Qt's standard edit menu
//! ([`crate::text_menu`]).

use egui::containers::menu::menu_style;
use egui::{
    Align, Context, Event, Id, InnerResponse, Key, Layout, Modifiers, Popup, PopupAnchor,
    PopupKind, Pos2, RectAlign, Ui,
};

/// The systems whose keys differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// X11 or Wayland: the Menu key.
    Linux,
    /// The Menu key and Shift+F10.
    Windows,
    /// No key opens a context menu.
    MacOs,
}

impl Platform {
    /// The system this build runs on.
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

fn platform_id() -> Id {
    Id::NULL.with("caspar-context-key-platform")
}

/// The system whose keys `ctx` follows: [`Platform::current`] unless a test
/// set another with [`set_platform`].
pub fn platform(ctx: &Context) -> Platform {
    ctx.data(|d| d.get_temp(platform_id()))
        .unwrap_or_else(Platform::current)
}

/// Makes `ctx` follow the keys of `platform` (tests of the other systems).
pub fn set_platform(ctx: &Context, platform: Platform) {
    ctx.data_mut(|d| d.insert_temp(platform_id(), platform));
}

/// Shift+F10 on Windows: unless a shortcut of the window uses it, the key
/// press becomes the Menu key, as Windows turns it into `WM_CONTEXTMENU`
/// and Qt sees no key at all. Its release goes the same way.
pub fn translate_shift_f10(events: &mut [Event], platform: Platform, shift_f10_bound: bool) {
    if platform != Platform::Windows || shift_f10_bound {
        return;
    }
    for event in events {
        if let Event::Key { key, modifiers, .. } = event {
            if *key == Key::F10
                && modifiers.shift
                && !modifiers.ctrl
                && !modifiers.alt
                && !modifiers.command
            {
                *key = Key::Menu;
                *modifiers = Modifiers::NONE;
            }
        }
    }
}

/// Whether a key that opens a context menu was pressed this frame.
pub fn pressed(ctx: &Context) -> bool {
    platform(ctx) != Platform::MacOs
        && ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Key {
                        key: Key::Menu,
                        pressed: true,
                        ..
                    }
                )
            })
        })
}

/// Whether the key opens `owner`'s context menu this frame: it was
/// pressed, `owner` has the keyboard and `ui` is enabled
/// (`QWidgetWindow::handleContextMenuEvent` skips a disabled widget).
pub fn opens(ui: &Ui, owner: Id) -> bool {
    ui.is_enabled() && pressed(ui.ctx()) && ui.memory(|m| m.has_focus(owner))
}

/// Where Qt puts a keyboard context menu of a widget with no cursor of its
/// own: the centre of the widget (`QWidget::inputMethodQuery`'s
/// `QRect(width() / 2, 0, 1, height())`).
pub fn widget_point(rect: egui::Rect) -> Pos2 {
    egui::pos2(
        (rect.left() + rect.width() / 2.0).floor(),
        rect.center().y.floor(),
    )
}

/// Where Qt puts a keyboard context menu of a tree or list: the centre of
/// the current row (`visualRect(currentIndex())`), the first row when there
/// is no current one, the centre of the view when it has no rows.
pub fn row_point(current: Option<egui::Rect>, first: Option<egui::Rect>, view: egui::Rect) -> Pos2 {
    match current.or(first) {
        Some(row) => egui::pos2(row.center().x.floor(), row.center().y.floor()),
        None => widget_point(view),
    }
}

/// The context menu of `owner` opened from the keyboard: `open` when
/// [`opens`] said so this frame, at `at` (its top left corner, moved to
/// fit the screen as `QMenu::popup` does). Call it every frame, as egui
/// closes a popup that was not drawn. While the menu is up `owner` gives up
/// the keyboard, so the arrows move in the menu and not in the widget
/// (a `QMenu` grabs the keyboard); when it closes and nothing else took the
/// focus, `owner` has it again.
pub fn show<R>(
    ui: &Ui,
    owner: Id,
    open: bool,
    at: Pos2,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    show_for(ui, owner, owner, open, at, add_contents)
}

/// [`show`] for a menu that belongs to `owner` (a tab bar) while the focus
/// is on one of its parts, `focused` (a tab), which gets it back.
pub fn show_for<R>(
    ui: &Ui,
    owner: Id,
    focused: Id,
    open: bool,
    at: Pos2,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    let ctx = ui.ctx();
    let id = menu_id(owner);
    let back = id.with("focus-back");
    if open {
        ctx.data_mut(|d| {
            d.insert_temp(id, at);
            d.insert_temp(back, (focused, false));
        });
        ctx.memory_mut(|m| m.surrender_focus(focused));
        Popup::open_id(ctx, id);
    }
    // Focus goes back a frame after the menu closed, so that an entry that
    // moved the focus on purpose keeps it.
    if let Some((widget, true)) = ctx.data(|d| d.get_temp::<(Id, bool)>(back)) {
        ctx.data_mut(|d| d.remove::<(Id, bool)>(back));
        if ctx.memory(|m| m.focused().is_none()) {
            ctx.memory_mut(|m| m.request_focus(widget));
        }
    }
    if !Popup::is_id_open(ctx, id) {
        return None;
    }
    let at = ctx.data(|d| d.get_temp::<Pos2>(id)).unwrap_or(at);
    let shown = popup(ctx, id, focused, at, ui.layer_id()).show(add_contents);
    if !Popup::is_id_open(ctx, id) || shown.is_none() {
        ctx.data_mut(|d| {
            if let Some((widget, _)) = d.get_temp::<(Id, bool)>(back) {
                d.insert_temp(back, (widget, true));
            }
        });
    }
    shown
}

/// Whether `owner`'s keyboard context menu is up.
pub fn is_open(ctx: &Context, owner: Id) -> bool {
    Popup::is_id_open(ctx, menu_id(owner))
}

/// Where `owner`'s keyboard context menu is on screen (after its first,
/// sizing, frame).
pub fn menu_rect(ctx: &Context, owner: Id) -> Option<egui::Rect> {
    ctx.memory(|m| m.area_rect(menu_id(owner)))
}

fn menu_id(owner: Id) -> Id {
    owner.with("caspar-context-key")
}

/// A menu popup at `at` as egui draws a context menu.
pub(crate) fn popup<'a>(
    ctx: &Context,
    id: Id,
    owner: Id,
    at: Pos2,
    layer: egui::LayerId,
) -> Popup<'a> {
    Popup::new(id, ctx.clone(), PopupAnchor::Position(at), layer)
        .kind(PopupKind::Menu)
        .layout(Layout::top_down_justified(Align::Min))
        .style(menu_style)
        .gap(0.0)
        .align(RectAlign::BOTTOM_START)
        .anchor_widget(owner)
        .open_memory(None)
}

/// The keys of the window that change what the keyboard context menus do.
/// Qt's `hasShortcutForKeySequence`: an enabled shortcut whose context
/// admits it (a window shortcut of the active window, an application one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bound {
    /// Shift+F10 is a shortcut: on Windows it is then no menu key.
    pub shift_f10: bool,
    /// The standard edit keys a shortcut uses: the text field menu leaves
    /// their key out of the entry (`ACCEL_KEY` in `qlineedit.cpp`). In the
    /// C++ client Undo (Ctrl+Z) and Redo (Ctrl+Y) are Edit menu actions,
    /// enabled while the rundown can undo or redo.
    pub undo: bool,
    /// Redo's key (Ctrl+Y on Windows, Ctrl+Shift+Z on X11).
    pub redo: bool,
    /// Ctrl+X.
    pub cut: bool,
    /// Ctrl+C.
    pub copy: bool,
    /// Ctrl+V.
    pub paste: bool,
    /// Ctrl+A.
    pub select_all: bool,
}

fn bound_id() -> Id {
    Id::NULL.with("caspar-context-key-bound")
}

/// The window tells which keys its shortcuts use now.
pub fn set_bound(ctx: &Context, bound: Bound) {
    ctx.data_mut(|d| d.insert_temp(bound_id(), bound));
}

/// What [`set_bound`] said last (nothing bound when it was never called).
pub fn bound(ctx: &Context) -> Bound {
    ctx.data(|d| d.get_temp(bound_id())).unwrap_or_default()
}

/// The window's egui plugin: Shift+F10 on Windows (see
/// [`translate_shift_f10`]) and the standard edit menu of every text field
/// ([`crate::text_menu`]). `clipboard` reads the system clipboard's text,
/// for Paste. The window also calls [`end_frame`] at the end of each frame:
/// the menu is drawn there, as egui must not make widgets inside a plugin's
/// own hooks (it asks every plugin about the widget under the pointer).
pub struct ContextMenus {
    text: Shared,
}

type Shared = std::sync::Arc<std::sync::Mutex<crate::text_menu::TextMenu>>;

fn shared_id() -> Id {
    Id::NULL.with("caspar-context-menus")
}

impl ContextMenus {
    /// The plugin, reading the clipboard with `clipboard`.
    pub fn new(clipboard: impl Fn() -> String + Send + Sync + 'static) -> Self {
        Self {
            text: std::sync::Arc::new(std::sync::Mutex::new(crate::text_menu::TextMenu::new(
                Box::new(clipboard),
            ))),
        }
    }
}

impl egui::Plugin for ContextMenus {
    fn debug_name(&self) -> &'static str {
        "caspar context menus"
    }

    fn setup(&mut self, ctx: &Context) {
        let shared = self.text.clone();
        ctx.data_mut(|d| d.insert_temp(shared_id(), shared));
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        translate_shift_f10(&mut input.events, platform(ctx), bound(ctx).shift_f10);
        if let Ok(mut text) = self.text.lock() {
            text.input_hook(ctx, input);
        }
    }
}

/// The end of the window's frame: opens and draws the text field menu of
/// [`ContextMenus`] (nothing when the plugin is not installed).
pub fn end_frame(ui: &mut Ui) {
    let shared = ui.ctx().data(|d| d.get_temp::<Shared>(shared_id()));
    if let Some(shared) = shared {
        if let Ok(mut text) = shared.lock() {
            text.end_pass(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn shift_f10_is_the_menu_key_on_windows_only() {
        let original = vec![
            key(Key::F10, Modifiers::SHIFT, true),
            key(Key::F10, Modifiers::SHIFT, false),
            key(Key::F10, Modifiers::NONE, true),
            key(Key::F10, Modifiers::SHIFT | Modifiers::CTRL, true),
        ];
        let mut events = original.clone();
        translate_shift_f10(&mut events, Platform::Windows, false);
        assert_eq!(events[0], key(Key::Menu, Modifiers::NONE, true));
        assert_eq!(events[1], key(Key::Menu, Modifiers::NONE, false));
        assert_eq!(events[2..], original[2..], "F10 and Ctrl+Shift+F10 stay");
        for (platform, bound) in [
            (Platform::Linux, false),
            (Platform::MacOs, false),
            (Platform::Windows, true),
        ] {
            let mut events = original.clone();
            translate_shift_f10(&mut events, platform, bound);
            assert_eq!(events, original, "{platform:?} bound={bound}");
        }
    }

    #[test]
    fn no_key_opens_a_menu_on_macos() {
        let ctx = Context::default();
        for (platform, expected) in [
            (Platform::Linux, true),
            (Platform::Windows, true),
            (Platform::MacOs, false),
        ] {
            set_platform(&ctx, platform);
            let input = egui::RawInput {
                events: vec![key(Key::Menu, Modifiers::NONE, true)],
                ..Default::default()
            };
            let mut seen = false;
            let mut out = ctx.run_ui(input, |ui| seen = pressed(ui.ctx()));
            out.textures_delta.clear();
            assert_eq!(seen, expected, "{platform:?}");
        }
    }

    #[test]
    fn menus_open_where_qt_opens_them() {
        let view = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(579.0, 173.0));
        // Measured in Qt 6.4: a 578 x 173 tree opens at (280, 37) for a
        // 562 x 15 row at y 30 of its viewport; with no rows, the centre.
        let row = egui::Rect::from_min_size(egui::pos2(10.0, 50.0), egui::vec2(562.0, 15.0));
        assert_eq!(row_point(Some(row), None, view), egui::pos2(291.0, 57.0));
        assert_eq!(row_point(None, Some(row), view), egui::pos2(291.0, 57.0));
        assert_eq!(row_point(None, None, view), egui::pos2(299.0, 106.0));
    }
}
