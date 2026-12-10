//! `Common/ShotboxRules.h`: the rules of the Shotbox panel - what may go in,
//! how many, and where a moved row lands.
//!
//! The Shotbox holds its own copies of items - dropped from a rundown or the
//! Library - and fires them with its own Play, Stop and Next. One Shotbox for
//! the whole client, kept in the database, so it is the same whatever rundown
//! is open.

/// How many rows the Shotbox holds.
pub const MAX_ROWS: i32 = 8;

/// Groups and gateways only mean something inside a rundown: a group fires its
/// children from the tree, and a gateway jumps to a partner in the tree. A
/// copy of one on its own would have nothing to act on, so they are refused.
pub fn accepts(item_type: &str) -> bool {
    !matches!(
        item_type,
        "GROUP" | "AUTOPLAYGATEWAY" | "FOCUSGATEWAY" | "COMMANDGATEWAY" | ""
    )
}

/// How many more rows fit.
pub fn room(rows: i32) -> i32 {
    (MAX_ROWS - rows).max(0)
}

/// Where a row dragged from `from` and dropped at `to` ends up, in a list of
/// `count` rows, or `-1` when nothing moves. `to` is the row it was dropped
/// on; dropping below the last row means the end.
pub fn move_target(from: i32, to: i32, count: i32) -> i32 {
    if from < 0 || from >= count || count <= 1 {
        return -1;
    }

    let target = to.clamp(0, count - 1);
    if target == from {
        -1
    } else {
        target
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
            "the Shotbox holds {MAX_ROWS} items, so {full} {} not added",
            if full == 1 { "was" } else { "were" }
        );
        notice = if notice.is_empty() {
            // part.left(1).toUpper() + part.mid(1); the first letter is a 't'.
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => part,
            }
        } else {
            format!("{notice}; {part}")
        };
    }

    notice
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-shotbox.cpp`.

    use super::*;

    #[test]
    fn shotbox() {
        assert!(
            accepts("MOVIE") && accepts("TEMPLATE") && accepts("STILL") && accepts("AUDIO"),
            "playable items go in"
        );
        assert!(
            accepts("CUSTOMCOMMAND") && accepts("HTTPGET"),
            "so do command items"
        );
        assert!(
            !accepts("GROUP"),
            "a group does not: it fires its children from the rundown"
        );
        assert!(
            !accepts("AUTOPLAYGATEWAY") && !accepts("FOCUSGATEWAY") && !accepts("COMMANDGATEWAY"),
            "nor a gateway"
        );
        assert!(!accepts(""), "nor something with no type");

        assert!(
            room(0) == MAX_ROWS && MAX_ROWS == 8,
            "an empty Shotbox takes eight"
        );
        assert!(
            room(6) == 2 && room(8) == 0 && room(11) == 0,
            "a full one takes none, and never a negative number"
        );

        assert!(move_target(0, 3, 5) == 3, "a row dropped lower moves there");
        assert!(move_target(4, 0, 5) == 0, "and higher");
        assert!(
            move_target(2, 99, 5) == 4,
            "dropped below the last row, it goes to the end"
        );
        assert!(
            move_target(2, 2, 5) == -1,
            "dropped on itself, nothing moves"
        );
        assert!(
            move_target(0, 0, 1) == -1 && move_target(5, 1, 5) == -1,
            "nor with one row, or a row that is not there"
        );

        assert!(
            drop_notice(3, 3, 0).is_empty(),
            "everything landed: nothing to say"
        );
        assert!(
            drop_notice(1, 0, 1) == "A group or gateway cannot go in the Shotbox",
            "one refused type is named"
        );
        assert!(
            drop_notice(4, 2, 0) == "The Shotbox holds 8 items, so 2 were not added",
            "a full Shotbox says how many did not fit"
        );
        assert!(
            drop_notice(4, 1, 2)
                == "2 groups or gateways cannot go in the Shotbox; the Shotbox holds 8 items, so 1 was not added",
            "both reasons together"
        );
    }
}
