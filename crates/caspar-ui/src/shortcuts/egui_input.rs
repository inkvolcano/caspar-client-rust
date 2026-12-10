//! egui's keys and modifiers as the Qt codes the rules use.
//!
//! egui cannot tell the keypad's keys from the main ones (no `Num+`), nor
//! Return from the keypad's Enter: both arrive as `Key::Enter`, given here as
//! `Key_Return`. That is listed in DIFFERENCES.md.

use eframe::egui::{self, Key, Modifiers};

use super::keys::{key, Mods};

/// Whether this build runs on macOS, where Qt swaps Command and Control.
const MAC: bool = cfg!(target_os = "macos");

/// Qt's modifiers from egui's. `Ctrl` is the platform's command key, as Qt
/// makes it: Command on macOS, where Control becomes `Meta`.
pub fn mods(m: Modifiers) -> Mods {
    mods_on(m, MAC)
}

/// [`mods`] as it reads on macOS (`mac`) or on Windows and Linux, so both
/// can be checked against Qt's rules on any OS.
///
/// egui sets `command` for Command on macOS and for Control elsewhere, and
/// `ctrl` for the Control key on every OS. Qt (without
/// `AA_MacDontSwapCtrlAndMeta`, which the client never sets) gives Command
/// as `ControlModifier` and Control as `MetaModifier` on macOS.
pub fn mods_on(m: Modifiers, mac: bool) -> Mods {
    let mut out = Mods::NONE;
    if m.shift {
        out |= Mods::SHIFT;
    }
    if m.alt {
        out |= Mods::ALT;
    }
    // egui sets `command` and `mac_cmd` together for ⌘ on a Mac; read either,
    // so a `Modifiers::MAC_CMD` built without `command` still counts.
    if m.command || (mac && m.mac_cmd) {
        out |= Mods::CTRL;
    }
    if mac && m.ctrl {
        out |= Mods::META;
    }
    out
}

/// The Qt key code for an egui key, or `None` for keys Qt has no code for.
pub fn qt_key(k: Key) -> Option<i32> {
    qt_key_on(k, MAC)
}

