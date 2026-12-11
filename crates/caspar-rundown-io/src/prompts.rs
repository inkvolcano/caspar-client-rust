//! "You have unsaved changes": the prompts of
//! `RundownWidget::deleteTabFromPane` and
//! `RundownWidget::checkForSaveBeforeQuit`, as data the shell shows.

/// A Yes / No / Cancel question (`QMessageBox` with the attention icon;
/// none of its buttons takes keyboard focus).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// The window title.
    pub title: &'static str,
    /// The question.
    pub text: String,
}

/// The buttons of a [`Prompt`], in the order they are shown.
pub const BUTTONS: [(&str, Answer); 3] = [
    ("Yes", Answer::Yes),
    ("No", Answer::No),
    ("Cancel", Answer::Cancel),
];

/// How a [`Prompt`] was answered. Escape and the close box are Cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Save, then go on.
    Yes,
    /// Go on without saving.
    No,
    /// Do not close or quit after all.
    Cancel,
}

/// The question `deleteTabFromPane` asks before closing a tab that
/// [`check_for_save`](crate::RundownFile::check_for_save) says has unsaved
/// changes. `tab_text` is the tab's text as shown, lock mark included.
///
/// On Yes the shell runs the save (`save_request(false)` / `save_to`) and
/// then closes the tab whatever came of it, as the original does; on No it
/// closes the tab; on Cancel it does nothing.
pub fn close_prompt(tab_text: &str) -> Prompt {
    Prompt {
        title: "Close Rundown",
        text: format!(
            "You have unsaved changes in your {tab_text} rundown. Do you want to save before you close?"
        ),
    }
}

/// The question `checkForSaveBeforeQuit` asks for each unsaved tab.
pub fn quit_prompt(tab_text: &str) -> Prompt {
    Prompt {
        title: "Quit Application",
        text: format!(
            "You have unsaved changes in your {tab_text} rundown. Do you want to save it before you quit?"
        ),
    }
}

/// What the shell does next while quitting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuitStep<K> {
    /// Show this prompt for this tab and pass the answer to
    /// [`QuitCheck::answer`].
    Ask(K, Prompt),
    /// The answer was Yes: save this tab (`save_request(false)`, then
    /// `save_to` with the path or the dialog's answer). Saved: call
    /// [`QuitCheck::next`] again. Not saved (the save dialog was cancelled
    /// or the file could not be written): stop quitting, as for Cancel. The
    /// original quits all the same and the rundown is lost (DIFFERENCES.md).
    Save(K),
    /// Every unsaved rundown has been offered and either saved or knowingly
    /// abandoned: the recovery copies have been removed, close the window.
    Quit,
    /// Cancel was pressed: stay open. The recovery copies are untouched, and
    /// this check is over; quitting again starts a new one.
    Abort,
}

/// `RundownWidget::checkForSaveBeforeQuit()` as steps, because a prompt here
/// cannot block the way `QMessageBox::exec()` does.
///
/// `K` names a tab. Make one with every open tab, the primary pane's first,
/// then the secondary's, each in tab order; then follow [`next`](Self::next).
#[derive(Debug, Clone)]
pub struct QuitCheck<K> {
    tabs: std::collections::VecDeque<K>,
    asking: Option<K>,
    done: bool,
    aborted: bool,
    clear: bool,
    keep: Vec<String>,
}

impl<K: Clone> QuitCheck<K> {
    /// Starts the check over these tabs.
    pub fn new(tabs: impl IntoIterator<Item = K>) -> Self {
        QuitCheck {
            tabs: tabs.into_iter().collect(),
            asking: None,
            done: false,
            aborted: false,
            clear: true,
            keep: Vec::new(),
        }
    }

    /// Leaves these recovery copies when the check ends in
    /// [`QuitStep::Quit`]: ones a crashed run left that this run has not
    /// recovered or deleted (see [`crate::autosave::clear_except`]).
    pub fn keeping(mut self, keep: Vec<String>) -> Self {
        self.keep = keep;
        self
    }

    /// Removes no recovery copies at all: for a window that does not
    /// auto-save (no database), whose quit says nothing about them.
    pub fn without_clearing(mut self) -> Self {
        self.clear = false;
        self
    }

