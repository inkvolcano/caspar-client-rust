//! `&` mnemonics as Qt reads, draws and answers them (work item 422).
//!
//! A Qt text such as `&OK` is drawn as "OK" with the O underlined, and
//! Alt+O presses the button (`QKeySequence::mnemonic`, a window shortcut).
//! The C++ client's own mnemonics are few (docs/parity/mnemonics.md): the
//! `.ui` files' `&OK` buttons, Settings' `&Delete Now!`, the Activity
//! menu's "Big & Bold Mode" (an `&` before a space: Space is its mnemonic),
//! and the standard buttons Qt names with `&` (`&Yes`, `N&o to All`, the
//! GNOME `&OK`). Texts that come from the operator are read the same way:
//! a rundown tab named "A&B Show.xml" shows "AB Show.xml" with B underlined
//! and Alt+B selects it, and an Open Recent path with `&` gets a mnemonic.
//!
//! What each platform does (Qt 6, checked by oracle/mnemonics):
//! - Linux (Fusion): underlines always drawn; Alt+letter works.
//! - Windows (`QWindowsStyle`): underlines drawn only once the window has
//!   seen Alt pressed (until it closes), or always when Windows' "Underline
//!   access keys" setting is on; in menus only while Alt is held or the menu
//!   bar has the keyboard. Alt+letter works.
//! - macOS: Qt switches mnemonics off (`qt_set_sequence_auto_mnemonic`):
//!   the `&` is dropped, nothing is underlined, Alt+letter does nothing, and
//!   letters in an open menu search the entries instead
//!   (`SH_Menu_KeyboardSearch`).
//!
//! Clashes: when two widgets of a window have the same letter the shortcut is
//! ambiguous (`QShortcutMap`): each press moves the focus to the next one and
//! nothing is clicked (a `Qt::NoFocus` button does nothing); tabs are
//! selected in turn. In a menu a clash highlights the next entry without
//! triggering it.

use std::collections::HashMap;

/// The platform rules to follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Os {
    /// Windows: mnemonics on, underlines after Alt.
    Windows,
    /// Linux and the other Unix desktops: mnemonics on, always underlined.
    Linux,
    /// macOS: no mnemonics at all.
    Mac,
}

impl Os {
    /// The platform the client was built for.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }

    /// Whether `&` gives a shortcut at all (`qt_sequence_no_mnemonics`).
    pub fn mnemonics_on(self) -> bool {
        self != Os::Mac
    }
}

/// A text as Qt draws it with `Qt::TextShowMnemonic` (`qt_format_text`):
/// every `&` dropped, `&&` drawn as one `&`, and the character after each
/// single `&` underlined. A trailing `&` is dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// The text without its markers.
    pub text: String,
    /// The underlined characters, as char indices into [`Drawn::text`].
    pub underlined: Vec<usize>,
}

/// Reads a Qt text into what is drawn (see [`Drawn`]).
pub fn drawn(text: &str) -> Drawn {
    let mut out = String::with_capacity(text.len());
    let mut underlined = Vec::new();
    let mut count = 0;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        let c = if c == '&' {
            let Some(next) = chars.next() else { break };
            if next != '&' {
                underlined.push(count);
            }
            next
        } else {
            c
        };
        out.push(c);
        count += 1;
    }
    Drawn {
        text: out,
        underlined,
    }
}

/// The text without mnemonic markers (what screen readers and tests read).
pub fn strip(text: &str) -> String {
    drawn(text).text
}

/// `QChar::isPrint`: not a control, format, surrogate, private-use or
/// unassigned character. (Unassigned code points are not looked up; no
/// client text has one.)
pub fn is_print(c: char) -> bool {
    let u = c as u32;
    !(c.is_control()
        || matches!(u,
            0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2
            | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F
            | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F
            | 0xE000..=0xF8FF | 0xF0000..=0x10FFFF)
        || (u & 0xFFFE) == 0xFFFE)
}

