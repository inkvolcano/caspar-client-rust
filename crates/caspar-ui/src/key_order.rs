//! Keys of one frame, one after the other, as Qt has them.
//!
//! Qt delivers key events one at a time: Down moves the rundown's current
//! row before the F2 pressed after it is looked at, so F2 plays the row Down
//! moved to. egui hands a frame all its events at once, and the window runs
//! its shortcuts ([`crate::app`]'s `handle_keys`) before the rundown tree
//! reads its arrow keys, so Down and F2 in the same frame (fast typing, a
//! remote keyboard, a busy machine) played the row that was current before
//! Down. [`KeyOrder`] holds back every event after the first key press that
//! follows a key moving the current row, and gives them to the next frame:
//! the tree then moves the row in this frame and the shortcut runs on the
//! moved row in the next. Several arrow keys in a row stay together (the
//! tree walks them in order, `rows::cursor_step_from`).

use eframe::egui::{self, Event, Key};

/// The events held back from one frame for the next.
#[derive(Debug, Default)]
pub struct KeyOrder {
    held: Vec<Event>,
}

/// Keys that move the rundown's current row (`QAbstractItemView`'s cursor
/// keys).
fn moves_current_row(key: Key) -> bool {
    matches!(
        key,
        Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown
    )
}

/// Splits `events` after the keys that move the current row when another
/// key press follows them: returns that press and everything after it.
pub fn split_after_row_keys(events: &mut Vec<Event>) -> Vec<Event> {
    let mut moved = false;
    for (at, event) in events.iter().enumerate() {
        if let Event::Key {
            key, pressed: true, ..
        } = event
        {
            if moves_current_row(*key) {
                moved = true;
            } else if moved {
                return events.split_off(at);
            }
        }
    }
    Vec::new()
}

impl KeyOrder {
    /// At the start of a frame, before anything reads the keys: puts what
    /// the last frame held back in front of this frame's events, then holds
    /// back what has to wait again, and asks for the frame that takes it.
    pub fn apply(&mut self, ctx: &egui::Context) {
        let mut earlier = std::mem::take(&mut self.held);
        let held = ctx.input_mut(|i| {
            if !earlier.is_empty() {
                earlier.append(&mut i.events);
                i.events = earlier;
            }
            split_after_row_keys(&mut i.events)
        });
        if !held.is_empty() {
            ctx.request_repaint();
        }
        self.held = held;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    fn press(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    fn release(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn a_key_after_down_waits_for_the_next_frame() {
        let mut events = vec![
            press(Key::ArrowDown),
            release(Key::ArrowDown),
            press(Key::F2),
            release(Key::F2),
        ];
        let held = split_after_row_keys(&mut events);
        assert_eq!(events, [press(Key::ArrowDown), release(Key::ArrowDown)]);
        assert_eq!(held, [press(Key::F2), release(Key::F2)]);
    }

    #[test]
    fn arrow_keys_together_and_keys_before_them_stay() {
        let mut events = vec![
            press(Key::F2),
            press(Key::ArrowDown),
            press(Key::ArrowDown),
            press(Key::End),
        ];
        assert!(split_after_row_keys(&mut events).is_empty());
        assert_eq!(events.len(), 4);
    }

    #[test]
    fn each_frame_lets_one_move_through() {
        // Down, F2, Up, F3: Down this frame, F2 and Up the next, F3 the one after.
        let mut events = vec![
            press(Key::ArrowDown),
            press(Key::F2),
            press(Key::ArrowUp),
            press(Key::F3),
        ];
        let mut next = split_after_row_keys(&mut events);
        assert_eq!(events, [press(Key::ArrowDown)]);
        let last = split_after_row_keys(&mut next);
        assert_eq!(next, [press(Key::F2), press(Key::ArrowUp)]);
        assert_eq!(last, [press(Key::F3)]);
    }
}