    /// The next step. `unsaved` answers, for a tab, `check_for_save` and the
    /// tab's text; it is asked when the tab's turn comes, so a tab saved by
    /// an earlier answer is seen as it is by then. `None` for a tab that has
    /// since gone.
    ///
    /// `home` is where the recovery copies are removed from when the check
    /// ends in [`QuitStep::Quit`].
    pub fn next(
        &mut self,
        home: &str,
        mut unsaved: impl FnMut(&K) -> Option<(bool, String)>,
    ) -> QuitStep<K> {
        if self.aborted {
            return QuitStep::Abort;
        }
        if self.done {
            return QuitStep::Quit;
        }
        if let Some(tab) = &self.asking {
            // Still waiting for an answer to this one.
            if let Some((_, text)) = unsaved(tab) {
                return QuitStep::Ask(tab.clone(), quit_prompt(&text));
            }
            self.asking = None;
        }

        while let Some(tab) = self.tabs.pop_front() {
            if let Some((true, text)) = unsaved(&tab) {
                self.asking = Some(tab.clone());
                return QuitStep::Ask(tab, quit_prompt(&text));
            }
        }

        // Leaving the copies would make the next launch offer back work the
        // operator just chose to drop.
        if self.clear {
            crate::autosave::clear_except(home, &self.keep);
        }
        self.done = true;
        QuitStep::Quit
    }

    /// The answer to the prompt [`next`](Self::next) last gave. Returns
    /// [`QuitStep::Save`] or [`QuitStep::Abort`], or `None` when there is
    /// nothing to do but call `next` again.
    pub fn answer(&mut self, answer: Answer) -> Option<QuitStep<K>> {
        let tab = self.asking.take()?;
        match answer {
            Answer::Yes => Some(QuitStep::Save(tab)),
            Answer::No => None,
            Answer::Cancel => {
                self.tabs.clear();
                self.aborted = true;
                Some(QuitStep::Abort)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wording_is_the_originals() {
        let close = close_prompt("Evening news");
        assert_eq!(close.title, "Close Rundown");
        assert_eq!(
            close.text,
            "You have unsaved changes in your Evening news rundown. Do you want to save before you close?"
        );
        let quit = quit_prompt("Evening news");
        assert_eq!(quit.title, "Quit Application");
        assert_eq!(
            quit.text,
            "You have unsaved changes in your Evening news rundown. Do you want to save it before you quit?"
        );
        assert_eq!(BUTTONS.map(|(label, _)| label), ["Yes", "No", "Cancel"]);
    }

    #[test]
    fn nothing_unsaved_quits_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        let mut check = QuitCheck::new([1, 2]);
        assert_eq!(
            check.next(&home, |_| Some((false, String::new()))),
            QuitStep::Quit
        );
        assert_eq!(
            check.next(&home, |_| Some((true, String::new()))),
            QuitStep::Quit
        );
    }

    #[test]
    fn asking_again_before_an_answer_repeats_the_question() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        let mut check = QuitCheck::new(["a", "b"]);
        let unsaved = |tab: &&str| Some((true, tab.to_uppercase()));
        assert_eq!(
            check.next(&home, unsaved),
            QuitStep::Ask("a", quit_prompt("A"))
        );
        assert_eq!(
            check.next(&home, unsaved),
            QuitStep::Ask("a", quit_prompt("A"))
        );
        assert_eq!(check.answer(Answer::No), None);
        assert_eq!(
            check.next(&home, unsaved),
            QuitStep::Ask("b", quit_prompt("B"))
        );
        assert_eq!(check.answer(Answer::Yes), Some(QuitStep::Save("b")));
        assert_eq!(check.answer(Answer::Yes), None);
        assert_eq!(check.next(&home, unsaved), QuitStep::Quit);
    }

    #[test]
    fn cancel_ends_the_check_without_quitting_or_clearing() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        let folder = crate::autosave::directory(&home);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(format!("{folder}/Show.xml"), "x").unwrap();

        let mut check = QuitCheck::new(["a", "b"]);
        let unsaved = |tab: &&str| Some((true, tab.to_string()));
        assert!(matches!(check.next(&home, unsaved), QuitStep::Ask("a", _)));
        assert_eq!(check.answer(Answer::Cancel), Some(QuitStep::Abort));
        assert_eq!(check.next(&home, unsaved), QuitStep::Abort);
        assert_eq!(crate::autosave::pending(&home).len(), 1);
    }

    #[test]
    fn a_quit_can_keep_some_copies_or_leave_them_all() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        let folder = crate::autosave::directory(&home);
        std::fs::create_dir_all(&folder).unwrap();
        let crash = format!("{folder}/Crash.xml");
        let mine = format!("{folder}/Mine.xml");
        let part = format!("{folder}/Mine.xml.part");
        for path in [&crash, &mine, &part] {
            std::fs::write(path, "x").unwrap();
        }
        let saved = |_: &&str| Some((false, String::new()));

        let mut check = QuitCheck::new(["a"]).without_clearing();
        assert_eq!(check.next(&home, saved), QuitStep::Quit);
        assert_eq!(crate::autosave::pending(&home).len(), 2);

        let mut check = QuitCheck::new(["a"]).keeping(vec![crash.clone()]);
        assert_eq!(check.next(&home, saved), QuitStep::Quit);
        assert_eq!(
            crate::autosave::pending(&home),
            std::slice::from_ref(&crash)
        );
        assert!(!std::path::Path::new(&part).exists());
    }
}
