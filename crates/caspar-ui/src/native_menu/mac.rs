//! The native bar on screen, with `muda` (macOS only).
//!
//! Built once from [`NativeBar`]; each frame [`NativeMenu::sync`] applies the
//! entries' [`ItemState`]s where they changed, and [`NativeMenu::fired`]
//! hands back what the operator chose. Quit is the client's own Quit (the
//! close request with its unsaved-changes prompt), never `terminate:`.

use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver};

use eframe::egui::{self, Key, KeyboardShortcut};
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

use super::{command_of, item_id, item_states, AppItem, Inputs, ItemState, NativeBar};
use crate::menu::{Command, Entry};

/// A native entry the window changes.
enum Item {
    Plain(MenuItem),
    Check(CheckMenuItem),
}

impl Item {
    fn apply(&self, old: Option<&ItemState>, new: &ItemState) {
        let label = old.is_none_or(|o| o.label != new.label);
        let enabled = old.is_none_or(|o| o.enabled != new.enabled);
        let shortcut = old.is_none_or(|o| o.shortcut != new.shortcut);
        let checked = old.is_none_or(|o| o.checked != new.checked);
        let accel = new.shortcut.and_then(accelerator);
        match self {
            Item::Plain(item) => {
                if label {
                    item.set_text(&new.label);
                }
                if enabled {
                    item.set_enabled(new.enabled);
                }
                if shortcut {
                    let _ = item.set_accelerator(accel);
                }
            }
            Item::Check(item) => {
                if label {
                    item.set_text(&new.label);
                }
                if enabled {
                    item.set_enabled(new.enabled);
                }
                if checked {
                    item.set_checked(new.checked.unwrap_or(false));
                }
                if shortcut {
                    let _ = item.set_accelerator(accel);
                }
            }
        }
    }
}

/// An egui shortcut as a key equivalent: egui's command key is Cmd.
pub fn accelerator(shortcut: KeyboardShortcut) -> Option<Accelerator> {
    let code = match shortcut.logical_key {
        Key::A => Code::KeyA,
        Key::C => Code::KeyC,
        Key::F => Code::KeyF,
        Key::H => Code::KeyH,
        Key::L => Code::KeyL,
        Key::N => Code::KeyN,
        Key::O => Code::KeyO,
        Key::Q => Code::KeyQ,
        Key::R => Code::KeyR,
        Key::S => Code::KeyS,
        Key::V => Code::KeyV,
        Key::W => Code::KeyW,
        Key::Y => Code::KeyY,
        Key::Z => Code::KeyZ,
        Key::Comma => Code::Comma,
        Key::Backslash => Code::Backslash,
        Key::Home => Code::Home,
        Key::End => Code::End,
        Key::Insert => Code::Insert,
        _ => return None,
    };
    let m = shortcut.modifiers;
    let mut mods = Modifiers::empty();
    if m.command || m.mac_cmd {
        mods |= Modifiers::SUPER;
    }
    if m.shift {
        mods |= Modifiers::SHIFT;
    }
    if m.alt {
        mods |= Modifiers::ALT;
    }
    if m.ctrl && !m.command {
        mods |= Modifiers::CONTROL;
    }
    Some(Accelerator::new(Some(mods), code))
}

/// The bar on screen.
pub struct NativeMenu {
    bar: NativeBar,
    menu: Menu,
    /// Every entry of each command ("Collect a Bug Report..." is in two
    /// menus).
    items: BTreeMap<Command, Vec<Item>>,
    shown: BTreeMap<Command, ItemState>,
    open_recent: Option<Submenu>,
    recent: Vec<String>,
    submenus: Vec<Submenu>,
    modal: bool,
    events: Receiver<String>,
}

