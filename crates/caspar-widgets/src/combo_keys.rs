//! What a `QComboBox` does with a key or a wheel notch, ported from Qt 6.4
//! (`QComboBox::keyPressEvent`, `wheelEvent`, `QComboBoxPrivateContainer::
//! eventFilter` and `QAbstractItemView::keyboardSearch`), with no egui in
//! it so the tests can replay what the real widget did
//! (`oracle/widget_behaviour`, `tests/golden/behaviour.txt`).
//!
//! Closed (the box has the focus):
//!
//! * Up/Page Up and Down/Page Down move one entry (Page keys too, not a
//!   page); Home/End go to the first/last; Alt+Up moves up like Up. Each
//!   move is a change (`currentIndexChanged` + `activated`).
//! * Space, F4 and Alt+Down open the list. Ctrl+Up/Down, Left, Right,
//!   Enter and Esc are left for the dialog (Enter presses its default
//!   button, Esc closes it).
//! * A typed character searches the entries (type-ahead, see
//!   [`KeyboardSearch`]) and selects the match.
//! * The wheel moves one entry per event, whatever its size, without the
//!   focus (it takes the focus: `Qt::WheelFocus`), and not while the list is
//!   open.
//!
//! Open (the list has the keyboard):
//!
//! * Up/Down/Page Up/Page Down/Home/End move the highlight (pages are the
//!   visible rows less one); typing searches from the highlight.
//! * Enter picks the highlight (a change only if it differs: re-picking the
//!   current entry is `activated` alone); Esc, F4 and Alt+Down close it
//!   without picking. Space does nothing.

/// `QApplication::keyboardInputInterval()`: typed characters closer
/// together than this make one search string (seconds).
pub const KEYBOARD_INPUT_INTERVAL: f64 = 0.4;

/// `QComboBox::maxVisibleItems()`: the most rows the drop-down list shows
/// before it scrolls.
pub const MAX_VISIBLE_ITEMS: usize = 10;

/// A key as the combo box sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComboKey {
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Home.
    Home,
    /// End.
    End,
    /// F4.
    F4,
    /// Space (`QPlatformTheme::ButtonPressKeys`).
    Space,
    /// Return or Enter.
    Enter,
    /// Escape.
    Escape,
    /// Any other key; its text, if it has one, comes with the press.
    Other,
}

/// One key press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Press<'a> {
    /// The key.
    pub key: ComboKey,
    /// Alt held.
    pub alt: bool,
    /// Ctrl (Cmd on macOS) held.
    pub ctrl: bool,
    /// The text the key types, for type-ahead (`QKeyEvent::text`).
    pub text: &'a str,
}

/// What a key does to a closed box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// Open the list.
    Open,
    /// Select this entry: a change (`currentIndexChanged`, `activated`).
    Select(usize),
    /// The box used the key and nothing changed.
    Accepted,
    /// The box did not use the key: it goes on to the dialog.
    Ignored,
}

/// What a key does to the open list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// Close the list and pick this entry (`activated`, and a change if it
    /// is not the current one).
    Pick(usize),
    /// Close the list, nothing picked.
    Close,
    /// Move the highlight here.
    Highlight(usize),
    /// Nothing happens.
    Nothing,
}

/// Type-ahead: `QAbstractItemView::keyboardSearch`, which a closed
/// `QComboBox` also uses. Characters typed within
/// [`KEYBOARD_INPUT_INTERVAL`] of each other make one search string; a new
/// string starts after the current entry, so pressing `L` again later goes
/// from Lemon to Lime. Qt 6's "same key" rule skips a row when every
/// character typed so far is the same, but still searches the whole string,
/// so `bb` typed quickly finds nothing and the selection stays.
#[derive(Clone, Debug, Default)]
pub struct KeyboardSearch {
    input: String,
    last: Option<f64>,
}

