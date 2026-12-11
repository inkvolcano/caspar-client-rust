//! `src/Widgets/TriggerBanksPanelWidget`: which item is bound to which trigger
//! bank, and the B1-B9 indicators. It reacts to bank assignments and to the
//! Big Bold display setting the Activity panel also honours, and does nothing
//! else; a panel that is not placed in the layout does no work at all.

use std::collections::BTreeMap;

use crate::host::{ConfigStore, TriggerBankSource};
use qtcompat::to_int_or_zero as to_int;

/// How many banks there are.
pub const BANK_COUNT: i32 = 9;
/// The panel's minimum height setting.
pub const MIN_HEIGHT_SETTING: &str = "MinHeight_TriggerBanks";
/// The Minimum Height menu's choices; 0 is "None".
pub const MIN_HEIGHTS: [i32; 5] = [0, 30, 50, 80, 100];
/// `Panel::COMPACT_AUDIOLEVELS_HEIGHT`, the collapsed height.
pub const COMPACT_HEIGHT: i32 = 25;

/// One assigned bank's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankEntry {
    /// The bank number, 1 to 9.
    pub bank: i32,
    /// The item's label.
    pub label: String,
    /// "channel-layer"
    pub channel_text: String,
    /// The channel.
    pub channel: i32,
}

/// Row sizes for normal and Big Bold display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowSizes {
    /// The bank number's font size.
    pub bank_font: i32,
    /// The bank number's width.
    pub bank_width: i32,
    /// The bank number's height.
    pub bank_height: i32,
    /// The label's font size.
    pub item_font: i32,
    /// The channel badge's size.
    pub channel_size: (i32, i32),
}

/// The row sizes for normal or Big & Bold display.
pub fn row_sizes(big_bold: bool) -> RowSizes {
    if big_bold {
        RowSizes {
            bank_font: 13,
            bank_width: 32,
            bank_height: 22,
            item_font: 14,
            channel_size: (42, 24),
        }
    } else {
        RowSizes {
            bank_font: 9,
            bank_width: 24,
            bank_height: 16,
            item_font: 10,
            channel_size: (30, 18),
        }
    }
}

#[derive(Debug, Clone)]
/// The Trigger Banks panel: which item each bank fires, without the widgets.
pub struct TriggerBanks {
    /// By bank, so rows come out in bank order.
    pub entries: BTreeMap<i32, BankEntry>,
    /// Bank icons are shown.
    pub show_bank_icons: bool,
    /// Big & Bold display.
    pub big_bold: bool,
    /// The panel is anywhere in the layout.
    pub placed: bool,
    /// The panel is collapsed.
    pub collapsed: bool,
    /// The panel's minimum height; 0 for none.
    pub min_height: i32,
    lit: [bool; BANK_COUNT as usize],
}

impl TriggerBanks {
    /// A panel with its settings from `config`.
    pub fn new(config: &dyn ConfigStore) -> Self {
        let icons = config.get("ShowBankIcons");
        Self {
            entries: BTreeMap::new(),
            show_bank_icons: icons.is_empty() || icons == "true",
            big_bold: config.get("BigBoldMode") == "true",
            placed: true,
            collapsed: false,
            min_height: to_int(&config.get(MIN_HEIGHT_SETTING)).max(0),
            lit: [false; BANK_COUNT as usize],
        }
    }

    /// Whether the layout has this panel anywhere (`PanelPlacement::isPlaced`,
    /// item 3), re-read whenever the layout changes.
    pub fn set_placed(&mut self, placed: bool) {
        self.placed = placed;
    }

    /// A bank was assigned or unassigned.
    pub fn bank_assignment_changed(&mut self, bank: i32, source: &dyn TriggerBankSource) {
        if !self.placed {
            return;
        }
        self.update_bank(bank, source);
        self.update_icons(source);
    }