/// `QChar::toUpper` for one character: the single upper-case mapping, or the
/// character itself where the mapping is more than one character (ß).
pub fn to_upper(c: char) -> char {
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

/// `QKeySequence::mnemonic` with mnemonics on: the upper-cased character
/// after the first single `&` that is followed by a printable character.
pub fn key_of(text: &str) -> Option<char> {
    let chars: Vec<char> = text.chars().collect();
    let mut p = 0usize;
    loop {
        let at = chars[p..].iter().position(|&c| c == '&')? + p;
        p = at + 1;
        let c = *chars.get(p)?;
        if c != '&' && is_print(c) {
            return Some(to_upper(c));
        }
        p += 1;
        if p >= chars.len() {
            return None;
        }
    }
}

/// The mnemonic of `text` on `os` (none on macOS).
pub fn key(text: &str, os: Os) -> Option<char> {
    if os.mnemonics_on() {
        key_of(text)
    } else {
        None
    }
}

/// What a widget with a mnemonic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A push button (`QAbstractButton`); `focusable` is false for
    /// `Qt::NoFocus`.
    Button {
        /// Takes focus (Qt's focus policy is not `NoFocus`).
        focusable: bool,
    },
    /// A label with a buddy (`QLabel::setBuddy`): the buddy gets the focus.
    Buddy,
    /// A tab of a tab bar: it is selected.
    Tab,
    /// A window `QAction` on the same key (a playout hotkey, or its Alt+
    /// preview twin): it runs when it alone has the key, and ignores an
    /// ambiguous press ("Ambiguous shortcut overload").
    Action,
}

/// What a fired mnemonic does to its widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fire {
    /// Press the button (`animateClick`).
    Click,
    /// Give the widget (a button, or a label's buddy) the keyboard focus.
    Focus,
    /// Select the tab.
    Select,
}

/// One widget's mnemonic, as registered while it was drawn. Only enabled,
/// visible widgets of the active window take part (Qt's shortcut context).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry<T> {
    /// What the caller knows the widget by.
    pub target: T,
    /// Its mnemonic, upper case.
    pub key: char,
    /// What it is.
    pub kind: Kind,
}

/// `QShortcutMap`'s choice among widgets that share a key: one press goes to
/// the first, the next press to the second, and so on round; a key alone
/// goes to its widget every time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutMap {
    ambig_count: usize,
    prev: Option<char>,
}

impl ShortcutMap {
    /// Alt+`key` was pressed: which entry gets it, and what it does.
    pub fn press<T: Clone>(&mut self, entries: &[Entry<T>], key: char) -> Option<(T, Fire)> {
        let key = to_upper(key);
        let identicals: Vec<&Entry<T>> = entries.iter().filter(|e| e.key == key).collect();
        if identicals.is_empty() {
            return None;
        }
        if self.prev != Some(key) {
            self.ambig_count = 0;
            self.prev = Some(key);
        }
        let n = identicals.len();
        let pick = self.ambig_count.min(n - 1);
        self.ambig_count = if pick + 1 >= n { 0 } else { pick + 1 };
        let entry = identicals[pick];
        let ambiguous = n > 1;
        let fire = match entry.kind {
            Kind::Tab => Fire::Select,
            Kind::Action if !ambiguous => Fire::Click,
            Kind::Action => return None,
            Kind::Buddy => Fire::Focus,
            Kind::Button { .. } if !ambiguous => Fire::Click,
            Kind::Button { focusable: true } => Fire::Focus,
            // An ambiguous Qt::NoFocus button does nothing.
            Kind::Button { focusable: false } => return None,
        };
        Some((entry.target.clone(), fire))
    }
}

/// What a key typed into an open menu does (`QMenu::keyPressEvent`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    /// Nothing.
    None,
    /// Highlight this entry.
    Highlight(usize),
    /// Highlight this entry and trigger it (open it, if it is a submenu).
    Trigger(usize),
}

/// The type-ahead buffer of an open menu on macOS (cleared after 2 s).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuSearch {
    buffer: String,
    last: Option<f64>,
}

/// How long the macOS menu search remembers typed letters.
pub const MENU_SEARCH_TIMEOUT: f64 = 2.0;