impl KeyboardSearch {
    /// Types `text` at time `now` (seconds) with `current` the selected or
    /// highlighted row; returns the row to select, if any matched.
    pub fn search(
        &mut self,
        text: &str,
        now: f64,
        current: Option<usize>,
        count: usize,
        entry: &dyn Fn(usize) -> String,
    ) -> Option<usize> {
        if count == 0 {
            return None;
        }
        let mut start = current.unwrap_or(0);
        let elapsed = self.last.map(|t| now - t);
        self.last = Some(now);
        let mut skip_row = false;
        match elapsed {
            Some(e) if !text.is_empty() && e <= KEYBOARD_INPUT_INTERVAL => {
                self.input.push_str(text)
            }
            _ => {
                self.input = text.to_string();
                skip_row = current.is_some();
            }
        }
        // Qt counts UTF-16 units; a non-BMP character is two units that are
        // not the same, so it is never a "same key" string.
        let units: Vec<u16> = self.input.encode_utf16().collect();
        if units.len() > 1 {
            let last = units[units.len() - 1];
            if units.iter().all(|&u| u == last) {
                skip_row = true;
            }
        }
        if skip_row {
            start = if start + 1 < count { start + 1 } else { 0 };
        }
        // QAbstractItemModel::match(start, DisplayRole, input): starts-with,
        // case-insensitive, wrapping. Every entry here is enabled.
        (0..count)
            .map(|i| (start + i) % count)
            .find(|&row| qtcompat::string::starts_with_case_insensitive(&entry(row), &self.input))
    }

    /// Forgets the string typed so far (the box lost the focus).
    pub fn reset(&mut self) {
        self.input.clear();
        self.last = None;
    }
}

/// `QComboBox::keyPressEvent` on a closed, non-editable box.
pub fn closed_key(
    press: &Press<'_>,
    current: Option<usize>,
    count: usize,
    search: &mut KeyboardSearch,
    now: f64,
    entry: &dyn Fn(usize) -> String,
) -> Closed {
    // ButtonPressKeys (Space) come before anything else.
    if press.key == ComboKey::Space {
        return Closed::Open;
    }
    let cur = current.map_or(-1, |c| c as i64);
    let n = count as i64;
    let target = match press.key {
        ComboKey::Up if press.ctrl => return Closed::Ignored,
        ComboKey::Up | ComboKey::PageUp => cur - 1,
        ComboKey::Down if press.alt => return Closed::Open,
        ComboKey::Down if press.ctrl => return Closed::Ignored,
        ComboKey::Down | ComboKey::PageDown => cur + 1,
        ComboKey::Home => 0,
        ComboKey::End => n - 1,
        ComboKey::F4 if !press.alt && !press.ctrl => return Closed::Open,
        ComboKey::F4 => return Closed::Accepted,
        ComboKey::Enter | ComboKey::Escape => return Closed::Ignored,
        ComboKey::Space => unreachable!(),
        ComboKey::Other => {
            if press.text.is_empty() {
                return Closed::Ignored;
            }
            return match search.search(press.text, now, current, count, entry) {
                Some(row) if Some(row) != current => Closed::Select(row),
                _ => Closed::Accepted,
            };
        }
    };
    if (0..n).contains(&target) && target != cur {
        Closed::Select(target as usize)
    } else {
        Closed::Accepted
    }
}

/// A key while the list is open: the container's event filter, then the
/// list view's own keys. `page` is the number of rows the list shows.
pub fn open_key(
    press: &Press<'_>,
    highlight: Option<usize>,
    count: usize,
    page: usize,
    search: &mut KeyboardSearch,
    now: f64,
    entry: &dyn Fn(usize) -> String,
) -> Open {
    match press.key {
        ComboKey::Enter => return highlight.map_or(Open::Nothing, Open::Pick),
        ComboKey::Down if press.alt => return Open::Close,
        ComboKey::F4 | ComboKey::Escape => return Open::Close,
        _ => {}
    }
    if count == 0 {
        return Open::Nothing;
    }
    let last = count - 1;
    let hl = highlight.unwrap_or(0);
    let step = page.saturating_sub(1).max(1);
    let row = match press.key {
        ComboKey::Up => hl.saturating_sub(1),
        ComboKey::Down => (hl + 1).min(last),
        ComboKey::PageUp => hl.saturating_sub(step),
        ComboKey::PageDown => (hl + step).min(last),
        ComboKey::Home => 0,
        ComboKey::End => last,
        ComboKey::Space | ComboKey::Other => {
            // QListView: Space selects, which a combo list already is; text
            // searches. Space's text " " matches nothing in practice, but
            // Qt does search it: an entry that starts with a space is found.
            let text = if press.key == ComboKey::Space {
                " "
            } else {
                press.text
            };
            if text.is_empty() || press.ctrl {
                return Open::Nothing;
            }
            match search.search(text, now, highlight, count, entry) {
                Some(row) => row,
                None => return Open::Nothing,
            }
        }
        _ => return Open::Nothing,
    };
    if Some(row) == highlight {
        Open::Nothing
    } else {
        Open::Highlight(row)
    }
}