/// [`qt_key`] as it reads on macOS (`mac`) or on Windows and Linux.
pub fn qt_key_on(k: Key, mac: bool) -> Option<i32> {
    use Key::*;
    let ascii = |c: u8| Some(i32::from(c));
    match k {
        ArrowDown => Some(key::DOWN),
        ArrowLeft => Some(key::LEFT),
        ArrowRight => Some(key::RIGHT),
        ArrowUp => Some(key::UP),
        Escape => Some(key::ESCAPE),
        Tab => Some(key::TAB),
        Backspace => Some(key::BACKSPACE),
        Enter => Some(key::RETURN),
        Space => Some(key::SPACE),
        Insert => Some(key::INSERT),
        Delete => Some(key::DELETE),
        Home => Some(key::HOME),
        End => Some(key::END),
        PageUp => Some(key::PAGE_UP),
        PageDown => Some(key::PAGE_DOWN),
        Copy => Some(key::COPY),
        Cut => Some(key::CUT),
        Paste => Some(key::PASTE),
        Colon => ascii(b':'),
        Comma => ascii(b','),
        Backslash => ascii(b'\\'),
        Slash => ascii(b'/'),
        Pipe => ascii(b'|'),
        Questionmark => ascii(b'?'),
        Exclamationmark => ascii(b'!'),
        OpenBracket => ascii(b'['),
        CloseBracket => ascii(b']'),
        OpenCurlyBracket => ascii(b'{'),
        CloseCurlyBracket => ascii(b'}'),
        Backtick => ascii(b'`'),
        Minus => ascii(b'-'),
        Period => ascii(b'.'),
        Plus => ascii(b'+'),
        Equals => ascii(b'='),
        Semicolon => ascii(b';'),
        Quote => ascii(b'\''),
        Num0 => ascii(b'0'),
        Num1 => ascii(b'1'),
        Num2 => ascii(b'2'),
        Num3 => ascii(b'3'),
        Num4 => ascii(b'4'),
        Num5 => ascii(b'5'),
        Num6 => ascii(b'6'),
        Num7 => ascii(b'7'),
        Num8 => ascii(b'8'),
        Num9 => ascii(b'9'),
        A => ascii(b'A'),
        B => ascii(b'B'),
        C => ascii(b'C'),
        D => ascii(b'D'),
        E => ascii(b'E'),
        F => ascii(b'F'),
        G => ascii(b'G'),
        H => ascii(b'H'),
        I => ascii(b'I'),
        J => ascii(b'J'),
        K => ascii(b'K'),
        L => ascii(b'L'),
        M => ascii(b'M'),
        N => ascii(b'N'),
        O => ascii(b'O'),
        P => ascii(b'P'),
        Q => ascii(b'Q'),
        R => ascii(b'R'),
        S => ascii(b'S'),
        T => ascii(b'T'),
        U => ascii(b'U'),
        V => ascii(b'V'),
        W => ascii(b'W'),
        X => ascii(b'X'),
        Y => ascii(b'Y'),
        Z => ascii(b'Z'),
        F1 => Some(key::F1),
        F2 => Some(key::F1 + 1),
        F3 => Some(key::F1 + 2),
        F4 => Some(key::F1 + 3),
        F5 => Some(key::F1 + 4),
        F6 => Some(key::F1 + 5),
        F7 => Some(key::F1 + 6),
        F8 => Some(key::F1 + 7),
        F9 => Some(key::F1 + 8),
        F10 => Some(key::F1 + 9),
        F11 => Some(key::F1 + 10),
        F12 => Some(key::F1 + 11),
        F13 => Some(key::F1 + 12),
        F14 => Some(key::F1 + 13),
        F15 => Some(key::F1 + 14),
        F16 => Some(key::F1 + 15),
        F17 => Some(key::F1 + 16),
        F18 => Some(key::F1 + 17),
        F19 => Some(key::F1 + 18),
        F20 => Some(key::F1 + 19),
        F21 => Some(key::F1 + 20),
        F22 => Some(key::F1 + 21),
        F23 => Some(key::F1 + 22),
        F24 => Some(key::F1 + 23),
        F25 => Some(key::F1 + 24),
        F26 => Some(key::F1 + 25),
        F27 => Some(key::F1 + 26),
        F28 => Some(key::F1 + 27),
        F29 => Some(key::F1 + 28),
        F30 => Some(key::F1 + 29),
        F31 => Some(key::F1 + 30),
        F32 => Some(key::F1 + 31),
        F33 => Some(key::F1 + 32),
        F34 => Some(key::F1 + 33),
        F35 => Some(key::F35),
        BrowserBack => Some(key::BACK),
        BrowserForward => Some(key::FORWARD),
        BrowserRefresh => Some(key::REFRESH),
        BrowserSearch => Some(key::SEARCH),
        BrowserHome => Some(key::HOME_PAGE),
        BrowserFavorites => Some(key::FAVORITES),
        BrowserStop => Some(key::STOP),
        MediaPlayPause => Some(key::MEDIA_TOGGLE_PLAY_PAUSE),
        MediaTrackNext => Some(key::MEDIA_NEXT),
        MediaTrackPrevious => Some(key::MEDIA_PREVIOUS),
        MediaStop => Some(key::MEDIA_STOP),
        AudioVolumeMute => Some(key::VOLUME_MUTE),
        AudioVolumeDown => Some(key::VOLUME_DOWN),
        AudioVolumeUp => Some(key::VOLUME_UP),
        LaunchMail => Some(key::LAUNCH_MAIL),
        LaunchApp1 => Some(key::LAUNCH_0),
        LaunchApp2 => Some(key::LAUNCH_1),
        // Qt on macOS reports Command as Key_Control and Control as Key_Meta.
        ShiftLeft | ShiftRight => Some(key::SHIFT),
        ControlLeft | ControlRight => Some(if mac { key::META } else { key::CONTROL }),
        SuperLeft | SuperRight => Some(if mac { key::CONTROL } else { key::META }),
        AltLeft | AltRight => Some(key::ALT),
        CapsLock => Some(key::CAPS_LOCK),
        NumLock => Some(key::NUM_LOCK),
        ScrollLock => Some(key::SCROLL_LOCK),
        PrintScreen => Some(key::PRINT),
        Pause => Some(key::PAUSE),
        Menu => Some(key::MENU),
        Help => Some(key::HELP),
        Clear => Some(key::CLEAR),
        Eject => Some(key::EJECT),
        Power => Some(key::POWER_OFF),
        Sleep => Some(key::SLEEP),
        _ => None,
    }
}

