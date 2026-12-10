//! `RundownSeparatorWidget.cpp`: a row that only divides the rundown.

use super::ItemBase;

/// A separator carries nothing beyond the common fields.
#[derive(Debug, Clone, PartialEq)]
pub struct SeparatorItem {
    /// State every command or item shares.
    pub base: ItemBase,
}

impl SeparatorItem {
    /// `executeCommand`'s return: `true` only when the item is disabled
    /// (the early return), otherwise `false`. It never sends anything.
    pub fn execute(&self) -> bool {
        self.base.disabled
    }
}
