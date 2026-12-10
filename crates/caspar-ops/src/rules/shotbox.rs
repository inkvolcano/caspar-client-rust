//! `src/Common/ShotboxRules.h`: what may go in the Shotbox, how many, and where
//! a moved row lands.

pub const MAX_ROWS: usize = 8;

/// Groups and gateways only mean something inside a rundown.
pub fn accepts(item_type: &str) -> bool {
    item_type != "GROUP"
        && item_type != "AUTOPLAYGATEWAY"
        && item_type != "FOCUSGATEWAY"
        && item_type != "COMMANDGATEWAY"
        && !item_type.is_empty()
}

/// How many more rows fit.
pub fn room(rows: usize) -> usize {
    MAX_ROWS.saturating_sub(rows)
}

/// Where a row dragged from `from` and dropped at `to` ends up, or `None` when
/// nothing moves. Dropping below the last row means the end.
pub fn move_target(from: i32, to: i32, count: i32) -> Option<usize> {
    if from < 0 || from >= count || count <= 1 {
        return None;
    }
    let target = to.clamp(0, count - 1);
    if target == from {
        None
    } else {
        Some(target as usize)
    }
}

/// What the status bar says after a drop, or nothing when everything landed.
pub fn drop_notice(offered: i32, added: i32, refused_types: i32) -> String {
    let mut notice = String::new();
    let full = offered - added - refused_types;
    if refused_types > 0 {
        notice = if refused_types == 1 {
            "A group or gateway cannot go in the Shotbox".to_string()
        } else {
            format!("{refused_types} groups or gateways cannot go in the Shotbox")
        };
    }
    if full > 0 {
        let part = format!(
            "the Shotbox holds {} items, so {} {} not added",
            MAX_ROWS,
            full,
            if full == 1 { "was" } else { "were" }
        );
        notice = if notice.is_empty() {
            let mut chars = part.chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
            first + chars.as_str()
        } else {
            notice + "; " + &part
        };
    }
    notice
}
