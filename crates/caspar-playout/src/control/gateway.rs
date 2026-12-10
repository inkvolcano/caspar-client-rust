//! `RundownAutoPlayGatewayWidget.cpp`, `RundownCommandGatewayWidget.cpp` and
//! `RundownFocusGatewayWidget.cpp`. The three widgets' `executeCommand` are
//! identical and do nothing; what a gateway means is decided by the rundown
//! walking past it (caspar-rundown), not by the item.

use super::ItemBase;

/// Which gateway.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayKind {
    AutoPlay,
    Command,
    Focus,
}

/// The fields `GatewayCommand` gives the widget's `executeCommand`.
#[derive(Debug, Clone, PartialEq)]
pub struct GatewayItem {
    pub kind: GatewayKind,
    pub base: ItemBase,
}

impl GatewayItem {
    /// `executeCommand`'s return: `true` only when the item is disabled
    /// (the early return), otherwise `false`. It never sends anything.
    pub fn execute(&self) -> bool {
        self.base.disabled
    }
}