/// Shift+Tab: Qt reports it as `Key_Backtab` with Shift held.
pub fn qt_key_with(k: Key, m: Modifiers) -> Option<i32> {
    qt_key_with_on(k, m, MAC)
}

/// [`qt_key_with`] as it reads on macOS (`mac`) or on Windows and Linux.
pub fn qt_key_with_on(k: Key, m: Modifiers, mac: bool) -> Option<i32> {
    if k == Key::Tab && m.shift {
        return Some(key::BACKTAB);
    }
    qt_key_on(k, mac)
}

/// The other keys Qt's shortcut map would try for this press under the
/// keyboard layout in use (item 279).
///
/// Qt asks the layout for every key a press can mean
/// (`QXkbCommon::possibleKeys`, `QWindowsKeyMapper::possibleKeys`): the key
/// at the unshifted level with all the modifiers held, and the key the held
/// Shift produced with Shift taken off. So on French AZERTY, Ctrl+Shift with
/// the `&`/`1` key is Ctrl+1 (bank 1), and on a US keyboard Ctrl+Shift with
/// `\`/`|` is `Ctrl+Shift+\`. egui gives only the key the layout produced
/// (Shift applied) and where it is on a US keyboard, so with Shift held on a
/// digit or punctuation key the two extra keys are: that key without Shift,
/// and the key at that place with the modifiers held. Letters and named keys
/// need nothing: Shift only changes a letter's case, which Qt's key ignores.
/// The oracle (`oracle/keyboard_layouts`) checks this on eight layouts.
pub fn possible_keys(event: &egui::Event) -> Vec<super::keys::Combo> {
    let egui::Event::Key {
        key: k,
        physical_key,
        modifiers,
        pressed: true,
        ..
    } = event
    else {
        return Vec::new();
    };
    let shifted_char = |k: Key| {
        qt_key(k).is_some_and(|code| (0x20..0x7f).contains(&code) && !(0x41..=0x5a).contains(&code))
    };
    // When egui's key is the key at that place on a US keyboard, the layout
    // gave a character egui has no key for (US Shift+2 is `@`), or the same
    // key; either way egui does not say what Shift made, so nothing is added
    // (AZERTY's Shift+`&` is `1` at the `1` place: Ctrl+`&` is Ctrl+1 there).
    if !modifiers.shift || !shifted_char(*k) || *physical_key == Some(*k) {
        return Vec::new();
    }
    let mods = super::egui_input::mods(*modifiers);
    let mut out = Vec::new();
    if let Some(code) = qt_key(*k) {
        out.push(super::keys::Combo::new(mods.without(Mods::SHIFT), code));
    }
    if let Some(p) = physical_key.filter(|p| p != k && shifted_char(*p)) {
        if let Some(code) = qt_key(p) {
            out.push(super::keys::Combo::new(mods, code));
        }
    }
    out
}

/// eframe turns the clipboard keys (Ctrl+X, Ctrl+C, Ctrl+V; on Windows also
/// Shift+Del, Ctrl+Ins, Shift+Ins) into [`egui::Event::Cut`], `Copy` and
/// `Paste` and sends no key press for them (`egui-winit`'s
/// `clipboard_shortcuts`), and Paste only when the system clipboard holds
/// text. Text fields want those events; the rundown tree, the Inspector's
/// tables and the shortcut map read keys, as Qt's widgets do. So when no
/// text field has the focus, each one is followed by the key press it came
/// from. The event itself stays: a selectable label (the HTTP log, the
/// Client Log, ports of read-only `QPlainTextEdit`s) copies its selection
/// only on `Event::Copy`.
///
/// The press is stamped with the modifiers held at its place in the frame:
/// `start` is the state before the frame's first event (the last one the
/// window saw), then every `ModifiersChanged` and key event moves it on, so
/// a whole Ctrl+C, Ctrl+V burst in one frame still reads as Ctrl+C, Ctrl+V.
///
/// Which key it was is told from the modifiers where it can be: Ctrl+C,
/// Ctrl+X and Ctrl+V are the plain Command combinations; on Windows the
/// others are Ctrl(+any)+Ins, Shift(+any)+Del and Shift(+any)+Ins, which come
/// back as Insert and Delete (the C++ rundown tree runs Insert Repository
/// Changes for any Insert before its Ctrl+C branch). Plain Ctrl+Ins and
/// Ctrl+C give the same event; a release of Insert later in the frame tells
/// them apart, otherwise it reads as Ctrl+C. The dedicated Cut, Copy and
/// Paste keys come back as themselves.
pub fn clipboard_keys(events: &mut Vec<egui::Event>, start: Modifiers) {
    clipboard_keys_on(events, start, cfg!(target_os = "windows"));
}

