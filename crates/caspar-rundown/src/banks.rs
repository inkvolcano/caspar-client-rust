//! Which rundown row holds each trigger bank.
//!
//! `Core/TriggerBankRegistry` keyed its table by `QTreeWidgetItem*`, one table
//! for every rundown in the window. A row here is named by the rundown it is
//! in and its [`ItemId`], so the table is this crate's to keep; the crate that
//! ports `TriggerBankRegistry` keeps the bank count, the events and the test.
//! One [`TriggerBanks`] is shared by every open rundown.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::tree::ItemId;

/// `TriggerBank::BANK_COUNT`: banks are numbered 1 to 9.
pub const BANK_COUNT: i32 = 9;

/// Names one open rundown among the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RundownId(pub(crate) u64);

/// A row of a rundown.
pub type BankHolder = (RundownId, ItemId);

/// The table of bank assignments, shared between rundowns by cloning.
#[derive(Clone, Debug, Default)]
pub struct TriggerBanks {
    table: Arc<Mutex<BTreeMap<i32, BankHolder>>>,
}

impl TriggerBanks {
    /// Creates a `TriggerBanks` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    fn with<R>(&self, f: impl FnOnce(&mut BTreeMap<i32, BankHolder>) -> R) -> R {
        // A panic while the table was held leaves nothing half done: every
        // change is one insert or remove.
        let mut table = self
            .table
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        f(&mut table)
    }

    /// `TriggerBankRegistry::assign`: the row leaves any other bank it held,
    /// and takes this one from whoever held it. Returns the banks whose
    /// assignment changed, for the Trigger Banks panel.
    pub fn assign(&self, bank: i32, holder: BankHolder) -> Vec<i32> {
        if !(1..=BANK_COUNT).contains(&bank) {
            return Vec::new();
        }
        self.with(|table| {
            let mut changed = Vec::new();
            let old = table.iter().find(|(_, &h)| h == holder).map(|(&b, _)| b);
            if let Some(old) = old {
                if old != bank {
                    table.remove(&old);
                    changed.push(old);
                }
            }
            table.insert(bank, holder);
            changed.push(bank);
            changed
        })
    }

    /// `TriggerBankRegistry::unassign`. Returns whether the bank was held.
    pub fn unassign(&self, bank: i32) -> bool {
        self.with(|table| table.remove(&bank).is_some())
    }

    /// `TriggerBankRegistry::unassignByItem`. Returns the bank the row held.
    pub fn unassign_holder(&self, holder: BankHolder) -> Option<i32> {
        let bank = self.bank_of(holder)?;
        self.unassign(bank);
        Some(bank)
    }

    /// `TriggerBankRegistry::getItem`.
    pub fn holder(&self, bank: i32) -> Option<BankHolder> {
        self.with(|table| table.get(&bank).copied())
    }

    /// `TriggerBankRegistry::getBankForItem`.
    pub fn bank_of(&self, holder: BankHolder) -> Option<i32> {
        self.with(|table| table.iter().find(|(_, &h)| h == holder).map(|(&b, _)| b))
    }

    /// Every assignment, by bank.
    pub fn assignments(&self) -> Vec<(i32, BankHolder)> {
        self.with(|table| table.iter().map(|(&b, &h)| (b, h)).collect())
    }
}
