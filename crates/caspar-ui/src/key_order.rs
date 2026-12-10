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

use eframe::egui::{self, Event, Key, Modifiers};

/// The events held back from one frame for the next.
#[derive(Debug, Default)]
pub struct KeyOrder {
    held: Vec<Event>,
}

/// Keys the tree takes in a run and walks one after the other
/// (`rows::cursor_step_from`): the plain cursor keys.
fn walked_in_a_run(key: Key, modifiers: Modifiers) -> bool {
    !modifiers.command
        && !modifiers.ctrl
        && !modifiers.alt
        && matches!(
            key,
            Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown
        )
}

/// Keys that change the current row or the visible rows: the cursor keys
/// with any modifiers (Ctrl+Home is Go to Top), and Left and Right
/// (collapse, expand).
fn changes_rows(key: Key) -> bool {
    matches!(
        key,
        Key::ArrowUp
            | Key::ArrowDown
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
            | Key::ArrowLeft
            | Key::ArrowRight
    )
}

/// Splits `events` after the keys that change the rows when anything else
/// a key does follows them: another key's press or release (a playout key
/// fires on its release with Settings > Hotkeys on release), a clipboard
/// key, or a row key the tree cannot walk in the same run (Ctrl+Home,
/// Left, Right, or any row key after those). Returns what follows.
pub fn split_after_row_keys(events: &mut Vec<Event>) -> Vec<Event> {
    // A row key has been pressed; `walkable`: only plain cursor keys so far.
    let mut moved = false;
    let mut walkable = true;
    for (at, event) in events.iter().enumerate() {
        let split = match event {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let split = moved && !(walkable && walked_in_a_run(*key, *modifiers));
                if !split && changes_rows(*key) {
                    moved = true;
                    walkable &= walked_in_a_run(*key, *modifiers);
                }
                split
            }
            egui::Event::Key {
                key,
                pressed: false,
                ..
            } => moved && !changes_rows(*key),
            egui::Event::Cut | egui::Event::Copy | egui::Event::Paste(_) => moved,
            _ => false,
        };
        if split {
            return events.split_off(at);
        }
    }
    Vec::new()
}

impl KeyOrder {
    /// At the start of a frame, before anything reads the keys: puts what
    /// the last frame held back in front of this frame's events, then holds
    /// back what has to wait again, and asks for the frame that takes it.
    ///
    /// Cut, Copy and Paste held back become their keys now, with this
    /// frame's modifiers (Ctrl is down now; it may be up in the next one),
    /// as `handle_keys` makes them outside a text field.
    pub fn apply(&mut self, ctx: &egui::Context) {
        let mut earlier = std::mem::take(&mut self.held);
        let in_text_field = ctx.text_edit_focused();
        let held = ctx.input_mut(|i| {
            if !earlier.is_empty() {
                earlier.append(&mut i.events);
                i.events = earlier;
            }
            let mut held = split_after_row_keys(&mut i.events);
            if !in_text_field {
                crate::shortcuts::egui_input::clipboard_keys(&mut held, i.modifiers);
            }
            held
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

    fn press_with(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn a_release_after_down_waits_too() {
        // Settings > Hotkeys on release: F2 held, Down, F2 let go.
        let mut events = vec![
            press(Key::F2),
            press(Key::ArrowDown),
            release(Key::ArrowDown),
            release(Key::F2),
        ];
        let held = split_after_row_keys(&mut events);
        assert_eq!(held, [release(Key::F2)]);
    }

    #[test]
    fn go_to_top_and_expand_end_the_run() {
        let mut events = vec![
            press_with(Key::Home, Modifiers::CTRL),
            press(Key::ArrowDown),
        ];
        assert_eq!(split_after_row_keys(&mut events), [press(Key::ArrowDown)]);
        let mut events = vec![press(Key::ArrowRight), press(Key::ArrowDown)];
        assert_eq!(split_after_row_keys(&mut events), [press(Key::ArrowDown)]);
        // Left collapses the current row: Down has to have moved it first.
        let mut events = vec![
            press(Key::ArrowDown),
            press(Key::ArrowLeft),
            press(Key::ArrowDown),
        ];
        let mut next = split_after_row_keys(&mut events);
        assert_eq!(events, [press(Key::ArrowDown)]);
        assert_eq!(split_after_row_keys(&mut next), [press(Key::ArrowDown)]);
    }

    #[test]
    fn a_copy_after_down_waits_and_keeps_its_ctrl() {
        let ctx = egui::Context::default();
        let mut order = KeyOrder::default();
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let frame = |mut events: Vec<Event>, modifiers: Modifiers, order: &mut KeyOrder| {
            events.insert(0, Event::ModifiersChanged(modifiers));
            let mut seen = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    order.apply(ui.ctx());
                    seen = ui.ctx().input(|i| i.events.clone());
                },
            );
            output.textures_delta.clear();
            seen.retain(|e| !matches!(e, Event::ModifiersChanged(_)));
            seen
        };
        let first = frame(vec![press(Key::ArrowDown), Event::Copy], ctrl, &mut order);
        assert_eq!(first, [press(Key::ArrowDown)]);
        // Ctrl is up by the next frame; the Copy is still Ctrl+C.
        let second = frame(Vec::new(), Modifiers::NONE, &mut order);
        // The Copy stays (a selected label copies from it) with its key
        // after it, given once here and not again by `handle_keys`.
        assert_eq!(
            second,
            [
                Event::Copy,
                Event::Key {
                    key: Key::C,
                    physical_key: Some(Key::C),
                    pressed: true,
                    repeat: false,
                    modifiers: ctrl,
                }
            ]
        );
    }
}