/// [`clipboard_keys`] with the Windows rules on or off.
pub fn clipboard_keys_on(events: &mut Vec<egui::Event>, start: Modifiers, windows: bool) {
    let mut held = start;
    let mut index = 0;
    while index < events.len() {
        let key = match &events[index] {
            egui::Event::ModifiersChanged(m) => {
                held = *m;
                None
            }
            egui::Event::Key { modifiers, .. } => {
                held = *modifiers;
                None
            }
            egui::Event::Cut => Some(if held.command_only() {
                Key::X
            } else if windows && held.shift {
                Key::Delete
            } else {
                Key::Cut
            }),
            egui::Event::Copy => Some(if windows && held.ctrl && !held.command_only() {
                Key::Insert
            } else if held.command_only() {
                let insert_released = windows
                    && events[index + 1..].iter().any(|e| {
                        matches!(
                            e,
                            egui::Event::Key {
                                key: Key::Insert,
                                pressed: false,
                                ..
                            }
                        )
                    });
                if insert_released {
                    Key::Insert
                } else {
                    Key::C
                }
            } else {
                Key::Copy
            }),
            egui::Event::Paste(_) => Some(if held.command_only() {
                Key::V
            } else if windows && held.shift {
                Key::Insert
            } else {
                Key::Paste
            }),
            _ => None,
        };
        index += 1;
        // Already given its key (the row-key hold in `key_order` does this
        // a frame early): leave it, so it does not fire twice.
        let given = key.is_some()
            && matches!(
                events.get(index),
                Some(egui::Event::Key { key: k, pressed: true, .. })
                    if matches!(
                        k,
                        Key::X | Key::C | Key::V | Key::Insert | Key::Delete
                            | Key::Cut | Key::Copy | Key::Paste
                    )
            );
        if let Some(key) = key.filter(|_| !given) {
            events.insert(
                index,
                egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    modifiers: held,
                },
            );
            index += 1;
        }
    }
}

/// Keys egui's `TextEdit` edits with that Qt's `QLineEdit` and `QTextEdit`
/// leave alone: Ctrl+H (Backspace), Ctrl+K (delete to the end), Ctrl+U
/// (delete to the start) and Ctrl+W (delete a word), where Ctrl is the
/// Control key. Checked against Qt 6.4's key table (`QPlatformThemePrivate::
/// keyBindings`) and real widgets on X11: on the Windows and GNOME keyboard
/// schemes none of the four edits; on the plain X11 scheme (no desktop
/// theme) Ctrl+K and Ctrl+U do, which is not followed. On macOS Control+H
/// is Qt's Backspace too (`Meta+H`), so there it stays; Control+K is Qt's
/// Cut there, not a delete to the end, so it goes with U and W.
pub fn is_emacs_edit_key(event: &egui::Event, macos: bool) -> bool {
    let egui::Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return false;
    };
    if !modifiers.ctrl || modifiers.alt {
        return false;
    }
    match key {
        Key::H => !macos,
        Key::K | Key::U | Key::W => true,
        _ => false,
    }
}

/// A key press as `QKeySequence::toString(PortableText)` gives it, the text
/// Settings stores a hotkey in. Empty for a key Qt has no code for.
pub fn portable_text(k: Key, m: Modifiers) -> String {
    portable_text_on(k, m, MAC)
}

/// [`portable_text`] as it reads on macOS (`mac`) or on Windows and Linux.
pub fn portable_text_on(k: Key, m: Modifiers, mac: bool) -> String {
    match qt_key_with_on(k, m, mac) {
        Some(code) => super::keys::Combo::new(mods_on(m, mac), code).to_portable(),
        None => String::new(),
    }
}

