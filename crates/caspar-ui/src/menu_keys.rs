//! The menu bar by keyboard, as `QMenuBar` does it on Windows and Linux.
//!
//! In the C++ client, Alt pressed and released alone highlights the first
//! title of the menu bar (`SH_MenuBar_AltKeyNavigation`). Left and Right walk
//! the titles, Down, Up, Return, Enter and Space open the highlighted menu
//! with its first entry highlighted, and Esc or Alt leave. In an open menu
//! the arrows walk the entries (separators and switched-off entries are
//! skipped, the ends wrap), Right opens a submenu, Left closes it, Return
//! triggers the entry; Right on an entry with no submenu opens the next
//! title's menu and Left in a top-level menu the previous one; Esc closes the
//! menu and goes back to the highlighted title. After an entry is triggered
//! or the bar is left, the focus goes back where it was. Found by the
//! keyboard-only show (work item 358): the Rust window had none of this, so
//! File > Open Recent Rundown and File > Quit needed the mouse.
//!
//! egui already walks an open menu's entries and submenus with the arrows
//! ([`egui::containers::menu`]); this adds the Alt tap, the bar's own keys
//! and the moves between titles. [`MenuKeys::raw_input`] runs before egui
//! reads the input (`eframe::App::raw_input_hook`), because egui turns the
//! arrows into focus moves at the start of the pass. macOS has the native
//! menu bar, which the system drives by keyboard, so the window does not
//! call it there.

use eframe::egui::{self, Event, Id, Key, Modifiers, RawInput};

/// Where the keyboard is in the menu bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Not in the menu bar.
    Off,
    /// A title is highlighted, its menu closed.
    Bar(usize),
    /// A title's menu is open.
    Open(usize),
}

/// The keyboard state of the menu bar. One per window.
#[derive(Debug)]
pub struct MenuKeys {
    mode: Mode,
    /// Alt is down, and nothing else happened since it went down.
    alt_alone: bool,
    alt_down: bool,
    /// The titles' widget ids, as last drawn.
    titles: Vec<Id>,
    /// The submenu buttons drawn in the open menus on the last frame.
    submenus: Vec<Id>,
    /// Where the focus was before the bar took it.
    return_focus: Option<Id>,
    /// The main window's focus widget (crate::focus_return), for a bar
    /// that takes the keys after a menu opened with the mouse.
    main_focus: Option<Id>,
    /// A menu to open before the titles are drawn.
    open_request: Option<usize>,
    /// The menu was opened this frame or the last: egui needs a frame to
    /// show it before it can tell whether it closed.
    opened_at: u64,
    /// Highlight the first entry once the menu is past its first frame
    /// (egui lays a new popup out in a sizing pass that takes no keys).
    pending_down: Option<Event>,
    /// Keys the lit bar let go for and ignored: they may still be window
    /// shortcuts (QMenuBar overrides only Esc), but reach no widget.
    shortcut_only: Vec<(Key, Modifiers)>,
    /// The key just handled was passed on as shortcut-only.
    passed: bool,
}

impl Default for MenuKeys {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            alt_alone: false,
            alt_down: false,
            titles: Vec::new(),
            submenus: Vec::new(),
            return_focus: None,
            main_focus: None,
            open_request: None,
            opened_at: 0,
            pending_down: None,
            shortcut_only: Vec::new(),
            passed: false,
        }
    }
}

/// The popup id egui's `MenuButton` keeps its open state under.
/// (`Popup::default_response_id`: the button's id with "popup").
fn popup_of(title: Id) -> Id {
    title.with("popup")
}

impl MenuKeys {
    /// Where the keyboard is.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The title to draw highlighted for the keyboard, if any.
    pub fn highlighted(&self) -> Option<usize> {
        match self.mode {
            Mode::Off => None,
            Mode::Bar(i) | Mode::Open(i) => Some(i),
        }
    }

    /// Whether the bar has the keyboard (the window's shortcuts stop, as
    /// `QMenuBar` grabs the keyboard in its keyboard mode).
    pub fn active(&self) -> bool {
        self.mode != Mode::Off
    }