impl NativeMenu {
    /// Builds the bar. `ctx` is woken when an entry is chosen.
    pub fn new(bar: NativeBar, ctx: Option<egui::Context>) -> muda::Result<Self> {
        let (sender, events) = channel();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let _ = sender.send(event.id.0.clone());
            if let Some(ctx) = &ctx {
                ctx.request_repaint();
            }
        }));
        let menu = Menu::new();
        let mut this = Self {
            bar,
            menu,
            items: BTreeMap::new(),
            shown: BTreeMap::new(),
            open_recent: None,
            recent: Vec::new(),
            submenus: Vec::new(),
            modal: false,
            events,
        };
        let app = Submenu::new(crate::shell::APPLICATION_NAME, true);
        for item in this.bar.app_menu.clone() {
            match item {
                AppItem::Merged { label, command, .. } => {
                    let entry = MenuItem::with_id(item_id(command), label, true, None);
                    app.append(&entry)?;
                    this.items
                        .entry(command)
                        .or_default()
                        .push(Item::Plain(entry));
                }
                AppItem::Separator => app.append(&PredefinedMenuItem::separator())?,
                AppItem::Services => app.append(&PredefinedMenuItem::services(None))?,
                AppItem::Hide(label) => app.append(&PredefinedMenuItem::hide(Some(&label)))?,
                AppItem::HideOthers => app.append(&PredefinedMenuItem::hide_others(None))?,
                AppItem::ShowAll => app.append(&PredefinedMenuItem::show_all(None))?,
            }
        }
        this.menu.append(&app)?;
        for menu in this.bar.menus.clone() {
            let sub = Submenu::new(menu.title, true);
            this.fill(&sub, &menu.entries)?;
            this.menu.append(&sub)?;
            this.submenus.push(sub);
        }
        Ok(this)
    }

    fn fill(&mut self, into: &Submenu, entries: &[Entry]) -> muda::Result<()> {
        for entry in entries {
            match entry {
                Entry::Separator => into.append(&PredefinedMenuItem::separator())?,
                Entry::Submenu { label, entries } => {
                    let sub = Submenu::new(*label, true);
                    self.fill(&sub, entries)?;
                    into.append(&sub)?;
                }
                Entry::OpenRecent => {
                    let sub = Submenu::new("Open Recent Rundown", true);
                    into.append(&sub)?;
                    self.open_recent = Some(sub);
                }
                Entry::Action {
                    label,
                    command,
                    checkable,
                    ..
                } => {
                    let item = if *checkable {
                        let check =
                            CheckMenuItem::with_id(item_id(*command), label, true, false, None);
                        into.append(&check)?;
                        Item::Check(check)
                    } else {
                        let plain = MenuItem::with_id(item_id(*command), label, true, None);
                        into.append(&plain)?;
                        Item::Plain(plain)
                    };
                    self.items.entry(*command).or_default().push(item);
                }
            }
        }
        Ok(())
    }

    /// Makes it the application's bar (after the window exists, so it
    /// replaces winit's default one, whose Quit is `terminate:`).
    pub fn install(&self) {
        self.menu.init_for_nsapp();
    }

    /// Applies this frame's states, and the recent rundowns when they changed
    /// (`openRecentMenuHovered`).
    pub fn sync(&mut self, inputs: &Inputs<'_>, recent: &[String]) {
        let states = item_states(&self.bar, inputs);
        for (command, state) in &states {
            if self.shown.get(command) == Some(state) {
                continue;
            }
            for item in self.items.get(command).into_iter().flatten() {
                item.apply(self.shown.get(command), state);
            }
        }
        self.shown = states;
        if self.modal != inputs.modal {
            self.modal = inputs.modal;
            for sub in &self.submenus {
                sub.set_enabled(!inputs.modal);
            }
        }
        if recent != self.recent.as_slice() {
            self.recent = recent.to_vec();
            if let Some(sub) = &self.open_recent {
                while sub.remove_at(0).is_some() {}
                for (i, path) in recent.iter().enumerate() {
                    let _ = sub.append(&MenuItem::with_id(
                        item_id(Command::OpenRecent(i)),
                        path,
                        true,
                        None,
                    ));
                }
                if !recent.is_empty() {
                    let _ = sub.append(&PredefinedMenuItem::separator());
                    let _ = sub.append(&MenuItem::with_id(
                        item_id(Command::ClearOpenRecent),
                        "Clear Menu",
                        true,
                        None,
                    ));
                }
            }
        }
    }

    /// What was chosen since the last call.
    pub fn fired(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        while let Ok(id) = self.events.try_recv() {
            if let Some(command) = command_of(&id, &self.bar, self.recent.len()) {
                // AppKit has already flipped a check item's tick; the next
                // sync puts the real state back even if it did not change.
                self.shown.remove(&command);
                out.push(command);
            }
        }
        out
    }

    /// The bar's top-level titles, the application menu first (for tests).
    pub fn titles(&self) -> Vec<String> {
        self.menu
            .items()
            .iter()
            .filter_map(|i| i.as_submenu().map(|s| s.text()))
            .collect()
    }

    /// A command entry's text, enabling and key equivalent (for tests).
    pub fn entry(&self, command: Command) -> Option<(String, bool, bool)> {
        self.items
            .get(&command)
            .and_then(|items| items.first())
            .map(|item| match item {
                Item::Plain(i) => (
                    i.text(),
                    i.is_enabled(),
                    self.shown
                        .get(&command)
                        .is_some_and(|s| s.shortcut.is_some()),
                ),
                Item::Check(i) => (
                    i.text(),
                    i.is_enabled(),
                    self.shown
                        .get(&command)
                        .is_some_and(|s| s.shortcut.is_some()),
                ),
            })
    }
}
