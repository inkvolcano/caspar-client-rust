//! The rundown's undo history: `QUndoStack` holding `TreeSnapshotCommand`s
//! (`RundownUndoCommands.h`).
//!
//! Every step is two whole rundowns, before and after. The original kept them
//! as compressed XML (`Common/UndoSnapshot`); here they are the detached item
//! data itself, and "did anything change" is a comparison of the two.

/// One undo step.
#[derive(Clone, Debug, PartialEq)]
pub struct UndoStep<S> {
    /// What the step did, as the Edit menu names it.
    pub description: String,
    /// The state before the step.
    pub before: S,
    /// The state after it.
    pub after: S,
    /// Who each row of `before` is, in document order: a key that stays
    /// with a row while it lives and across Undo/Redo, so a restore can tell
    /// which new row is which old one. Empty when not known.
    pub before_keys: Vec<u64>,
    /// The same for `after`.
    pub after_keys: Vec<u64>,
}

/// `QUndoStack`, for the parts the rundown uses.
#[derive(Clone, Debug)]
pub struct UndoStack<S> {
    steps: Vec<UndoStep<S>>,
    /// How many steps are applied: undo takes `steps[index - 1]`.
    index: usize,
    /// 0 is no limit, as in Qt.
    limit: usize,
}

/// `UndoHistoryLimit` when the setting has never been written.
pub const DEFAULT_UNDO_LIMIT: usize = 50;

impl<S> Default for UndoStack<S> {
    fn default() -> Self {
        UndoStack {
            steps: Vec::new(),
            index: 0,
            limit: DEFAULT_UNDO_LIMIT,
        }
    }
}

impl<S> UndoStack<S> {
    /// Creates an `UndoStack` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The limit from the `UndoHistoryLimit` setting: 50 when it is empty,
    /// `QString::toInt` of it otherwise (so text that is not a number is 0,
    /// which is no limit).
    pub fn limit_from_setting(value: &str) -> usize {
        if value.is_empty() {
            return DEFAULT_UNDO_LIMIT;
        }
        qtcompat::to_int(value).map_or(0, |n| n.max(0) as usize)
    }

    /// The limit.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// `QUndoStack::setUndoLimit`. Qt only takes a new limit while the stack
    /// is empty and warns otherwise, so a limit changed in Settings reached a
    /// rundown only if nothing had been done in it yet. Returns whether the
    /// limit was taken.
    pub fn set_limit(&mut self, limit: usize) -> bool {
        if !self.steps.is_empty() {
            return false;
        }
        self.limit = limit;
        true
    }

    /// The count.
    pub fn count(&self) -> usize {
        self.steps.len()
    }

    /// The index.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Whether it can undo.
    pub fn can_undo(&self) -> bool {
        self.index > 0
    }

    /// Whether it can redo.
    pub fn can_redo(&self) -> bool {
        self.index < self.steps.len()
    }

    /// The description of the step undo would take back.
    pub fn undo_text(&self) -> Option<&str> {
        self.index
            .checked_sub(1)
            .map(|at| self.steps[at].description.as_str())
    }

    /// The description of the step redo would apply again.
    pub fn redo_text(&self) -> Option<&str> {
        self.steps
            .get(self.index)
            .map(|step| step.description.as_str())
    }

    /// `QUndoStack::push`: everything that had been undone is dropped, the
    /// step goes on top, and the oldest step goes when the limit is passed.
    pub fn push(&mut self, step: UndoStep<S>) {
        self.steps.truncate(self.index);
        self.steps.push(step);
        self.index = self.steps.len();
        if self.limit > 0 && self.steps.len() > self.limit {
            let excess = self.steps.len() - self.limit;
            self.steps.drain(..excess);
            self.index -= excess;
        }
    }

    /// Steps back and returns the rundown to restore.
    pub fn undo(&mut self) -> Option<&S> {
        if self.index == 0 {
            return None;
        }
        self.index -= 1;
        Some(&self.steps[self.index].before)
    }

    /// Steps forward and returns the rundown to restore.
    pub fn redo(&mut self) -> Option<&S> {
        if self.index >= self.steps.len() {
            return None;
        }
        self.index += 1;
        Some(&self.steps[self.index - 1].after)
    }

    /// [`UndoStack::undo`], with the row keys of the state to restore.
    pub fn undo_keyed(&mut self) -> Option<(&S, &[u64])> {
        if self.index == 0 {
            return None;
        }
        self.index -= 1;
        let step = &self.steps[self.index];
        Some((&step.before, &step.before_keys))
    }

    /// [`UndoStack::redo`], with the row keys of the state to restore.
    pub fn redo_keyed(&mut self) -> Option<(&S, &[u64])> {
        if self.index >= self.steps.len() {
            return None;
        }
        self.index += 1;
        let step = &self.steps[self.index - 1];
        Some((&step.after, &step.after_keys))
    }

    /// Removes everything.
    pub fn clear(&mut self) {
        self.steps.clear();
        self.index = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(description: &str, before: i32, after: i32) -> UndoStep<i32> {
        UndoStep {
            description: description.to_string(),
            before,
            after,
            before_keys: Vec::new(),
            after_keys: Vec::new(),
        }
    }

    #[test]
    fn undo_and_redo_walk_the_steps() {
        let mut stack = UndoStack::new();
        stack.push(step("one", 0, 1));
        stack.push(step("two", 1, 2));
        assert_eq!(stack.undo_text(), Some("two"));
        assert_eq!(stack.undo(), Some(&1));
        assert_eq!(stack.undo(), Some(&0));
        assert_eq!(stack.undo(), None);
        assert_eq!(stack.redo_text(), Some("one"));
        assert_eq!(stack.redo(), Some(&1));
        assert_eq!(stack.redo(), Some(&2));
        assert_eq!(stack.redo(), None);
    }

    #[test]
    fn a_push_drops_what_was_undone() {
        let mut stack = UndoStack::new();
        stack.push(step("one", 0, 1));
        stack.push(step("two", 1, 2));
        stack.undo();
        stack.push(step("three", 1, 3));
        assert_eq!(stack.count(), 2);
        assert!(!stack.can_redo());
        assert_eq!(stack.undo_text(), Some("three"));
    }

    #[test]
    fn the_oldest_step_goes_past_the_limit() {
        let mut stack = UndoStack::new();
        assert!(stack.set_limit(2));
        stack.push(step("one", 0, 1));
        stack.push(step("two", 1, 2));
        stack.push(step("three", 2, 3));
        assert_eq!(stack.count(), 2);
        assert_eq!(stack.undo(), Some(&2));
        assert_eq!(stack.undo(), Some(&1));
        assert_eq!(stack.undo(), None);
    }

    #[test]
    fn a_limit_of_zero_is_no_limit() {
        let mut stack = UndoStack::new();
        stack.set_limit(0);
        for n in 0..200 {
            stack.push(step("n", n, n + 1));
        }
        assert_eq!(stack.count(), 200);
    }

    #[test]
    fn the_limit_is_only_taken_while_the_stack_is_empty() {
        let mut stack = UndoStack::new();
        stack.push(step("one", 0, 1));
        assert!(!stack.set_limit(5));
        assert_eq!(stack.limit(), DEFAULT_UNDO_LIMIT);
        stack.clear();
        assert!(stack.set_limit(5));
    }

    #[test]
    fn the_limit_setting() {
        assert_eq!(UndoStack::<i32>::limit_from_setting(""), 50);
        assert_eq!(UndoStack::<i32>::limit_from_setting("20"), 20);
        assert_eq!(UndoStack::<i32>::limit_from_setting("abc"), 0);
    }
}