/// `QComboBox::wheelEvent`: one entry per event, up for a positive delta.
/// `None` when the box stays (at the end, or no delta).
pub fn wheel(delta_y: f32, current: Option<usize>, count: usize) -> Option<usize> {
    let cur = current.map_or(-1, |c| c as i64);
    let next = if delta_y > 0.0 {
        cur - 1
    } else if delta_y < 0.0 {
        cur + 1
    } else {
        return None;
    };
    ((0..count as i64).contains(&next) && next != cur).then_some(next as usize)
}

/// The first visible row after `row` is scrolled into a list showing
/// `visible` rows from `first` (`QAbstractItemView::EnsureVisible`).
pub fn ensure_visible(first: usize, row: usize, visible: usize) -> usize {
    if row < first {
        row
    } else if visible > 0 && row >= first + visible {
        row + 1 - visible
    } else {
        first
    }
}

/// `QApplication::doubleClickInterval()`: a button release this soon after
/// the mouse opened the list does not pick (seconds).
pub const DOUBLE_CLICK_INTERVAL: f64 = 0.4;

/// What one input did to the box, as the original's signals tell it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// `currentIndexChanged`: the current entry is another one now.
    pub changed: bool,
    /// `activated`: the operator chose an entry (also the current one again).
    pub activated: Option<usize>,
    /// The box did not use the key: it goes on to the dialog.
    pub ignored: bool,
}

/// A combo box's state between frames: the list, its highlight and scroll,
/// and the type-ahead string. The widget feeds it keys, wheel notches and
/// the mouse; the tests feed it what the Qt oracle did.
#[derive(Clone, Debug, Default)]
pub struct ComboModel {
    /// The list is open.
    pub open: bool,
    /// The highlighted row of the open list.
    pub highlight: Option<usize>,
    /// The first row the open list shows.
    pub first: usize,
    /// Type-ahead, shared by the closed box and its list (one view in Qt).
    pub search: KeyboardSearch,
    opened_at: f64,
    from_mouse: bool,
    pressed_in_list: bool,
    moved_far: bool,
}

impl ComboModel {
    /// `QComboBox::showPopup`: the highlight on the current entry, scrolled
    /// into the `visible` rows.
    pub fn open(&mut self, current: Option<usize>, visible: usize, now: f64, from_mouse: bool) {
        self.open = true;
        self.highlight = current;
        self.first = ensure_visible(0, current.unwrap_or(0), visible);
        self.opened_at = now;
        self.from_mouse = from_mouse;
        self.pressed_in_list = false;
        self.moved_far = false;
    }

    /// `hidePopup`.
    pub fn close(&mut self) {
        self.open = false;
    }

    fn pick(&mut self, row: usize, current: &mut Option<usize>) -> Outcome {
        self.close();
        let changed = *current != Some(row);
        *current = Some(row);
        Outcome {
            changed,
            activated: Some(row),
            ignored: false,
        }
    }

    /// A key press while the box has the focus.
    #[allow(clippy::too_many_arguments)]
    pub fn key(
        &mut self,
        press: &Press<'_>,
        current: &mut Option<usize>,
        count: usize,
        visible: usize,
        now: f64,
        entry: &dyn Fn(usize) -> String,
    ) -> Outcome {
        if self.open {
            match open_key(
                press,
                self.highlight,
                count,
                visible,
                &mut self.search,
                now,
                entry,
            ) {
                Open::Pick(row) => return self.pick(row, current),
                Open::Close => self.close(),
                Open::Highlight(row) => {
                    self.highlight = Some(row);
                    self.first = ensure_visible(self.first, row, visible);
                }
                Open::Nothing => {}
            }
            return Outcome::default();
        }
        match closed_key(press, *current, count, &mut self.search, now, entry) {
            Closed::Open => {
                self.open(*current, visible, now, false);
                Outcome::default()
            }
            Closed::Select(row) => {
                *current = Some(row);
                Outcome {
                    changed: true,
                    activated: Some(row),
                    ignored: false,
                }
            }
            Closed::Accepted => Outcome::default(),
            Closed::Ignored => Outcome {
                ignored: true,
                ..Outcome::default()
            },
        }
    }

    /// One wheel event over the box. The open list takes no wheel here (it
    /// scrolls itself).
    pub fn wheel(&mut self, delta_y: f32, current: &mut Option<usize>, count: usize) -> Outcome {
        if self.open {
            return Outcome::default();
        }
        match wheel(delta_y, *current, count) {
            Some(row) => {
                *current = Some(row);
                Outcome {
                    changed: true,
                    activated: Some(row),
                    ignored: false,
                }
            }
            None => Outcome::default(),
        }
    }

    /// The mouse is over `row` of the open list (Qt tracks it).
    pub fn hover(&mut self, row: usize) {
        if self.open {
            self.highlight = Some(row);
        }
    }