/// A key typed into an open menu: `text` is the key's text (one character,
/// Space included), `shift` whether Shift was held (Alt closes the menu
/// before the letter arrives), `entries` the menu's entry texts with their
/// `&`, `current` the highlighted entry, `now` a clock in seconds.
///
/// Windows and Linux: the entries whose mnemonic is the typed character
/// count; one is triggered, several are highlighted in turn. Space is not
/// special there (`SH_Menu_SpaceActivatesItem` is false in Fusion and the
/// Windows styles), so "Big & Bold Mode" is triggered by Space. macOS:
/// Space highlights the first entry or triggers the highlighted one, and
/// letters search: the entry containing most of the typed letters wins.
pub fn menu_key(
    os: Os,
    text: char,
    shift: bool,
    entries: &[&str],
    current: Option<usize>,
    search: &mut MenuSearch,
    now: f64,
) -> MenuKey {
    if os == Os::Mac {
        if text == ' ' && !shift {
            return match current {
                Some(i) => MenuKey::Trigger(i),
                None if entries.is_empty() => MenuKey::None,
                None => MenuKey::Highlight(0),
            };
        }
        if shift {
            return MenuKey::None;
        }
        if search.last.is_some_and(|t| now - t > MENU_SEARCH_TIMEOUT) {
            search.buffer.clear();
        }
        search.last = Some(now);
        search.buffer.push(text);
        let mut best = 0;
        let mut next = None;
        for (i, entry) in entries.iter().enumerate() {
            let folded: Vec<u16> = qtcompat::qchar::folded(entry);
            let count = search
                .buffer
                .chars()
                .filter(|c| {
                    let f = qtcompat::qchar::folded(&c.to_string());
                    folded.windows(f.len()).any(|w| w == f.as_slice())
                })
                .count();
            if count > best {
                best = count;
                next = Some(i);
            }
        }
        return next.map_or(MenuKey::None, MenuKey::Highlight);
    }
    let c = to_upper(text);
    let mut first = None;
    let mut current_selected = false;
    let mut first_after_current = None;
    let mut clash = 0;
    for (i, entry) in entries.iter().enumerate() {
        if key_of(entry) == Some(c) {
            clash += 1;
            first.get_or_insert(i);
            if Some(i) == current {
                current_selected = true;
            } else if first_after_current.is_none() && current_selected {
                first_after_current = Some(i);
            }
        }
    }
    match (clash, first) {
        (0, _) | (_, None) => MenuKey::None,
        (1, Some(i)) => MenuKey::Trigger(i),
        (_, Some(i)) => MenuKey::Highlight(if current_selected {
            first_after_current.unwrap_or(i)
        } else {
            i
        }),
    }
}

/// Whether underlines are drawn now (`SH_UnderlineShortcut`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cues {
    /// Windows' "Underline access keys" setting (`SPI_GETKEYBOARDCUES`).
    pub always: bool,
    /// The window has seen Alt pressed since it opened.
    pub seen_alt: bool,
    /// Alt is held now.
    pub alt_held: bool,
    /// The menu bar has the keyboard (Alt tapped, or a menu opened by keys).
    pub menu_bar_keys: bool,
}

/// Where the text is drawn: menus follow their own Windows rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A button, label or tab of a window.
    Widget,
    /// An entry of a menu (or a menu bar title).
    Menu,
}

/// Whether the mnemonic underlines are drawn on `os`.
pub fn underlines_shown(os: Os, place: Place, cues: Cues) -> bool {
    match os {
        Os::Linux => true,
        Os::Mac => false,
        Os::Windows if cues.always => true,
        Os::Windows => match place {
            Place::Menu => cues.menu_bar_keys || cues.alt_held,
            Place::Widget => cues.seen_alt,
        },
    }
}

/// The mnemonics of every widget drawn in one window, keyed by text: used to
/// list clashes for the audit (`docs/parity/mnemonics.md`).
pub fn clashes<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<(char, Vec<&'a str>)> {
    let mut by_key: HashMap<char, Vec<&'a str>> = HashMap::new();
    for t in texts {
        if let Some(k) = key_of(t) {
            by_key.entry(k).or_default().push(t);
        }
    }
    let mut out: Vec<_> = by_key.into_iter().filter(|(_, v)| v.len() > 1).collect();
    out.sort();
    out
}

#[cfg(feature = "egui")]
pub use egui_glue::*;

