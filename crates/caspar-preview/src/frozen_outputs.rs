//! `Widgets/FrozenOutputs`: which channels have a frozen clip on them right
//! now (build 302), for the Server Status panel to flash.
//!
//! Each playing clip row says when it freezes and when it moves again
//! (`caspar_common::frozen_rules` decides); a row that goes away takes its
//! report with it.

use std::sync::{Mutex, OnceLock};

/// Who is reporting: the original keys its table by the row's `QObject*`.
/// Any number unique to the row for as long as it lives will do.
pub type SourceId = u64;

#[derive(Debug, Default)]
/// Which channels have a row reporting a frozen output (`FrozenOutputs`).
pub struct FrozenOutputs {
    // In the order first reported. The original's QHash has no order to keep.
    frozen: Vec<(SourceId, (String, i32))>,
    changes: u64,
}

impl FrozenOutputs {
    /// Nothing frozen.
    pub fn new() -> Self {
        Self::default()
    }

    /// `FrozenOutputs::getInstance()`.
    pub fn instance() -> &'static Mutex<FrozenOutputs> {
        static INSTANCE: OnceLock<Mutex<FrozenOutputs>> = OnceLock::new();
        INSTANCE.get_or_init(|| Mutex::new(FrozenOutputs::new()))
    }

    /// Returns whether anything changed (the original's `changed` signal).
    pub fn report(
        &mut self,
        source: SourceId,
        device_name: &str,
        channel: i32,
        frozen: bool,
    ) -> bool {
        let known = self.frozen.iter().position(|(id, _)| *id == source);
        if frozen {
            let place = (device_name.to_string(), channel);
            match known {
                Some(index) if self.frozen[index].1 == place => return false,
                Some(index) => self.frozen[index].1 = place,
                None => self.frozen.push((source, place)),
            }
            self.changes += 1;
            return true;
        }

        if let Some(index) = known {
            self.frozen.remove(index);
            self.changes += 1;
            return true;
        }
        false
    }

    /// The row is gone (`QObject::destroyed`): a row deleted while frozen
    /// must not stay frozen here.
    pub fn forget(&mut self, source: SourceId) -> bool {
        self.report(source, "", 0, false)
    }

    /// Whether `channel` on `device_name` is frozen.
    pub fn is_frozen(&self, device_name: &str, channel: i32) -> bool {
        self.frozen
            .iter()
            .any(|(_, (device, ch))| device == device_name && *ch == channel)
    }

    /// Each frozen channel once, however many rows report it.
    pub fn frozen_channels(&self) -> Vec<(String, i32)> {
        let mut channels: Vec<(String, i32)> = Vec::new();
        for (_, place) in &self.frozen {
            if !channels.contains(place) {
                channels.push(place.clone());
            }
        }
        channels
    }

    /// Goes up by one each time `changed` would have been emitted, so a panel
    /// can tell whether to look again.
    pub fn changes(&self) -> u64 {
        self.changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_reports_its_channel_frozen_and_moving_again() {
        let mut outputs = FrozenOutputs::new();
        assert!(
            outputs.report(1, "Main", 2, true),
            "a first report is a change"
        );
        assert!(outputs.is_frozen("Main", 2));
        assert!(!outputs.is_frozen("Main", 1) && !outputs.is_frozen("Backup", 2));

        assert!(
            !outputs.report(1, "Main", 2, true),
            "saying the same again is not"
        );
        assert_eq!(outputs.changes(), 1);

        assert!(outputs.report(1, "Main", 2, false), "moving again is");
        assert!(!outputs.is_frozen("Main", 2));
        assert!(
            !outputs.report(1, "Main", 2, false),
            "and a row never frozen has nothing to take back"
        );
    }

    #[test]
    fn a_row_that_moves_channel_takes_its_report_with_it() {
        let mut outputs = FrozenOutputs::new();
        outputs.report(1, "Main", 2, true);
        assert!(outputs.report(1, "Main", 3, true));
        assert!(!outputs.is_frozen("Main", 2) && outputs.is_frozen("Main", 3));
    }

    // difference: preview/frozenoutputs-frozen-channels-sorted
    #[test]
    fn two_rows_on_one_channel_are_one_frozen_channel() {
        let mut outputs = FrozenOutputs::new();
        outputs.report(1, "Main", 2, true);
        outputs.report(2, "Main", 2, true);
        outputs.report(3, "Backup", 1, true);
        assert_eq!(
            outputs.frozen_channels(),
            vec![("Main".to_string(), 2), ("Backup".to_string(), 1)]
        );

        outputs.report(1, "Main", 2, false);
        assert!(
            outputs.is_frozen("Main", 2),
            "the channel stays frozen while one row still says so"
        );
    }

    #[test]
    fn a_row_deleted_while_frozen_does_not_stay_frozen() {
        let mut outputs = FrozenOutputs::new();
        outputs.report(7, "Main", 1, true);
        assert!(outputs.forget(7));
        assert!(outputs.frozen_channels().is_empty());
        assert!(!outputs.forget(7));
    }
}
