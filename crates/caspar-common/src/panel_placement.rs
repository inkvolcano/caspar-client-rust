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
}