#[cfg(feature = "egui")]
mod egui_glue {
    use super::{Cues, Entry, Fire, Kind, MenuKey, MenuSearch, Os, Place, ShortcutMap};
    use egui::text::{LayoutJob, TextFormat};
    use egui::{Color32, Context, Event, FontId, Id, Key, LayerId, Modifiers, Stroke, Ui};
    use egui::{TextStyle, ViewportId, WidgetText};
    use std::collections::HashSet;

    #[derive(Clone, Debug)]
    struct Reg {
        id: Id,
        key: char,
        kind: Kind,
        layer: LayerId,
    }

    #[derive(Clone, Debug, Default)]
    struct State {
        os: Option<Os>,
        pass: Option<u64>,
        prev: Vec<Reg>,
        cur: Vec<Reg>,
        map: ShortcutMap,
        fired: Option<(Id, Fire)>,
        seen_alt: HashSet<LayerId>,
        alt_was_down: bool,
        always: bool,
        menu_bar_keys: bool,
        menu_search: MenuSearch,
        menu_key: Option<(char, bool)>,
        /// The pass on which a menu last read letters ([`menu_letters`]).
        letter_menu: Option<u64>,
        /// The window's own Alt+letter shortcuts: (key, works in every
        /// window, not only the main one).
        actions: Vec<(char, bool)>,
        /// Whether the main window has the keyboard, as the window last
        /// said ([`set_main_window_keys`]); `None` when it never said.
        main_keys: Option<bool>,
    }

    fn state_id(ctx: &Context) -> Id {
        Id::unique(("caspar_common::mnemonic", ctx.viewport_id()))
    }

    fn with<R>(ctx: &Context, f: impl FnOnce(&mut State) -> R) -> R {
        let id = state_id(ctx);
        ctx.data_mut(|d| f(d.get_temp_mut_or_default::<State>(id)))
    }

    /// The platform rules in force for this window (the build's platform
    /// unless a test chose another with [`set_os`]).
    pub fn os(ctx: &Context) -> Os {
        with(ctx, |s| s.os).unwrap_or_else(Os::current)
    }

    /// Follow another platform's rules (tests and picture harnesses).
    pub fn set_os(ctx: &Context, os: Os) {
        with(ctx, |s| s.os = Some(os));
    }

    /// Windows' "Underline access keys" setting, read by the window.
    pub fn set_always_underline(ctx: &Context, on: bool) {
        with(ctx, |s| s.always = on);
    }

    /// Whether the menu bar has the keyboard (the window's menu keys).
    pub fn set_menu_bar_keys(ctx: &Context, on: bool) {
        with(ctx, |s| s.menu_bar_keys = on);
    }

    /// The window's own shortcuts that are Alt+one key (enabled ones, upper
    /// case), with whether each works in every window (`ApplicationShortcut`)
    /// or only the main one. Qt keeps them in the same `QShortcutMap` as the
    /// mnemonics, so a mnemonic on the same key makes the press ambiguous:
    /// the action ignores its turn and the widget gets the focus (or the tab
    /// is selected) on the next. Call it before [`begin_pass`] when the keys
    /// change. The actions are taken as registered first (the C++ client sets
    /// its hotkeys at start, before a rundown tab gets its file name).
    pub fn set_window_actions(ctx: &Context, actions: Vec<(char, bool)>) {
        with(ctx, |s| s.actions = actions);
    }

    /// Whether the main window has the keyboard: no dialog is the active
    /// window (modal, `exec()`'d or a modeless one with the keys) and no menu
    /// is open. When it does not, the mnemonics drawn in the main window
    /// (the background layer: the panels, the rundown tabs) are out of
    /// context, as a Qt `WindowShortcut` of an inactive window is, even if
    /// the dialog in front registers none of its own. Call it before
    /// [`begin_pass`]; a host that never calls it gets the topmost layer.
    pub fn set_main_window_keys(ctx: &Context, active: bool) {
        with(ctx, |s| s.main_keys = Some(active));
    }

