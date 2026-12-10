//! `Common/LiveRunSheetRules.h`: what the live run sheet page says about one
//! item right now (build 305), and what the presenter view shows (build 306).
//!
//!   - a clip (movie, audio) that is playing or paused: the server's own time
//!     for it, as its row has it - time left is its length less where it is;
//!   - anything else that was fired and has a length (a Duration, or a group's
//!     planned length): counted down from the moment it was fired, and no
//!     longer on air once that time has run out;
//!   - anything else that was fired: on air, with no end to count to, until it
//!     is stopped or cleared.

/// What an item is doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    /// Not fired.
    #[default]
    Idle,
    /// Fired, with no end to count to.
    OnAir,
    /// Playing, with a known time left.
    Playing,
    /// Paused.
    Paused,
}

/// An item's state and time left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Live {
    /// Play state.
    pub state: State,
    /// Seconds left; `-1` = no end known.
    pub remaining: f64,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            state: State::Idle,
            remaining: -1.0,
        }
    }
}

/// `clip_known`: the row is a clip and is playing or paused, with `elapsed`
/// and `total` from the server. `fired_at`: when it was fired (ms since
/// epoch), `-1` for never or stopped since. `length`: its length in seconds,
/// `-1` for none.
pub fn live_state(
    clip_known: bool,
    elapsed: f64,
    total: f64,
    paused: bool,
    fired_at: i64,
    length: f64,
    now: i64,
) -> Live {
    let mut live = Live::default();
    if clip_known {
        live.state = if paused {
            State::Paused
        } else {
            State::Playing
        };
        live.remaining = if total > 0.0 {
            crate::rundown_timing::q_max(0.0, total - elapsed)
        } else {
            -1.0
        };
        return live;
    }

    if fired_at < 0 {
        return live;
    }

    if length > 0.0 {
        let left = (fired_at as f64 + length * 1000.0 - now as f64) / 1000.0;
        if left <= 0.0 {
            return live; // its time is up: off air
        }
        live.state = State::OnAir;
        live.remaining = left;
        return live;
    }

    live.state = State::OnAir;
    live
}

/// One row, as the presenter view weighs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pick {
    /// Playing, paused or on air.
    pub on_air: bool,
    /// Whether the item is skipped when the rundown plays.
    pub disabled: bool,
    /// Seconds left; `-1` = no end known.
    pub remaining: f64,
    /// When it was fired, `-1` = not known.
    pub fired_at: i64,
}

impl Default for Pick {
    fn default() -> Self {
        Self {
            on_air: false,
            disabled: false,
            remaining: -1.0,
            fired_at: -1,
        }
    }
}

/// The one item the presenter view shows big: of what is on air, the one
/// ending soonest; failing that the one fired last; failing that the first.
/// `-1` when nothing is on air.
pub fn primary_on_air(rows: &[Pick]) -> i32 {
    let (mut ending, mut latest, mut first): (Option<usize>, Option<usize>, Option<usize>) =
        (None, None, None);
    for (i, row) in rows.iter().enumerate() {
        if !row.on_air {
            continue;
        }
        first.get_or_insert(i);
        if row.remaining > 0.0 && ending.is_none_or(|e| row.remaining < rows[e].remaining) {
            ending = Some(i);
        }
        if row.fired_at >= 0 && latest.is_none_or(|l| row.fired_at > rows[l].fired_at) {
            latest = Some(i);
        }
    }
    ending.or(latest).or(first).map_or(-1, |i| i as i32)
}

/// What comes next: the item the operator has selected in the client, when it
/// is not on air already and not disabled - that is what they will fire. Else
/// the first usable item after the last one on air; else, with nothing on
/// air, the first usable item. `-1` when there is none. `selected` is `-1`
/// for no selection.
pub fn next_item(rows: &[Pick], selected: i32) -> i32 {
    let selected_row = usize::try_from(selected)
        .ok()
        .and_then(|i| rows.get(i).map(|row| (i, row)));
    if let Some((i, row)) = selected_row {
        if !row.on_air && !row.disabled {
            return i as i32;
        }
    }

    let mut last_on_air: i64 = rows
        .iter()
        .rposition(|row| row.on_air)
        .map_or(-1, |i| i as i64);
    if let Some((i, row)) = selected_row {
        if row.on_air {
            last_on_air = last_on_air.max(i as i64);
        }
    }

    let from = (last_on_air + 1) as usize;
    rows.iter()
        .enumerate()
        .skip(from)
        .find(|(_, row)| !row.on_air && !row.disabled)
        .map_or(-1, |(i, _)| i as i32)
}

