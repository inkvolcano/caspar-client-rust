//! `Core/TriggerBankRegistry`: which rundown row each trigger bank fires.
//!
//! The original keys the table by `QTreeWidgetItem*` and reports changes as
//! `BankAssignmentChangedEvent`s on the global event manager and
//! `bankTriggered` signals. Here the row is any key `K` the owner chooses, and
//! both come out as [`BankEvent`]s that the owner takes with
//! [`TriggerBankRegistry::take_events`]. caspar-rundown keeps its own shared
//! table (`banks::TriggerBanks`) with the same rules for its rows.

use caspar_common::global::trigger_bank::BANK_COUNT;

/// What the registry tells the rest of the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BankEvent {
    /// `BankAssignmentChangedEvent(bank, assigned)`.
    AssignmentChanged {
        /// Trigger bank.
        bank: i32,
        /// Whether an item is now assigned to it.
        assigned: bool,
    },
    /// The `bankTriggered(bank)` signal.
    Triggered(i32),
}

/// Which item each trigger bank is assigned to, and the change events that follow.
#[derive(Debug, Clone)]
pub struct TriggerBankRegistry<K> {
    /// By bank, ascending, as `QMap` keeps them.
    assignments: Vec<(i32, K)>,
    events: Vec<BankEvent>,
}

impl<K> Default for TriggerBankRegistry<K> {
    fn default() -> Self {
        TriggerBankRegistry {
            assignments: Vec::new(),
            events: Vec::new(),
        }
    }
}

impl<K: Copy + Eq> TriggerBankRegistry<K> {
    /// Creates a `TriggerBankRegistry` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    fn remove(&mut self, bank: i32) {
        self.assignments.retain(|(b, _)| *b != bank);
    }

    /// `assign`: banks outside 1 to 9 are ignored. The item leaves the bank it
    /// held, and whoever held this bank loses it.
    pub fn assign(&mut self, bank: i32, item: K) {
        if !(1..=BANK_COUNT).contains(&bank) {
            return;
        }
        let old = self.bank_for_item(item);
        if old > 0 && old != bank {
            self.remove(old);
            self.events.push(BankEvent::AssignmentChanged {
                bank: old,
                assigned: false,
            });
        }
        // QMap::insert replaces whoever held the bank.
        match self.assignments.iter_mut().find(|(b, _)| *b == bank) {
            Some(slot) => slot.1 = item,
            None => {
                let at = self
                    .assignments
                    .iter()
                    .position(|(b, _)| *b > bank)
                    .unwrap_or(self.assignments.len());
                self.assignments.insert(at, (bank, item));
            }
        }
        self.events.push(BankEvent::AssignmentChanged {
            bank,
            assigned: true,
        });
    }

    /// `unassign`.
    pub fn unassign(&mut self, bank: i32) {
        if !(1..=BANK_COUNT).contains(&bank) || self.item(bank).is_none() {
            return;
        }
        self.remove(bank);
        self.events.push(BankEvent::AssignmentChanged {
            bank,
            assigned: false,
        });
    }

    /// `unassignByItem`.
    pub fn unassign_by_item(&mut self, item: K) {
        let bank = self.bank_for_item(item);
        if bank > 0 {
            self.unassign(bank);
        }
    }

    /// `getItem`.
    pub fn item(&self, bank: i32) -> Option<K> {
        self.assignments
            .iter()
            .find(|(b, _)| *b == bank)
            .map(|(_, k)| *k)
    }

    /// `getBankForItem`: 0 when the item holds no bank.
    pub fn bank_for_item(&self, item: K) -> i32 {
        self.assignments
            .iter()
            .find(|(_, k)| *k == item)
            .map(|(b, _)| *b)
            .unwrap_or(0)
    }

    /// `clear`: every bank unassigned, lowest first.
    pub fn clear(&mut self) {
        let banks: Vec<i32> = self.assignments.iter().map(|(b, _)| *b).collect();
        for bank in banks {
            self.unassign(bank);
        }
    }

    /// `fireBankTriggered`.
    pub fn fire_bank_triggered(&mut self, bank: i32) {
        self.events.push(BankEvent::Triggered(bank));
    }

    /// The events since they were last taken, oldest first.
    pub fn take_events(&mut self) -> Vec<BankEvent> {
        std::mem::take(&mut self.events)
    }
}

/// `TriggerBankRegistryTest`, the rows being plain numbers.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assign_and_retrieve() {
        let mut registry = TriggerBankRegistry::new();
        let item = 1;
        registry.assign(1, item);
        assert_eq!(registry.item(1), Some(item));
        assert_eq!(registry.bank_for_item(item), 1);
    }

    #[test]
    fn reassign_same_item_to_different_bank() {
        let mut registry = TriggerBankRegistry::new();
        let item = 1;
        registry.assign(1, item);
        registry.assign(3, item);
        // Old bank should be cleared.
        assert_eq!(registry.item(1), None);
        assert_eq!(registry.item(3), Some(item));
        assert_eq!(registry.bank_for_item(item), 3);
        assert_eq!(
            registry.take_events(),
            vec![
                BankEvent::AssignmentChanged {
                    bank: 1,
                    assigned: true
                },
                BankEvent::AssignmentChanged {
                    bank: 1,
                    assigned: false
                },
                BankEvent::AssignmentChanged {
                    bank: 3,
                    assigned: true
                },
            ]
        );
    }

    #[test]
    fn assign_different_item_to_occupied_bank() {
        let mut registry = TriggerBankRegistry::new();
        let (item1, item2) = (1, 2);
        registry.assign(2, item1);
        registry.assign(2, item2);
        assert_eq!(registry.item(2), Some(item2));
        assert_eq!(registry.bank_for_item(item1), 0);
        assert_eq!(registry.bank_for_item(item2), 2);
    }

    #[test]
    fn boundary_bank_id_zero_rejected() {
        let mut registry = TriggerBankRegistry::new();
        let item = 1;
        registry.assign(0, item);
        assert_eq!(registry.item(0), None);
        assert_eq!(registry.bank_for_item(item), 0);
    }

    #[test]
    fn boundary_bank_id_ten_rejected() {
        let mut registry = TriggerBankRegistry::new();
        registry.assign(10, 1);
        assert_eq!(registry.item(10), None);
        assert!(registry.take_events().is_empty());
    }

    #[test]
    fn unassign() {
        let mut registry = TriggerBankRegistry::new();
        let item = 1;
        registry.assign(5, item);
        registry.unassign(5);
        assert_eq!(registry.item(5), None);
        assert_eq!(registry.bank_for_item(item), 0);
    }

    #[test]
    fn unassign_by_item() {
        let mut registry = TriggerBankRegistry::new();
        let item = 1;
        registry.assign(4, item);
        registry.unassign_by_item(item);
        assert_eq!(registry.item(4), None);
    }

    #[test]
    fn clear_all() {
        let mut registry = TriggerBankRegistry::new();
        registry.assign(1, 1);
        registry.assign(2, 2);
        registry.clear();
        assert_eq!(registry.item(1), None);
        assert_eq!(registry.item(2), None);
    }

    #[test]
    fn get_bank_for_unknown_item_returns_zero() {
        let registry = TriggerBankRegistry::<i32>::new();
        assert_eq!(registry.bank_for_item(1), 0);
    }

    #[test]
    fn fire_bank_triggered_emits_signal() {
        let mut registry = TriggerBankRegistry::<i32>::new();
        registry.fire_bank_triggered(3);
        let events = registry.take_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0], BankEvent::Triggered(3));
    }
}
