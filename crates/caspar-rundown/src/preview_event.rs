//! `PreviewEvent`: the Inspector's "show me this change now".
//!
//! Each mixer Inspector widget fires `EventManager::firePreviewEvent` after it
//! writes a value to the command. Every mixer row widget listening on
//! `EventManager::preview` checks its `selected` flag and, if set, calls its
//! own `executePlay()`. The flag is set on the selected rows of the active
//! rundown only: a rundown that loses focus clears its selection, which
//! clears the flag (`RundownTreeWidget::itemSelectionChanged`).

use crate::effect::Effect;
use crate::item::{types, RundownCommand};
use crate::rundown::Rundown;

impl<C: RundownCommand> Rundown<C> {
    /// `EventManager::preview` reaching this rundown's rows. The caller hands
    /// it to the active rundown only. Pushes one [`Effect::ExecutePlay`] per
    /// selected row whose type answers the event, in document order (the
    /// original's order is the order the row widgets were connected, which
    /// for a rundown loaded from disk is document order).
    ///
    /// A disabled row plays too: the disabled check lives in
    /// `executeCommand`, which this path does not go through. A locked
    /// rundown still answers, as in the original.
    pub fn preview_event(&mut self) {
        for &id in &self.selected {
            if !self.tree.contains(id) {
                continue;
            }
            let item = self.tree.item(id);
            if types::ANSWER_PREVIEW_EVENT.contains(&item.type_name.as_str()) {
                self.effects.push(Effect::ExecutePlay { item: id });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::basic::BasicCommand;
    use crate::item::{types, Item};
    use crate::{Effect, ItemId, Place, Rundown};

    fn row(r: &mut Rundown<BasicCommand>, type_name: &str) -> ItemId {
        let item = Item::new(type_name, type_name, "", "srv", BasicCommand::default());
        r.insert_item(item, Place::AfterCurrent)
    }

    #[test]
    fn selected_mixer_rows_play_in_document_order() {
        let mut r = Rundown::<BasicCommand>::default();
        let opacity = row(&mut r, "OPACITY");
        let movie = row(&mut r, "MOVIE");
        let volume = row(&mut r, "VOLUME");
        let commit = row(&mut r, "COMMIT");
        let _unselected = row(&mut r, "FILL");
        r.select(Some(volume), &[commit, volume, movie, opacity]);
        r.take_effects();
        r.preview_event();
        assert_eq!(
            r.take_effects(),
            [
                Effect::ExecutePlay { item: opacity },
                Effect::ExecutePlay { item: volume },
            ]
        );
    }

    #[test]
    fn nothing_selected_nothing_plays() {
        let mut r = Rundown::<BasicCommand>::default();
        row(&mut r, "OPACITY");
        r.set_current(None);
        r.take_effects();
        r.preview_event();
        assert!(r.take_effects().is_empty());
    }

    #[test]
    fn every_listening_type_answers_and_the_others_do_not() {
        for t in types::ANSWER_PREVIEW_EVENT {
            let mut r = Rundown::<BasicCommand>::default();
            let id = row(&mut r, t);
            r.set_current(Some(id));
            r.take_effects();
            r.preview_event();
            assert_eq!(r.take_effects(), [Effect::ExecutePlay { item: id }], "{t}");
        }
        for t in [
            "COMMIT",
            "KEYER",
            "RESET",
            "MOVIE",
            "TEMPLATE",
            "GROUP",
            "SEPARATOR",
        ] {
            let mut r = Rundown::<BasicCommand>::default();
            let id = row(&mut r, t);
            r.set_current(Some(id));
            r.take_effects();
            r.preview_event();
            assert!(r.take_effects().is_empty(), "{t}");
        }
    }
}