    /// The mouse moved `distance` (Manhattan, points) from where the press
    /// that opened the list was: past 9 the release may pick at once.
    pub fn pointer_moved(&mut self, distance: f32) {
        if distance > 9.0 {
            self.moved_far = true;
        }
    }

    /// The button went down inside the open list.
    pub fn press_in_list(&mut self) {
        self.pressed_in_list = true;
    }

    /// The button came up over `row` of the open list: picks it, unless the
    /// list opened under 400 ms ago and either no press came inside the list
    /// since (`maybeIgnoreMouseButtonRelease`: the release of the opening
    /// click) or the mouse opened it and has not moved 10 points
    /// (`blockMouseReleaseTimer`).
    pub fn release_on(&mut self, row: usize, current: &mut Option<usize>, now: f64) -> Outcome {
        if !self.open {
            return Outcome::default();
        }
        self.highlight = Some(row);
        let soon = now - self.opened_at < DOUBLE_CLICK_INTERVAL;
        let ignored = soon && !self.pressed_in_list;
        let blocked = soon && self.from_mouse && !self.moved_far;
        if ignored || blocked {
            return Outcome::default();
        }
        self.pick(row, current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: [&str; 5] = ["Apple", "Banana", "Blueberry", "Cherry", "cherry pie"];

    fn entry(i: usize) -> String {
        ITEMS[i].to_string()
    }

    fn typed(t: &str) -> Press<'_> {
        Press {
            key: ComboKey::Other,
            alt: false,
            ctrl: false,
            text: t,
        }
    }

    #[test]
    fn the_same_key_again_later_goes_to_the_next_match() {
        let mut s = KeyboardSearch::default();
        assert_eq!(s.search("b", 0.0, Some(0), 5, &entry), Some(1));
        assert_eq!(s.search("b", 1.0, Some(1), 5, &entry), Some(2));
        assert_eq!(s.search("b", 2.0, Some(2), 5, &entry), Some(1), "wraps");
    }

    #[test]
    fn the_same_key_quickly_finds_nothing_in_qt_6() {
        let mut s = KeyboardSearch::default();
        assert_eq!(s.search("b", 0.0, Some(0), 5, &entry), Some(1));
        assert_eq!(s.search("b", 0.1, Some(1), 5, &entry), None);
    }

    #[test]
    fn quick_keys_make_one_string_case_insensitively() {
        let mut s = KeyboardSearch::default();
        assert_eq!(s.search("C", 0.0, Some(0), 5, &entry), Some(3));
        assert_eq!(s.search("H", 0.3, Some(3), 5, &entry), Some(3));
        assert_eq!(s.search("E", 0.6, Some(3), 5, &entry), Some(3));
        assert_eq!(s.search("R", 0.9, Some(3), 5, &entry), Some(3));
        assert_eq!(s.search("R", 1.0, Some(3), 5, &entry), Some(3));
        assert_eq!(s.search("Y", 1.1, Some(3), 5, &entry), Some(3));
        assert_eq!(s.search(" ", 1.2, Some(3), 5, &entry), Some(4));
    }

    #[test]
    fn closed_keys() {
        let mut s = KeyboardSearch::default();
        let key = |key, alt, ctrl| Press {
            key,
            alt,
            ctrl,
            text: "",
        };
        let c = |p: Press<'_>, s: &mut KeyboardSearch| closed_key(&p, Some(2), 5, s, 0.0, &entry);
        assert_eq!(
            c(key(ComboKey::PageDown, false, false), &mut s),
            Closed::Select(3)
        );
        assert_eq!(c(key(ComboKey::Up, true, false), &mut s), Closed::Select(1));
        assert_eq!(c(key(ComboKey::Down, true, false), &mut s), Closed::Open);
        assert_eq!(c(key(ComboKey::Up, false, true), &mut s), Closed::Ignored);
        assert_eq!(
            c(key(ComboKey::Enter, false, false), &mut s),
            Closed::Ignored
        );
        assert_eq!(c(key(ComboKey::Space, false, false), &mut s), Closed::Open);
        assert_eq!(c(typed("x"), &mut s), Closed::Accepted);
    }

    #[test]
    fn the_wheel_moves_one_entry_and_stops_at_the_ends() {
        assert_eq!(wheel(-1.0, Some(2), 5), Some(3));
        assert_eq!(wheel(240.0, Some(2), 5), Some(1));
        assert_eq!(wheel(-1.0, Some(4), 5), None);
        assert_eq!(wheel(1.0, Some(0), 5), None);
    }
}