    /// Reads (and changes) one frame's input before egui does. `blocked`:
    /// a modal dialog is up or the window has no focus, so the bar is not
    /// reachable (a Qt dialog is its own window).
    pub fn raw_input(&mut self, ctx: &egui::Context, raw: &mut RawInput, blocked: bool) {
        if blocked {
            if self.mode != Mode::Off {
                self.leave(ctx, false);
            }
            self.alt_alone = false;
            return;
        }
        let mut out = Vec::with_capacity(raw.events.len() + 1);
        if matches!(self.mode, Mode::Open(_)) && ctx.cumulative_pass_nr() > self.opened_at {
            // egui focuses a menu's first entry when Down comes with the
            // focus on the menu's own button.
            if let Some(down) = self.pending_down.take() {
                out.push(down);
            }
        }
        // The text egui sends right after a key press the bar took is the
        // same press: it is not delivered either (paired by order).
        let mut swallow_text = false;
        for event in std::mem::take(&mut raw.events) {
            if let Event::Text(_) = &event {
                if std::mem::take(&mut swallow_text) {
                    continue;
                }
            } else if !matches!(event, Event::Key { pressed: false, .. }) {
                swallow_text = false;
            }
            match &event {
                egui::Event::ModifiersChanged(m) => {
                    let alt_only = m.alt && !m.ctrl && !m.shift && !m.mac_cmd && !m.command;
                    if alt_only && !self.alt_down {
                        self.alt_down = true;
                        self.alt_alone = true;
                    } else if !m.alt && self.alt_down {
                        self.alt_down = false;
                        if std::mem::take(&mut self.alt_alone) && !m.any() {
                            self.alt_tap(ctx);
                        }
                    } else if m.alt {
                        // Alt with another modifier: Alt+Shift, Ctrl+Alt.
                        self.alt_alone = false;
                    }
                    out.push(event);
                }
                // eframe reports a modifier going down as its own key too;
                // the change of modifiers above is what counts for those.
                egui::Event::Key { key, .. } if is_modifier(*key) => out.push(event),
                egui::Event::Key { pressed: true, .. }
                | egui::Event::Text(_)
                | egui::Event::PointerButton { pressed: true, .. }
                | egui::Event::MouseWheel { .. } => {
                    self.alt_alone = false;
                    if matches!(event, Event::PointerButton { .. }) && self.mode != Mode::Off {
                        // A click goes where it was meant; the bar lets go.
                        self.mode = Mode::Off;
                        self.return_focus = None;
                    }
                    if let Event::Key { key, modifiers, .. } = &event {
                        if self.key(ctx, *key, *modifiers, &mut out, &event) {
                            swallow_text = true;
                            continue;
                        }
                        if std::mem::take(&mut self.passed) {
                            // Its text is the bar's too (QMenuBar ignores
                            // it: no mnemonics in the C++ titles).
                            swallow_text = true;
                        }
                    }
                    out.push(event);
                }
                _ => out.push(event),
            }
        }
        raw.events = out;
    }

    /// The key presses passed on this frame for the window shortcuts only:
    /// one the shortcut map does not take must not reach a widget.
    pub fn take_shortcut_only(&mut self) -> Vec<(Key, Modifiers)> {
        std::mem::take(&mut self.shortcut_only)
    }

    fn alt_tap(&mut self, ctx: &egui::Context) {
        if self.titles.is_empty() {
            return;
        }
        match self.mode {
            Mode::Off => {
                // A popup of a widget (a combo box list) is not the bar's.
                if egui::Popup::is_any_open(ctx) || caspar_widgets::combo_list_open(ctx) {
                    return;
                }
                self.return_focus = ctx.memory(|m| m.focused());
                self.mode = Mode::Bar(0);
                self.focus_title(ctx, 0);
            }
            Mode::Bar(_) | Mode::Open(_) => self.leave(ctx, true),
        }
    }