/// Whether an input method is composing in the focused text field (item 275).
///
/// While a pre-edit is open (Chinese pinyin, Japanese kana, Korean hangul,
/// a dead-key sequence on some systems), the input method owns the keys:
/// Qt hands them to `QInputMethod` first, so no shortcut fires and the field
/// does not see them as edits; Space, Enter or Esc pick or cancel the
/// candidate. winit holds most such keys back already (Windows sends them
/// as `VK_PROCESSKEY`, which egui-winit drops), but not every input method
/// does, so the window drops any key that still arrives while composing.
///
/// Some systems never close a pre-edit that loses focus (macOS sends
/// nothing when the operator clicks elsewhere), so the composition also
/// ends when the focus moves to another widget.
#[derive(Clone, Debug, Default)]
pub struct Composition {
    /// The field the pre-edit is open in.
    open_in: Option<egui::Id>,
}

impl Composition {
    /// True while a pre-edit is open in `focused`.
    pub fn is_open(&self, focused: Option<egui::Id>) -> bool {
        self.open_in.is_some() && self.open_in == focused
    }

    /// Follows `events` for the field that has the focus (`None` when no
    /// text field has it) and removes the keys the input method holds.
    /// Returns how many were removed.
    pub fn filter(&mut self, focused: Option<egui::Id>, events: &mut Vec<egui::Event>) -> usize {
        if self.open_in != focused {
            self.open_in = None;
        }
        let before = events.len();
        events.retain(|event| match event {
            egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                self.open_in = if text.is_empty() { None } else { focused };
                true
            }
            egui::Event::Ime(egui::ImeEvent::Commit(_)) => {
                self.open_in = None;
                true
            }
            egui::Event::Key { .. } => self.open_in.is_none(),
            _ => true,
        });
        before - events.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preedit(text: &str) -> egui::Event {
        egui::Event::Ime(egui::ImeEvent::Preedit {
            text: text.into(),
            active_range_chars: None,
        })
    }

