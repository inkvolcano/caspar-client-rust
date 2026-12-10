//! `Common/FrozenRules.h`: when a playing clip counts as frozen (build 302).
//!
//! The server's OSC time for it has not moved for three seconds while it is
//! playing - not paused, and not at its end, where a clip that has finished
//! holds its last frame.
//!
//! A clip only becomes a candidate once at least one OSC time update has
//! arrived for it, so a client with OSC monitoring off never flags anything:
//! it is the time stopping that counts, not its never having started. If the
//! server stops sending OSC altogether, the time stops too - that is a freeze
//! worth seeing.

/// How long the time must stand still, unless Settings say otherwise.
pub const FROZEN_AFTER_MS: i64 = 3000;
/// How close to its end a clip may hold still without counting.
pub const END_MARGIN_SECONDS: f64 = 0.5;

/// `after_ms` is Settings > Frozen clip alarm (build 314); pass
/// [`FROZEN_AFTER_MS`] when it is unset. Times are milliseconds.
pub fn is_frozen(
    now: i64,
    last_change: i64,
    time: f64,
    total: f64,
    playing: bool,
    paused: bool,
    after_ms: i64,
) -> bool {
    if !playing || paused || last_change <= 0 {
        return false;
    }
    if total > 0.0 && total - time <= END_MARGIN_SECONDS {
        return false;
    }
    now - last_change >= after_ms
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-frozen.cpp`: when a playing clip counts as
    //! frozen.

    use super::*;

    const MOVED: i64 = 100_000; // when the clip's time last changed

    #[test]
    fn frozen_output() {
        let f = FROZEN_AFTER_MS;
        assert!(
            !is_frozen(MOVED + 2999, MOVED, 12.0, 60.0, true, false, f),
            "not yet: under three seconds since it moved"
        );
        assert!(
            is_frozen(MOVED + 3000, MOVED, 12.0, 60.0, true, false, f),
            "playing, not moved for three seconds: frozen"
        );
        assert!(
            !is_frozen(MOVED + 9000, MOVED, 12.0, 60.0, true, true, f),
            "a paused clip is not frozen"
        );
        assert!(
            !is_frozen(MOVED + 4000, MOVED, 12.0, 60.0, true, false, 5000),
            "set to 5 s: not frozen after 4"
        );
        assert!(
            is_frozen(MOVED + 1000, MOVED, 12.0, 60.0, true, false, 1000),
            "set to 1 s: frozen after 1"
        );
        assert!(
            !is_frozen(MOVED + 9000, MOVED, 12.0, 60.0, false, false, f),
            "nor one that is not playing"
        );
        assert!(
            !is_frozen(MOVED + 9000, MOVED, 59.8, 60.0, true, false, f),
            "nor one at its end, holding its last frame"
        );
        assert!(
            is_frozen(MOVED + 9000, MOVED, 59.0, 60.0, true, false, f),
            "but a second before the end, it is"
        );
        assert!(
            !is_frozen(MOVED + 9000, 0, 0.0, 60.0, true, false, f),
            "no time ever received (OSC off): nothing is flagged"
        );
        assert!(
            is_frozen(MOVED + 9000, MOVED, 5.0, 0.0, true, false, f),
            "a stream with no length still counts once its time stops"
        );
    }
}