    /// The main window's focus widget as last seen: where the keys go back
    /// to when the bar lets go of a menu opened with the mouse.
    pub fn set_main_focus(&mut self, id: Option<Id>) {
        self.main_focus = id;
    }

    /// The widget the bar gives the keys back to when it lets go: what Qt
    /// calls the focus widget while the bar has the keyboard.
    pub fn return_focus(&self) -> Option<Id> {
        self.return_focus
    }

    /// One key press while the bar may have the keyboard. True: the key is
    /// the bar's, egui does not see it.
    fn key(
        &mut self,
        ctx: &egui::Context,
        key: Key,
        modifiers: Modifiers,
        out: &mut Vec<Event>,
        event: &Event,
    ) -> bool {
        let count = self.titles.len();
        if count == 0 {
            return false;
        }
        match self.mode {
            Mode::Off => {
                // Esc in a menu bar menu opened with the mouse: QMenu puts
                // the bar into keyboard mode (`setCurrentAction(menuAction)`,
                // `setKeyboardMode(true)`), so the title stays lit with the
                // keys and the next Esc is the bar's (a ShortcutOverride),
                // not the window's. A submenu's Esc is the submenu's own.
                if key != Key::Escape || modifiers.any() {
                    return false;
                }
                let Some(i) = self.titles.iter().position(|t| {
                    let popup = popup_of(*t);
                    egui::Popup::is_id_open(ctx, popup)
                        && egui::containers::menu::MenuState::from_id(ctx, popup, |s| {
                            s.open_item.is_none()
                        })
                }) else {
                    return false;
                };
                egui::Popup::close_all(ctx);
                self.return_focus = ctx
                    .memory(|m| m.focused())
                    .filter(|f| !self.titles.contains(f))
                    .or(self.main_focus);
                self.mode = Mode::Bar(i);
                self.focus_title(ctx, i);
                true
            }
            Mode::Bar(i) => {
                if modifiers.any() && !modifiers.shift_only() {
                    self.leave(ctx, true);
                    return false;
                }
                match key {
                    Key::ArrowLeft => self.bar_move(ctx, (i + count - 1) % count),
                    Key::ArrowRight => self.bar_move(ctx, (i + 1) % count),
                    Key::ArrowDown | Key::ArrowUp | Key::Enter | Key::Space => {
                        self.open(ctx, i);
                        self.pending_down = Some(down(event));
                    }
                    Key::Escape => self.leave(ctx, true),
                    // QMenuBar: any other key leaves the bar and reaches no
                    // widget. Its ShortcutOverride takes only Esc, so a
                    // window shortcut (F2) still fires: the key goes on for
                    // the shortcut map alone (`take_shortcut_only`).
                    _ => {
                        self.leave(ctx, true);
                        self.shortcut_only.push((key, modifiers));
                        self.passed = true;
                        return false;
                    }
                }
                true
            }
            Mode::Open(i) => {
                let focused = ctx.memory(|m| m.focused());
                let in_top = focused.is_some_and(|f| self.in_menu_of(ctx, f, i));
                match key {
                    Key::Escape => {
                        if in_top || focused.is_none() {
                            // Back to the highlighted title.
                            egui::Popup::close_all(ctx);
                            self.mode = Mode::Bar(i);
                            self.focus_title(ctx, i);
                        } else {
                            // In a submenu: QMenu closes that one only, as
                            // Left does (egui closes every popup on Esc).
                            let mut left = down(event);
                            if let Event::Key { key, .. } = &mut left {
                                *key = Key::ArrowLeft;
                            }
                            out.push(left);
                        }
                        true
                    }
                    Key::ArrowRight
                        if in_top && !focused.is_some_and(|f| self.submenus.contains(&f)) =>
                    {
                        let next = (i + 1) % count;
                        self.open(ctx, next);
                        self.pending_down = Some(down(event));
                        true
                    }
                    Key::ArrowLeft if in_top => {
                        let previous = (i + count - 1) % count;
                        self.open(ctx, previous);
                        self.pending_down = Some(down(event));
                        true
                    }
                    _ => false,
                }
            }
        }
    }