/// The words the page reads.
pub fn state_text(state: State) -> &'static str {
    match state {
        State::Playing => "playing",
        State::Paused => "paused",
        State::OnAir => "onair",
        State::Idle => "",
    }
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-liverunsheet.cpp`.

    use super::*;

    const NOW: i64 = 1_000_000;

    #[test]
    fn live_states() {
        let clip = live_state(true, 15.0, 60.0, false, -1, -1.0, NOW);
        assert!(
            clip.state == State::Playing && clip.remaining == 45.0,
            "a playing clip: 45 s left of 60, from the server's time"
        );
        let paused = live_state(true, 15.0, 60.0, true, NOW - 99000, 60.0, NOW);
        assert!(
            paused.state == State::Paused && paused.remaining == 45.0,
            "a paused clip says so, and keeps its time left"
        );
        let held = live_state(true, 60.0, 60.0, false, -1, -1.0, NOW);
        assert!(
            held.state == State::Playing && held.remaining == 0.0,
            "at its end: no time left, never less"
        );
        let still = live_state(false, 0.0, 0.0, false, NOW - 4000, 10.0, NOW);
        assert!(
            still.state == State::OnAir && (still.remaining - 6.0).abs() < 0.001,
            "a still with a 10 s duration, fired 4 s ago: 6 s left"
        );
        let done = live_state(false, 0.0, 0.0, false, NOW - 11000, 10.0, NOW);
        assert!(done.state == State::Idle, "its time up: off air");
        let lower_third = live_state(false, 0.0, 0.0, false, NOW - 300000, -1.0, NOW);
        assert!(
            lower_third.state == State::OnAir && lower_third.remaining < 0.0,
            "fired with no length: on air, no end to count to"
        );
        let never = live_state(false, 0.0, 0.0, false, -1, 30.0, NOW);
        assert!(
            never.state == State::Idle,
            "never fired, or stopped since: nothing"
        );
        assert!(
            state_text(State::Playing) == "playing"
                && state_text(State::OnAir) == "onair"
                && state_text(State::Idle).is_empty(),
            "the words the page reads"
        );
    }

    fn pick(on_air: bool, remaining: f64, fired_at: i64, disabled: bool) -> Pick {
        Pick {
            on_air,
            disabled,
            remaining,
            fired_at,
        }
    }

    fn off() -> Pick {
        pick(false, -1.0, -1, false)
    }

    #[test]
    fn the_presenter_view() {
        // What is shown big, and what comes next.
        let rows = [
            off(),
            pick(true, -1.0, 500, false),
            pick(true, 83.0, -1, false),
            pick(true, 6.0, -1, false),
            pick(false, -1.0, -1, true),
            off(),
            off(),
        ];
        assert!(
            primary_on_air(&rows) == 3,
            "shown big: of what is on air, the one ending soonest"
        );
        assert!(
            primary_on_air(&[
                pick(true, -1.0, 100, false),
                pick(true, -1.0, 900, false),
                off()
            ]) == 1,
            "with no end known for any, the one fired last"
        );
        assert!(
            primary_on_air(&[off(), off()]) == -1,
            "nothing on air: nothing big"
        );

        assert!(
            next_item(&rows, 6) == 6,
            "next is what the operator has selected"
        );
        assert!(
            next_item(&rows, 2) == 5,
            "the selection is already on air: the first usable item after the last one on air"
        );
        assert!(
            next_item(&rows, 4) == 5,
            "a disabled selection is passed over"
        );
        assert!(
            next_item(&rows, -1) == 5,
            "no selection: after the last on air, skipping the disabled one"
        );
        assert!(
            next_item(&[pick(false, -1.0, -1, true), off()], -1) == 1,
            "nothing on air: the first usable item"
        );
        assert!(
            next_item(&[off(), pick(true, -1.0, -1, false)], -1) == -1,
            "the last item on air: nothing next"
        );
    }
}
