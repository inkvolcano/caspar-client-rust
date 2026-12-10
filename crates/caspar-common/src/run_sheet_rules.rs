//! `Common/RunSheetRules.h`: the run sheet's timing column (build 304) - when
//! each item starts.
//!
//! The lengths are the timing bar's own, so the sheet and the bar always
//! agree. An item the bar does not count on its own - inside a group that has
//! a planned Duration, or disabled - has no start of its own (`-1` in, empty
//! out).
//!
//! With a hard out, starts are times of day, back-timed so the last item ends
//! at the hard out; without one they are offsets from the top, `"+4:05"`.

use crate::rundown_timing;

/// `lengths`: seconds per row in rundown order, `-1` for a row with no length
/// of its own. `hard_out_seconds`: seconds since midnight, or `-1` for none.
pub fn starts(lengths: &[f64], hard_out_seconds: i32) -> Vec<String> {
    let total = total(lengths);

    let mut out = Vec::with_capacity(lengths.len());
    let mut offset = 0.0;
    for &length in lengths {
        if length < 0.0 {
            out.push(String::new());
            continue;
        }

        if hard_out_seconds >= 0 {
            // int(x + 0.5): truncation toward zero, as the C++ cast does.
            let mut at = hard_out_seconds - (total - offset + 0.5) as i32;
            while at < 0 {
                at += 24 * 3600;
            }
            out.push(rundown_timing::format_time_of_day(at % (24 * 3600)));
        } else {
            out.push(format!("+{}", rundown_timing::format_length(offset)));
        }
        offset += length;
    }
    out
}

/// The run time, leaving out rows without a length.
pub fn total(lengths: &[f64]) -> f64 {
    lengths
        .iter()
        .filter(|&&length| length >= 0.0)
        .fold(0.0, |sum, length| sum + length)
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-runsheet.cpp`.

    use super::*;

    #[test]
    fn run_sheet() {
        // An opener of 30 s, a group header with no length of its own, a 4:05
        // clip, a 10 s sting.
        let lengths = [30.0, -1.0, 245.0, 10.0];
        let offsets = starts(&lengths, -1);
        assert!(
            offsets == ["+0:00", "", "+0:30", "+4:35"],
            "without a hard out: offsets from the top - {}",
            offsets.join(" | ")
        );
        assert!(
            total(&lengths) == 285.0,
            "the total leaves out rows without a length"
        );

        let hard_out = 21 * 3600; // 21:00:00
        let times = starts(&lengths, hard_out);
        assert!(
            times == ["20:55:15", "", "20:55:45", "20:59:50"],
            "with a hard out: back-timed so the last item ends on it - {}",
            times.join(" | ")
        );

        let after_midnight = starts(&[600.0, 600.0], 5 * 60); // hard out 00:05
        assert!(
            after_midnight == ["23:45:00", "23:55:00"],
            "a hard out just after midnight starts the evening before"
        );
        assert!(starts(&[], -1).is_empty(), "an empty rundown has no starts");
    }
}