    fn press(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn keys_during_a_pre_edit_belong_to_the_input_method() {
        let field = Some(egui::Id::NULL.with("label"));
        let mut c = Composition::default();
        // Windows Pinyin: F2 and Esc while "ce" is open never reach the map.
        let mut events = vec![preedit("ce"), press(Key::F2, Modifiers::NONE)];
        assert_eq!(c.filter(field, &mut events), 1);
        assert!(c.is_open(field));
        let mut events = vec![press(Key::Escape, Modifiers::NONE), preedit("")];
        assert_eq!(c.filter(field, &mut events), 1);
        assert!(!c.is_open(field));
        // After the commit keys are keys again.
        let mut events = vec![
            preedit("ce"),
            preedit(""),
            egui::Event::Ime(egui::ImeEvent::Commit("é".into())),
            press(Key::F2, Modifiers::NONE),
        ];
        assert_eq!(c.filter(field, &mut events), 0);
    }

    #[test]
    fn a_pre_edit_left_open_ends_when_the_focus_moves() {
        let mut c = Composition::default();
        let label = Some(egui::Id::NULL.with("label"));
        c.filter(label, &mut vec![preedit("ka")]);
        assert!(c.is_open(label));
        // macOS sends nothing when the operator clicks into another field.
        let search = Some(egui::Id::NULL.with("search"));
        let mut events = vec![press(Key::F2, Modifiers::NONE)];
        assert_eq!(c.filter(search, &mut events), 0);
        assert!(!c.is_open(label));
        assert_eq!(
            c.filter(None, &mut vec![press(Key::F3, Modifiers::NONE)]),
            0
        );
    }
    use crate::shortcuts::keys::{key_name, KeySequence};

    #[test]
    fn every_egui_key_qt_knows_has_a_portable_name() {
        for k in Key::ALL {
            if let Some(code) = qt_key(*k) {
                let name = key_name(code).unwrap_or_else(|| panic!("{k:?} has no name"));
                // And reads back as the same key.
                let back = KeySequence::from_portable(&name);
                assert_eq!(back.keys[0].key, code, "{k:?} {name}");
            }
        }
    }

    #[test]
    fn clipboard_events_come_back_as_their_keys() {
        let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
        let mut events = vec![
            egui::Event::Copy,
            egui::Event::Cut,
            egui::Event::Paste("text".into()),
            egui::Event::Text("a".into()),
        ];
        clipboard_keys_on(&mut events, ctrl, false);
        let keys: Vec<_> = events
            .iter()
            .map(|e| match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if *modifiers == ctrl => Some(*key),
                egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) => None,
                _ => Some(Key::Escape),
            })
            .collect();
        // Each event stays (selectable labels copy on it), its key after it.
        assert_eq!(
            keys,
            [
                None,
                Some(Key::C),
                None,
                Some(Key::X),
                None,
                Some(Key::V),
                Some(Key::Escape)
            ]
        );
    }

    /// A Copy held back a frame by the row-key hold already has its key;
    /// a second pass in `handle_keys` adds no second one.
    #[test]
    fn a_second_pass_gives_no_second_key() {
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let mut events = vec![egui::Event::Copy];
        clipboard_keys_on(&mut events, ctrl, false);
        let once = events.clone();
        clipboard_keys_on(&mut events, Modifiers::NONE, false);
        assert_eq!(events, once);
        assert_eq!(events.len(), 2);
    }

    /// Ctrl down, C, C up, Ctrl up, Ctrl down, V, ... all in one frame:
    /// the keys carry Ctrl as it was held at their place, not the frame's
    /// final (empty) state.
    #[test]
    fn a_burst_in_one_frame_keeps_its_modifiers() {
        let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
        let mut events = vec![
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::Copy,
            egui::Event::ModifiersChanged(Modifiers::NONE),
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::Paste("x".into()),
            egui::Event::ModifiersChanged(Modifiers::NONE),
        ];
        clipboard_keys_on(&mut events, Modifiers::NONE, false);
        let keys: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key { key, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            })
            .collect();
        assert_eq!(keys, [(Key::C, ctrl), (Key::V, ctrl)]);
    }

    /// Ctrl held at the start of the frame, released, then C pressed: eframe
    /// sends a plain C key (no Copy), which stays a plain C; a Copy that came
    /// before the release in the same frame keeps Ctrl.
    #[test]
    fn a_release_before_the_key_leaves_it_plain() {
        let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
        let plain_c = egui::Event::Key {
            key: Key::C,
            physical_key: Some(Key::C),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut events = vec![
            egui::Event::ModifiersChanged(Modifiers::NONE),
            plain_c.clone(),
        ];
        clipboard_keys_on(&mut events, ctrl, false);
        assert_eq!(
            events,
            [egui::Event::ModifiersChanged(Modifiers::NONE), plain_c]
        );

        let mut events = vec![
            egui::Event::Copy,
            egui::Event::ModifiersChanged(Modifiers::NONE),
        ];
        clipboard_keys_on(&mut events, ctrl, false);
        assert!(matches!(
            events[1],
            egui::Event::Key { key: Key::C, modifiers, .. } if modifiers == ctrl
        ));
    }

    /// The Windows-only combinations come back as Insert and Delete.
    #[test]
    fn windows_insert_and_delete_combinations_stay_insert_and_delete() {
        let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
        let case = |event: egui::Event, held: Modifiers, after: Vec<egui::Event>| {
            let mut events = vec![event];
            events.extend(after);
            clipboard_keys_on(&mut events, held, true);
            match events[1] {
                egui::Event::Key { key, .. } => key,
                _ => unreachable!(),
            }
        };
        let release = |key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(case(egui::Event::Copy, ctrl, vec![]), Key::C);
        assert_eq!(
            case(egui::Event::Copy, ctrl, vec![release(Key::Insert)]),
            Key::Insert
        );
        assert_eq!(
            case(egui::Event::Copy, ctrl | Modifiers::SHIFT, vec![]),
            Key::Insert
        );
        assert_eq!(
            case(egui::Event::Cut, Modifiers::SHIFT, vec![]),
            Key::Delete
        );
        assert_eq!(
            case(egui::Event::Cut, ctrl | Modifiers::SHIFT, vec![]),
            Key::Delete
        );
        assert_eq!(
            case(egui::Event::Paste("x".into()), Modifiers::SHIFT, vec![]),
            Key::Insert
        );
        assert_eq!(case(egui::Event::Cut, Modifiers::NONE, vec![]), Key::Cut);
    }

    #[test]
    fn emacs_keys_are_not_edits_as_in_qt() {
        let press = |key, modifiers| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        for key in [Key::H, Key::K, Key::U, Key::W] {
            assert!(is_emacs_edit_key(&press(key, ctrl), false), "{key:?}");
        }
        assert!(!is_emacs_edit_key(&press(Key::H, Modifiers::CTRL), true));
        assert!(is_emacs_edit_key(&press(Key::K, Modifiers::CTRL), true));
        // Cmd+W on a Mac is not Control+W.
        assert!(!is_emacs_edit_key(
            &press(Key::W, Modifiers::MAC_CMD | Modifiers::COMMAND),
            true
        ));
        assert!(!is_emacs_edit_key(&press(Key::A, ctrl), false));
        assert!(!is_emacs_edit_key(&press(Key::H, Modifiers::NONE), false));
    }

    #[test]
    fn command_is_ctrl() {
        assert_eq!(
            mods(Modifiers::COMMAND | Modifiers::SHIFT),
            Mods::CTRL | Mods::SHIFT
        );
        assert_eq!(qt_key_with(Key::Tab, Modifiers::SHIFT), Some(key::BACKTAB));
    }

    /// egui's modifiers as egui-winit fills them in for the keys a person
    /// holds: `command` is Command on macOS and Control elsewhere.
    fn held(mac: bool, command_key: bool, control: bool, alt: bool, shift: bool) -> Modifiers {
        Modifiers {
            alt,
            ctrl: control,
            shift,
            mac_cmd: mac && command_key,
            command: if mac { command_key } else { control },
        }
    }

    /// What the Settings dialog stores for a captured hotkey (moved here from
    /// caspar-panel-settings, whose copy of these rules is gone), with the
    /// keys a person presses on each OS: Command on macOS, Control elsewhere.
    // difference: panel-settings/hotkeys-stored-caspar-ui-s-shortcut
    #[test]
    fn key_sequences_read_like_qt() {
        for mac in [false, true] {
            let cmd = held(mac, mac, !mac, false, false);
            let alt = held(mac, false, false, true, false);
            let shift = held(mac, false, false, false, true);
            let os = if mac { "macOS" } else { "Windows/Linux" };
            let text = |k, m| portable_text_on(k, m, mac);
            assert_eq!(text(Key::F1, Modifiers::NONE), "F1", "{os}");
            assert_eq!(text(Key::N, cmd | shift), "Ctrl+Shift+N", "{os}");
            assert_eq!(text(Key::Num1, cmd), "Ctrl+1", "{os}");
            assert_eq!(text(Key::Delete, alt), "Alt+Del", "{os}");
            assert_eq!(text(Key::F1, cmd), "Ctrl+F1", "{os}");
            assert_eq!(text(Key::A, cmd | alt | shift), "Ctrl+Alt+Shift+A", "{os}");
            // QKeySequenceEdit records Shift+Tab as Key_Backtab with Shift held.
            assert_eq!(text(Key::Tab, shift), "Shift+Backtab", "{os}");
        }
        // This OS's own rules are the same as the ones above for it.
        assert_eq!(
            portable_text(Key::N, held(MAC, MAC, !MAC, false, true)),
            "Ctrl+Shift+N"
        );
    }

    // difference: panel-settings/keypad-enter-cannot-captured
    #[test]
    fn enter_is_captured_as_return_and_a_saved_keypad_enter_is_kept() {
        assert_eq!(portable_text(Key::Enter, Modifiers::NONE), "Return");
        // A keypad-Enter hotkey the C++ client saved reads back unchanged.
        let saved = super::super::keys::KeySequence::from_portable("Ctrl+Enter");
        assert_eq!(saved.to_portable(), "Ctrl+Enter");
    }

    /// On a Mac, Command+S is Qt's Ctrl+S and Control+S is Qt's Meta+S.
    #[test]
    fn mac_modifiers_read_like_qt() {
        let text = |k, m| portable_text_on(k, m, true);
        assert_eq!(text(Key::S, Modifiers::MAC_CMD), "Ctrl+S");
        assert_eq!(text(Key::S, Modifiers::CTRL), "Meta+S");
        assert_eq!(
            text(Key::A, held(true, true, true, true, true)),
            "Meta+Ctrl+Alt+Shift+A"
        );
        assert_eq!(qt_key_on(Key::SuperLeft, true), Some(key::CONTROL));
        assert_eq!(qt_key_on(Key::ControlLeft, true), Some(key::META));
    }

    /// The physical keys behind one `NativeText` from the platform oracle:
    /// (Command, Control, Alt, Shift, rest). macOS writes glyphs
    /// (`⌃⌥⇧⌘A`), other systems names joined by `+` (`Ctrl+Alt+A`). Qt
    /// names the Windows/Super key `Meta` there; egui has no modifier for it.
    fn native_keys(native: &str, mac: bool) -> (bool, bool, bool, bool, bool, String) {
        let (mut cmd, mut ctrl, mut alt, mut shift, mut sup) = (false, false, false, false, false);
        let mut rest = native.to_string();
        if mac {
            while let Some(c) = rest.chars().next().filter(|_| rest.chars().count() > 1) {
                match c {
                    '⌘' => cmd = true,
                    '⌃' => ctrl = true,
                    '⌥' => alt = true,
                    '⇧' => shift = true,
                    _ => break,
                }
                rest.remove(0);
            }
        } else {
            while let Some((m, tail)) = rest.split_once('+').filter(|(_, t)| !t.is_empty()) {
                match m {
                    "Ctrl" => ctrl = true,
                    "Alt" => alt = true,
                    "Shift" => shift = true,
                    "Meta" => sup = true,
                    _ => break,
                }
                rest = tail.to_string();
            }
        }
        (cmd, ctrl, alt, shift, sup, rest)
    }

    /// The egui key a modifier key's NativeText stands for on its own.
    fn modifier_key(native: &str, mac: bool) -> Key {
        match (native, mac) {
            ("⌘", true) | ("Meta", false) => Key::SuperLeft,
            ("⌃", true) | ("Control", false) => Key::ControlLeft,
            ("⌥", true) | ("Alt", false) => Key::AltLeft,
            ("⇧", true) | ("Shift", false) => Key::ShiftLeft,
            _ => panic!("no modifier key {native:?}"),
        }
    }

    /// Hold the keys Qt's own NativeText names on each OS, and the text the
    /// Rust side stores must be Qt's PortableText for them. The golden files
    /// are written by `oracle/shortcuts/platform_oracle.cpp` running on that
    /// OS (the shortcuts-oracle workflow regenerates and diffs them on Linux
    /// and macOS), so this checks the macOS rules on every OS.
    #[test]
    fn held_keys_read_like_qt_on_each_os() {
        for (os, mac) in [("linux", false), ("macos", true)] {
            let path = format!(
                "{}/tests/golden/shortcuts/platform-{os}.golden",
                env!("CARGO_MANIFEST_DIR")
            );
            let golden = std::fs::read_to_string(&path).unwrap();
            let mut checked = 0;
            for line in golden.lines() {
                let mut parts = line.split('\t');
                let (case, native, portable) = (
                    parts.next().unwrap(),
                    parts.next().unwrap(),
                    parts.next().unwrap(),
                );
                let got = if case.starts_with("key:") {
                    let code = qt_key_on(modifier_key(native, mac), mac).unwrap();
                    key_name(code).unwrap()
                } else {
                    let (cmd, ctrl, alt, shift, sup, rest) = native_keys(native, mac);
                    if sup {
                        // egui cannot report the Windows/Super key as held.
                        continue;
                    }
                    let k = Key::from_name(&rest).unwrap_or_else(|| panic!("{rest}"));
                    portable_text_on(k, held(mac, cmd, ctrl, alt, shift), mac)
                };
                assert_eq!(got, portable, "{os} {case}: holding {native}");
                checked += 1;
            }
            assert!(checked >= 12, "{os}: only {checked} rows checked");
        }
    }

    // difference: ui/no-keypad-flag-one-enter
    #[test]
    fn every_enter_is_return_and_no_key_is_the_keypads() {
        assert_eq!(qt_key(Key::Enter), Some(key::RETURN));
        for k in Key::ALL {
            assert_ne!(qt_key(*k), Some(key::ENTER), "{k:?}");
        }
        let all = Modifiers {
            alt: true,
            ctrl: true,
            shift: true,
            mac_cmd: true,
            command: true,
        };
        assert!(!mods(all).contains(Mods::KEYPAD));
        // A digit is the main keyboard's: a hotkey stored as Num+1 never
        // matches it.
        let one = super::super::keys::Combo::new(mods(Modifiers::NONE), qt_key(Key::Num1).unwrap());
        let stored = KeySequence::from_portable("Num+1").keys[0];
        assert_ne!(one, stored);
    }
}
