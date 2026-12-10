//! `Common/PanelPlacement.h`: whether a panel is placed in the layout at all.
//!
//! A layout holds up to four columns, each a comma-separated list of panel
//! ids; a panel named in none of them is not on screen. The client uses this
//! to not build, or not feed, panels nobody can see: a hidden widget still
//! receives every signal and does the work.

/// `PanelPlacement::isPlaced`: whether `panel_id` appears in any of the
/// column values (`"Library,Preview"` and so on), ignoring case and stray
/// spaces around the commas.
pub fn is_placed<S: AsRef<str>>(panel_id: &str, column_contents: &[S]) -> bool {
    let id = panel_id.trim();
    if id.is_empty() {
        return false;
    }
    column_contents.iter().any(|column| {
        column
            .as_ref()
            .split(',')
            .filter(|c| !c.is_empty())
            .any(|candidate| {
                qtcompat::compare_case_insensitive(candidate.trim(), id)
                    == std::cmp::Ordering::Equal
            })
    })
}

/// `PanelPlacement::columnKeys`: the configuration keys holding the columns
/// of the layout in use. Simple Mode keeps its own arrangement.
pub fn column_keys(simple_mode_active: bool) -> [String; 4] {
    let prefix = if simple_mode_active { "Simple" } else { "" };
    [1, 2, 3, 4].map(|n| format!("{prefix}LayoutPanel{n}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_named_in_any_column_is_placed() {
        let columns = ["Library,Preview", "", "Inspector , Clock", "Activity"];
        assert!(is_placed("Library", &columns));
        assert!(is_placed("clock", &columns), "case is ignored");
        assert!(
            is_placed(" Activity ", &columns),
            "so are spaces around the id"
        );
        assert!(!is_placed("TriggerBanks", &columns));
        assert!(!is_placed("", &columns), "an empty id is never placed");
        assert!(!is_placed("Lib", &columns), "a prefix is not the id");
    }

    #[test]
    fn simple_mode_has_its_own_keys() {
        assert_eq!(column_keys(false)[0], "LayoutPanel1");
        assert_eq!(column_keys(true)[3], "SimpleLayoutPanel4");
    }

    // Ported from tools/test-placement.cpp, every check in its order and wording.

    fn columns(given: &[&str]) -> [String; 4] {
        let mut out: [String; 4] = Default::default();
        for (slot, value) in out.iter_mut().zip(given) {
            *slot = value.to_string();
        }
        out
    }

    #[test]
    fn a_panel_in_a_column_is_placed() {
        assert!(
            is_placed("Activity", &columns(&["Activity"])),
            "a panel alone in a column is placed"
        );
        assert!(
            is_placed("Activity", &columns(&["Library,Activity,Preview"])),
            "and one in the middle of a list"
        );
        assert!(
            is_placed("Library", &columns(&["Library,Activity"])),
            "and one at the start"
        );
        assert!(
            is_placed("Preview", &columns(&["Library,Activity,Preview"])),
            "and one at the end"
        );
        assert!(
            is_placed("TriggerBanks", &columns(&["", "", "", "TriggerBanks"])),
            "a panel in the fourth column is placed"
        );
    }

    #[test]
    fn a_panel_in_no_column_is_not_placed() {
        assert!(
            !is_placed("Activity", &columns(&["Library,Preview"])),
            "a panel in no column is not placed"
        );
        assert!(
            !is_placed("Activity", &columns(&[])),
            "and neither is one in an empty layout"
        );
        assert!(
            !is_placed("Activity", &columns(&["", "", "", ""])),
            "or a layout of four empty columns"
        );
    }

    #[test]
    fn an_untidy_column_still_finds_the_panel() {
        assert!(
            is_placed("Activity", &columns(&["Library, Activity, Preview"])),
            "spaces after commas do not hide a panel"
        );
        assert!(
            is_placed("Activity", &columns(&["  Activity  "])),
            "nor space around the whole entry"
        );
        assert!(
            is_placed("Activity", &columns(&["Library,,Activity"])),
            "nor an empty entry from a double comma"
        );
        assert!(
            is_placed("Activity", &columns(&[",Activity,"])),
            "nor leading and trailing commas"
        );
        assert!(
            is_placed("activity", &columns(&["Activity"])),
            "and case does not hide it either"
        );
        assert!(
            is_placed("Activity", &columns(&["ACTIVITY"])),
            "in either direction"
        );
    }

    #[test]
    fn a_similar_name_is_not_the_same_panel() {
        assert!(
            !is_placed("Inspector", &columns(&["SimpleInspector"])),
            "SimpleInspector does not count as Inspector"
        );
        assert!(
            is_placed("SimpleInspector", &columns(&["SimpleInspector"])),
            "but SimpleInspector counts as itself"
        );
        assert!(
            !is_placed("Activity", &columns(&["ActivityLog"])),
            "a longer name is a different panel"
        );
        assert!(
            !is_placed("Live", &columns(&["AudioLevels"])),
            "and a name inside another word is not a match"
        );
    }

    #[test]
    fn nonsense_is_not_placed() {
        assert!(
            !is_placed("", &columns(&["Activity"])),
            "an empty id is never placed"
        );
        assert!(
            !is_placed("   ", &columns(&["Activity"])),
            "and neither is a blank one"
        );
    }

    #[test]
    fn each_mode_reads_its_own_layout() {
        let normal = column_keys(false);
        let simple = column_keys(true);
        assert!(
            normal.contains(&"LayoutPanel1".to_string()),
            "the normal layout reads LayoutPanel1"
        );
        assert!(
            normal.contains(&"LayoutPanel4".to_string()),
            "through LayoutPanel4"
        );
        assert_eq!(normal.len(), 4, "four columns and no more");
        assert!(
            simple.contains(&"SimpleLayoutPanel1".to_string()),
            "Simple Mode reads its own keys"
        );
        assert!(
            simple.contains(&"SimpleLayoutPanel4".to_string()),
            "through the fourth"
        );
        assert_eq!(simple.len(), 4, "also four");
        for key in &normal {
            assert!(!simple.contains(key), "\"{key}\" belongs to one mode only");
        }
    }
}