    fn update_bank(&mut self, bank: i32, source: &dyn TriggerBankSource) {
        if !(1..=BANK_COUNT).contains(&bank) {
            return;
        }
        let Some(item) = source.item_for_bank(bank) else {
            self.entries.remove(&bank);
            return;
        };
        let mut label = item.label.clone();
        if label.is_empty() {
            label = item.name.clone();
        }
        if label.is_empty() {
            label = item.item_type.clone();
        }
        self.entries.insert(
            bank,
            BankEntry {
                bank,
                label,
                channel_text: format!("{}-{}", item.channel, item.videolayer),
                channel: item.channel,
            },
        );
    }

    fn update_icons(&mut self, source: &dyn TriggerBankSource) {
        for bank in 1..=BANK_COUNT {
            self.lit[(bank - 1) as usize] = source.item_for_bank(bank).is_some();
        }
    }

    /// Whether bank `bank` (1..=9) has an assignment: its icon is lit.
    pub fn is_lit(&self, bank: i32) -> bool {
        (1..=BANK_COUNT).contains(&bank) && self.lit[(bank - 1) as usize]
    }

    /// Big Bold changed: every row is built again at the new size.
    pub fn set_big_bold(&mut self, on: bool, source: &dyn TriggerBankSource) {
        self.big_bold = on;
        self.rebuild_all(source);
    }

    /// Rebuilds every bank's row from `source`.
    pub fn rebuild_all(&mut self, source: &dyn TriggerBankSource) {
        self.entries.clear();
        for bank in 1..=BANK_COUNT {
            if source.item_for_bank(bank).is_some() {
                self.update_bank(bank, source);
            }
        }
        self.update_icons(source);
    }

    /// Sets and saves the minimum height.
    pub fn set_min_height(&mut self, config: &mut dyn ConfigStore, height: i32) {
        config.set(MIN_HEIGHT_SETTING, &height.to_string());
        self.min_height = height;
    }

    /// Collapses or expands the panel.
    pub fn toggle_collapse(&mut self) {
        self.collapsed = !self.collapsed;
    }

    /// The menu text: Expand or Collapse.
    pub fn collapse_action_text(&self) -> &'static str {
        if self.collapsed {
            "Expand"
        } else {
            "Collapse"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{ItemData, MemoryConfig};
    use std::collections::HashMap;

    struct Banks(HashMap<i32, ItemData>);
    impl TriggerBankSource for Banks {
        fn item_for_bank(&self, bank: i32) -> Option<ItemData> {
            self.0.get(&bank).cloned()
        }
    }

    #[test]
    fn rows_follow_assignments_in_bank_order() {
        let mut config = MemoryConfig::default();
        let mut panel = TriggerBanks::new(&config);
        assert!(panel.show_bank_icons && !panel.big_bold);
        let mut banks = Banks(HashMap::new());
        banks.0.insert(
            3,
            ItemData {
                name: "AMB".into(),
                channel: 2,
                videolayer: 20,
                ..Default::default()
            },
        );
        banks.0.insert(
            1,
            ItemData {
                item_type: "TEMPLATE".into(),
                ..Default::default()
            },
        );
        panel.bank_assignment_changed(3, &banks);
        panel.bank_assignment_changed(1, &banks);
        let rows: Vec<_> = panel.entries.values().cloned().collect();
        assert_eq!(
            rows[0],
            BankEntry {
                bank: 1,
                label: "TEMPLATE".into(),
                channel_text: "1-10".into(),
                channel: 1
            }
        );
        assert_eq!(rows[1].label, "AMB");
        assert_eq!(rows[1].channel_text, "2-20");
        assert!(panel.is_lit(1) && panel.is_lit(3) && !panel.is_lit(2) && !panel.is_lit(10));

        banks.0.remove(&3);
        panel.bank_assignment_changed(3, &banks);
        assert_eq!(panel.entries.len(), 1);
        assert!(!panel.is_lit(3));

        panel.set_placed(false);
        banks.0.insert(5, ItemData::default());
        panel.bank_assignment_changed(5, &banks);
        assert!(!panel.is_lit(5), "an unplaced panel does no work");

        panel.set_min_height(&mut config, 80);
        assert_eq!(config.get(MIN_HEIGHT_SETTING), "80");
        panel.toggle_collapse();
        assert_eq!(panel.collapse_action_text(), "Expand");
        assert_eq!(row_sizes(true).channel_size, (42, 24));
    }
}