    /// The layer whose mnemonics answer: a modal dialog, else the topmost
    /// layer that drew any (Qt: the active window's shortcuts only); never
    /// the main window's while it does not have the keyboard.
    fn scope(ctx: &Context, regs: &[Reg]) -> Option<LayerId> {
        let main_keys = with(ctx, |s| s.main_keys);
        let allowed = |l: &LayerId| main_keys != Some(false) || l.order != egui::Order::Background;
        ctx.memory(|m| {
            if let Some(modal) = m.top_modal_layer() {
                return Some(modal);
            }
            m.layer_ids()
                .filter(|l| allowed(l) && regs.iter().any(|r| r.layer == *l))
                .last()
                .or_else(|| regs.iter().rev().map(|r| r.layer).find(|l| allowed(l)))
        })
    }

    fn key_char(key: Key) -> Option<char> {
        if key == Key::Space {
            return Some(' ');
        }
        let name = key.symbol_or_name();
        let mut chars = name.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Some(super::to_upper(c)),
            _ => None,
        }
    }

    /// Runs once per pass, before any widget asks: answers the Alt+letter
    /// keys of this pass from the mnemonics drawn on the previous one, and
    /// notes Alt for the Windows underlines. The window calls it at the
    /// start of its frame so the keys never reach its own shortcuts; the
    /// first [`register`] of a pass calls it otherwise.
    pub fn begin_pass(ctx: &Context) {
        let pass = ctx.cumulative_pass_nr();
        if with(ctx, |s| s.pass == Some(pass)) {
            return;
        }
        let os = os(ctx);
        let (alt, events) = ctx.input(|i| (i.modifiers.alt, i.events.clone()));
        let mut consumed = Vec::new();
        with(ctx, |s| {
            s.pass = Some(pass);
            s.prev = std::mem::take(&mut s.cur);
            s.fired = None;
            s.menu_key = None;
        });
        let regs = with(ctx, |s| s.prev.clone());
        let scope = scope(ctx, &regs);
        let modal = ctx.memory(|m| m.top_modal_layer().is_some());
        with(ctx, |s| {
            // A layer that drew nothing last pass was closed: Qt forgets
            // the Alt it saw when the window closes.
            let live: HashSet<LayerId> = s.prev.iter().map(|r| r.layer).collect();
            s.seen_alt
                .retain(|l| live.contains(l) || *l == LayerId::background());
            if alt && !s.alt_was_down {
                s.seen_alt.insert(scope.unwrap_or_else(LayerId::background));
            }
            s.alt_was_down = alt;
        });
        for (n, event) in events.iter().enumerate() {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            let text_key = key_char(*key);
            if modifiers.matches_exact(Modifiers::NONE) || modifiers.matches_exact(Modifiers::SHIFT)
            {
                if let Some(c) = text_key {
                    with(ctx, |s| {
                        s.menu_key.get_or_insert((c, modifiers.shift));
                    });
                }
                continue;
            }
            if !os.mnemonics_on() || !modifiers.matches_exact(Modifiers::ALT) {
                continue;
            }
            let Some(c) = text_key else { continue };
            let matched = regs.iter().any(|r| Some(r.layer) == scope && r.key == c);
            if !matched {
                // The window's own shortcuts have the key to themselves.
                continue;
            }
            let main_window = with(ctx, |s| s.main_keys).unwrap_or_else(|| {
                !modal && scope.is_none_or(|l| l.order == egui::Order::Background)
            });
            let mut entries: Vec<Entry<Id>> = with(ctx, |s| {
                s.actions
                    .iter()
                    .filter(|(k, everywhere)| *k == c && (*everywhere || main_window))
                    .map(|(k, _)| Entry {
                        target: Id::NULL,
                        key: *k,
                        kind: Kind::Action,
                    })
                    .collect()
            });
            entries.extend(
                regs.iter()
                    .filter(|r| Some(r.layer) == scope)
                    .map(|r| Entry {
                        target: r.id,
                        key: r.key,
                        kind: r.kind,
                    }),
            );
            let hit = with(ctx, |s| s.map.press(&entries, c));
            if let Some(fired) = hit {
                with(ctx, |s| s.fired = Some(fired));
            }
            consumed.push(n);
            // Some platforms send the letter as text too: it must not
            // reach a focused field.
            if let Some(t) = events.iter().skip(n + 1).position(|e| {
                matches!(e, Event::Text(t) if t.chars().count() == 1
                    && t.chars().next().map(super::to_upper) == Some(c))
            }) {
                consumed.push(n + 1 + t);
            }
            ctx.request_repaint();
        }
        // Windows and Linux: Space in an open menu is not "activate"
        // (SH_Menu_SpaceActivatesItem is false); it only answers a ' '
        // mnemonic, so egui's buttons must not click on it.
        let letter_menu = with(ctx, |s| s.letter_menu.take());
        if os != Os::Mac
            && letter_menu.is_some_and(|p| p + 1 >= pass)
            && egui::Popup::is_any_open(ctx)
        {
            for (n, event) in events.iter().enumerate() {
                if matches!(
                    event,
                    Event::Key {
                        key: Key::Space,
                        ..
                    }
                ) {
                    consumed.push(n);
                }
            }
        }
        if !consumed.is_empty() {
            ctx.input_mut(|i| {
                let mut n = 0;
                i.events.retain(|_| {
                    let keep = !consumed.contains(&n);
                    n += 1;
                    keep
                });
            });
        }
    }

    /// Registers a widget's mnemonic (call it only while the widget is
    /// enabled and shown) and tells whether it fired this pass.
    pub fn register(ui: &Ui, id: Id, text: &str, kind: Kind) -> Option<Fire> {
        let ctx = ui.ctx();
        begin_pass(ctx);
        let os = os(ctx);
        let key = super::key(text, os)?;
        let layer = ui.layer_id();
        with(ctx, |s| {
            s.cur.push(Reg {
                id,
                key,
                kind,
                layer,
            });
            match s.fired {
                Some((fired_id, fire)) if fired_id == id => {
                    s.fired = None;
                    Some(fire)
                }
                _ => None,
            }
        })
    }

    /// The underline state of this window now.
    pub fn cues(ui: &Ui) -> Cues {
        let ctx = ui.ctx();
        let layer = ui.layer_id();
        let alt = ctx.input(|i| i.modifiers.alt);
        with(ctx, |s| Cues {
            always: s.always,
            seen_alt: s.seen_alt.contains(&layer)
                || (layer.order == egui::Order::Background
                    && s.seen_alt.contains(&LayerId::background())),
            alt_held: alt,
            menu_bar_keys: s.menu_bar_keys,
        })
    }

    /// Whether underlines are drawn for a widget in `ui` now.
    pub fn shown(ui: &Ui, place: Place) -> bool {
        super::underlines_shown(os(ui.ctx()), place, cues(ui))
    }

    /// A Qt text laid out as Qt draws it: markers dropped and, when
    /// `underline` is set, the mnemonic characters underlined. The text
    /// colour is left to the widget (`Color32::PLACEHOLDER`).
    pub fn job(text: &str, font: FontId, underline: bool) -> LayoutJob {
        let d = super::drawn(text);
        let mut job = LayoutJob::default();
        let plain = TextFormat {
            font_id: font.clone(),
            color: Color32::PLACEHOLDER,
            ..Default::default()
        };
        let under = TextFormat {
            underline: Stroke::new(1.0, Color32::PLACEHOLDER),
            ..plain.clone()
        };
        let mut start = 0;
        let byte = |n: usize| {
            d.text
                .char_indices()
                .nth(n)
                .map_or(d.text.len(), |(b, _)| b)
        };
        let marks: Vec<usize> = if underline {
            d.underlined.clone()
        } else {
            Vec::new()
        };
        for m in marks {
            let (a, b) = (byte(m), byte(m + 1));
            if a > start {
                job.append(&d.text[start..a], 0.0, plain.clone());
            }
            job.append(&d.text[a..b], 0.0, under.clone());
            start = b;
        }
        if start < d.text.len() || job.sections.is_empty() {
            job.append(&d.text[start..], 0.0, plain);
        }
        job
    }

    /// A widget text for `text` in the given text style, underlined as the
    /// platform does it now.
    pub fn text(ui: &Ui, text: &str, style: TextStyle, place: Place) -> WidgetText {
        if !text.contains('&') {
            return WidgetText::from(text);
        }
        let font = style.resolve(ui.style());
        WidgetText::from(job(text, font, shown(ui, place)))
    }

    /// A push button whose text may carry a mnemonic: drawn with the
    /// underline, registered, and reported clicked when its Alt+letter
    /// fires. `focusable` false is `Qt::NoFocus`. Returns the response and
    /// whether the button was pressed (click or mnemonic).
    pub fn button(
        ui: &mut Ui,
        button: impl FnOnce(WidgetText) -> egui::Button<'static>,
        text: &str,
        focusable: bool,
    ) -> (egui::Response, bool) {
        let label = self::text(ui, text, TextStyle::Button, Place::Widget);
        let response = ui.add(button(label));
        let mut pressed = response.clicked();
        if response.enabled() {
            match register(ui, response.id, text, Kind::Button { focusable }) {
                Some(Fire::Click) => pressed = true,
                Some(Fire::Focus) => response.request_focus(),
                _ => {}
            }
        }
        (response, pressed)
    }

    /// A tab whose title may carry a mnemonic: registers it and tells
    /// whether its Alt+letter selected it this pass.
    pub fn tab(ui: &Ui, id: Id, text: &str) -> bool {
        register(ui, id, text, Kind::Tab) == Some(Fire::Select)
    }

    /// Letters typed into an open menu (`QMenu::keyPressEvent`): call it in
    /// the menu's contents with the entries' texts (with their `&`) and the
    /// highlighted entry. The caller triggers or highlights what comes back.
    /// Only reads the first letter key of the pass.
    pub fn menu_keys(ui: &Ui, entries: &[&str], current: Option<usize>) -> MenuKey {
        let ctx = ui.ctx();
        begin_pass(ctx);
        let os = os(ctx);
        let now = ctx.input(|i| i.time);
        let Some((c, shift)) = with(ctx, |s| s.menu_key.take()) else {
            return MenuKey::None;
        };
        let answer = with(ctx, |s| {
            super::menu_key(os, c, shift, entries, current, &mut s.menu_search, now)
        });
        if answer != MenuKey::None {
            let key = if c == ' ' {
                Some(Key::Space)
            } else {
                Key::from_name(&c.to_string())
            };
            if let Some(key) = key {
                ctx.input_mut(|i| {
                    i.events.retain(|e| {
                        !matches!(e, Event::Key { key: k, pressed: true, .. } if *k == key)
                    });
                    i.events.retain(|e| !matches!(e, Event::Text(t) if t.chars().count() == 1 && super::to_upper(t.chars().next().unwrap_or('\0')) == super::to_upper(c)));
                });
            }
        }
        answer
    }

    /// [`menu_keys`] for an egui menu whose entries are drawn: `entries` are
    /// the entries' Qt texts and responses in menu order. The highlighted
    /// entry is the focused or hovered one; a highlight moves the focus
    /// there. Returns the entry to trigger (the caller acts and closes the
    /// menu).
    pub fn menu_letters(ui: &Ui, entries: &[(&str, &egui::Response)]) -> Option<usize> {
        let pass = ui.ctx().cumulative_pass_nr();
        with(ui.ctx(), |s| s.letter_menu = Some(pass));
        // A key typed while one of this menu's submenus is open belongs to
        // the submenu (QMenu: the active popup takes the keys).
        let root = egui::containers::menu::find_menu_root(ui).unique_id;
        if !egui::containers::menu::MenuState::is_deepest_open_sub_menu(ui.ctx(), root) {
            return None;
        }
        let texts: Vec<&str> = entries.iter().map(|(t, _)| *t).collect();
        let current = entries
            .iter()
            .position(|(_, r)| r.has_focus())
            .or_else(|| entries.iter().position(|(_, r)| r.hovered()));
        match menu_keys(ui, &texts, current) {
            MenuKey::None => None,
            MenuKey::Highlight(i) => {
                entries[i].1.request_focus();
                None
            }
            // macOS: Space on the focused entry was a click already.
            MenuKey::Trigger(i) if entries[i].1.has_focus() && os(ui.ctx()) == Os::Mac => None,
            MenuKey::Trigger(i) => Some(i),
        }
    }

    /// The registered mnemonics of the last pass in the active scope, as
    /// (key, widget id): for tests.
    pub fn active(ctx: &Context) -> Vec<(char, Id)> {
        let regs = with(ctx, |s| s.prev.clone());
        let scope = scope(ctx, &regs);
        regs.iter()
            .filter(|r| Some(r.layer) == scope)
            .map(|r| (r.key, r.id))
            .collect()
    }

    /// For tests: the viewport whose state is kept.
    pub fn viewport(ctx: &Context) -> ViewportId {
        ctx.viewport_id()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_like_qkeysequence_mnemonic() {
        assert_eq!(key_of("&OK"), Some('O'));
        assert_eq!(key_of("Big & Bold Mode"), Some(' '));
        assert_eq!(key_of("Rock && Roll"), None);
        assert_eq!(key_of("a&&b&c"), Some('C'));
        assert_eq!(key_of("trailing&"), None);
        assert_eq!(key_of("&é"), Some('É'));
        assert_eq!(key("&OK", Os::Mac), None);
    }

    #[test]
    fn draws_like_qt_format_text() {
        assert_eq!(
            drawn("&a&b"),
            Drawn {
                text: "ab".into(),
                underlined: vec![0, 1]
            }
        );
        assert_eq!(drawn("&&").text, "&");
        assert_eq!(drawn("Big & Bold").underlined, vec![4]);
    }

    fn button(t: u8, key: char, focusable: bool) -> Entry<u8> {
        Entry {
            target: t,
            key,
            kind: Kind::Button { focusable },
        }
    }

    #[test]
    fn clashes_cycle_the_focus() {
        let mut map = ShortcutMap::default();
        let e = [button(1, 'D', true), button(2, 'D', true)];
        assert_eq!(map.press(&e, 'd'), Some((1, Fire::Focus)));
        assert_eq!(map.press(&e, 'D'), Some((2, Fire::Focus)));
        assert_eq!(map.press(&e, 'D'), Some((1, Fire::Focus)));
        let one = [button(3, 'O', false)];
        assert_eq!(map.press(&one, 'O'), Some((3, Fire::Click)));
        let nofocus = [button(3, 'O', false), button(4, 'O', false)];
        assert_eq!(map.press(&nofocus, 'O'), None);
    }

    // difference: common/menu-letters-only-in-mnemonic-menus
    // difference: common/menu-letters-skip-disabled-entries
    #[test]
    fn menu_keys_follow_qmenu() {
        let mut s = MenuSearch::default();
        let big = ["Show No Activity", "Big & Bold Mode"];
        assert_eq!(
            menu_key(Os::Linux, ' ', false, &big, None, &mut s, 0.0),
            MenuKey::Trigger(1)
        );
        assert_eq!(
            menu_key(Os::Mac, ' ', false, &big, None, &mut s, 0.0),
            MenuKey::Highlight(0)
        );
        let clash = ["&Apple", "&Avocado", "&Banana"];
        assert_eq!(
            menu_key(Os::Windows, 'a', false, &clash, None, &mut s, 0.0),
            MenuKey::Highlight(0)
        );
        assert_eq!(
            menu_key(Os::Windows, 'a', false, &clash, Some(0), &mut s, 0.0),
            MenuKey::Highlight(1)
        );
        assert_eq!(
            menu_key(Os::Windows, 'a', false, &clash, Some(1), &mut s, 0.0),
            MenuKey::Highlight(0)
        );
    }

    #[test]
    fn windows_underlines_wait_for_alt() {
        let c = Cues::default();
        assert!(!underlines_shown(Os::Windows, Place::Widget, c));
        assert!(underlines_shown(
            Os::Windows,
            Place::Widget,
            Cues {
                seen_alt: true,
                ..c
            }
        ));
        assert!(!underlines_shown(
            Os::Windows,
            Place::Menu,
            Cues {
                seen_alt: true,
                ..c
            }
        ));
        assert!(underlines_shown(Os::Linux, Place::Menu, c));
        assert!(!underlines_shown(
            Os::Mac,
            Place::Widget,
            Cues { always: true, ..c }
        ));
    }
}