    fn bar_move(&mut self, ctx: &egui::Context, index: usize) {
        self.mode = Mode::Bar(index);
        self.focus_title(ctx, index);
    }

    fn open(&mut self, ctx: &egui::Context, index: usize) {
        egui::Popup::close_all(ctx);
        self.mode = Mode::Open(index);
        self.open_request = Some(index);
        self.opened_at = ctx.cumulative_pass_nr();
        self.focus_title(ctx, index);
        // The frame after this one highlights the first entry.
        ctx.request_repaint();
    }

    fn focus_title(&self, ctx: &egui::Context, index: usize) {
        if let Some(id) = self.titles.get(index) {
            ctx.memory_mut(|m| m.request_focus(*id));
        }
    }

    /// Whether `widget` is an entry of title `index`'s own menu (not one of
    /// its submenus).
    fn in_menu_of(&self, ctx: &egui::Context, widget: Id, index: usize) -> bool {
        let Some(title) = self.titles.get(index) else {
            return false;
        };
        let popup = popup_of(*title);
        ctx.read_response(widget)
            .is_some_and(|r| r.layer_id.id == popup)
    }

    fn leave(&mut self, ctx: &egui::Context, restore: bool) {
        if matches!(self.mode, Mode::Open(_)) {
            egui::Popup::close_all(ctx);
        }
        self.mode = Mode::Off;
        self.open_request = None;
        self.pending_down = None;
        let back = self.return_focus.take();
        ctx.memory_mut(|m| match (restore, back) {
            (true, Some(id)) => m.request_focus(id),
            _ => {
                if let Some(focused) = m.focused() {
                    if self.titles.contains(&focused) {
                        m.surrender_focus(focused);
                    }
                }
            }
        });
    }

    /// Before the titles are drawn: opens the menu asked for.
    pub fn before_bar(&mut self, ctx: &egui::Context) {
        if let Some(index) = self.open_request.take() {
            if let Some(title) = self.titles.get(index) {
                egui::Popup::open_id(ctx, popup_of(*title));
            }
        }
        self.submenus.clear();
    }

    /// A submenu button drawn in an open menu this frame.
    pub fn submenu_button(&mut self, id: Id) {
        self.submenus.push(id);
    }

    /// After the titles are drawn: their ids, and whether the open menu
    /// closed (an entry was triggered, or egui closed it).
    pub fn after_bar(&mut self, ctx: &egui::Context, titles: Vec<Id>, fired: bool) {
        self.titles = titles;
        if let Mode::Open(i) = self.mode {
            let open = self
                .titles
                .get(i)
                .is_some_and(|t| egui::Popup::is_id_open(ctx, popup_of(*t)));
            let settling =
                self.pending_down.is_some() || ctx.cumulative_pass_nr() <= self.opened_at + 1;
            if fired || (!open && !settling) {
                self.leave(ctx, true);
            }
        }
        if let Mode::Bar(i) = self.mode {
            // The focus went elsewhere (a click the bar did not see).
            let title = self.titles.get(i).copied();
            if title.is_some() && ctx.memory(|m| m.focused()) != title {
                self.mode = Mode::Off;
                self.return_focus = None;
            }
        }
    }
}

fn is_modifier(key: Key) -> bool {
    matches!(
        key,
        Key::ShiftLeft
            | Key::ShiftRight
            | Key::ControlLeft
            | Key::ControlRight
            | Key::AltLeft
            | Key::AltRight
            | Key::SuperLeft
            | Key::SuperRight
    )
}

/// `event` as an ArrowDown press with no modifiers.
fn down(event: &Event) -> Event {
    match event {
        egui::Event::Key {
            physical_key,
            repeat,
            ..
        } => Event::Key {
            key: Key::ArrowDown,
            physical_key: *physical_key,
            pressed: true,
            repeat: *repeat,
            modifiers: Modifiers::NONE,
        },
        other => other.clone(),
    }
}
