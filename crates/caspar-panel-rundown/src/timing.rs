//! `RundownTimingBar`'s walk: what each row counts, the total, and how much is
//! left from the selected row. The arithmetic is `RundownTiming`'s.

use std::collections::HashMap;

use crate::format::{timecode_to_seconds, MILLISECONDS};
use crate::model::{DisplaySettings, ItemId, RundownItem, RundownTab};
use caspar_common::rundown_timing::{clip_seconds, duration_seconds, over_by, parse_hard_out};

/// A row the bar counts, in play order, with its length in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leaf {
    /// The row.
    pub item: ItemId,
    /// Its length in seconds.
    pub seconds: f64,
}

/// The bar's figures for one rundown.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Timing {
    /// The rows counted, in play order.
    pub leaves: Vec<Leaf>,
    /// The whole rundown's length.
    pub total_seconds: f64,
    /// What is left from the selected row.
    pub remaining_seconds: f64,
    /// Each group's worked-out length: the sum of what is in it, whether or
    /// not its own Duration stands for it. Shown on the group's row.
    pub group_lengths: HashMap<ItemId, f64>,
}

/// `itemSeconds`: a clip's length, or a Duration.
pub fn item_seconds(item: &RundownItem, settings: &DisplaySettings) -> f64 {
    if item.item_type == "MOVIE" || item.item_type == "AUDIO" {
        let (length, seek, frames) = match &item.clip {
            Some(clip) => (
                timecode_to_seconds(&clip.timecode),
                clip.seek_frames,
                clip.length_frames,
            ),
            // An empty `ClipTiming`.
            None => (0.0, 0, 0),
        };
        if item.item_type == "MOVIE" {
            return clip_seconds(length, seek, frames, item.fps);
        }
        return length;
    }
    duration_seconds(
        item.duration,
        settings.duration_unit == MILLISECONDS,
        item.fps,
    )
}

/// Whether `id` is somewhere below `item`.
fn holds(item: &RundownItem, id: ItemId) -> bool {
    item.children()
        .iter()
        .any(|child| child.id == id || holds(child, id))
}

/// What one walk fills in, besides [`Timing`].
struct Walk<'a> {
    settings: &'a DisplaySettings,
    current: Option<ItemId>,
    /// The first leaf that is the current row, is inside it, or holds it.
    first_at_current: Option<usize>,
}

fn walk(
    item: &RundownItem,
    w: &mut Walk<'_>,
    timing: &mut Timing,
    count_as_leaves: bool,
    inside_current: bool,
) -> f64 {
    if item.disabled {
        return 0.0;
    }
    let is_current = w.current == Some(item.id);
    let leaf = |timing: &mut Timing, seconds: f64, w: &mut Walk<'_>, may_hold: bool| {
        if w.first_at_current.is_none() {
            let at = is_current
                || inside_current
                || (may_hold && w.current.is_some_and(|c| holds(item, c)));
            if at {
                w.first_at_current = Some(timing.leaves.len());
            }
        }
        timing.leaves.push(Leaf {
            item: item.id,
            seconds,
        });
    };

    let Some(group) = &item.group else {
        let seconds = item_seconds(item, w.settings);
        if count_as_leaves {
            leaf(timing, seconds, w, false);
        }
        return seconds;
    };

    // A group's typed Duration is in milliseconds, whatever the item setting.
    let planned = item.duration as f64 / 1000.0;
    if planned > 0.0 && count_as_leaves {
        leaf(timing, planned, w, true);
    }

    let mut sum = 0.0;
    for child in &group.children {
        sum += walk(
            child,
            w,
            timing,
            count_as_leaves && planned <= 0.0,
            inside_current || is_current,
        );
    }
    timing.group_lengths.insert(item.id, sum);

    if planned > 0.0 {
        planned
    } else {
        sum
    }
}

/// `recompute`: the leaves, the total and what is left from the current row:
/// from the first leaf that is it, is inside it, or holds it.
pub fn compute(tab: &RundownTab, settings: &DisplaySettings) -> Timing {
    let mut timing = Timing::default();
    compute_into(tab, settings, &mut timing);
    timing
}

/// The original recomputes when the rundown changes; the bar here is
/// computed every frame it is drawn, so a slow rundown is written at most
/// once a second rather than on every frame.
fn slow_line_due() -> bool {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let due = last.is_none_or(|at| at.elapsed() >= Duration::from_secs(1));
    if due {
        *last = Some(Instant::now());
    }
    due
}

/// [`compute`] into `timing`, keeping its buffers: the panel does this every
/// frame, so it allocates nothing once they are big enough. A slow walk is
/// logged as `RundownTimingBar` logs one ("Rundown timing took N ms for M
/// items", from 30 ms), at most once a second.
pub fn compute_into(tab: &RundownTab, settings: &DisplaySettings, timing: &mut Timing) {
    let clock = std::time::Instant::now();
    compute_into_untimed(tab, settings, timing);
    let took = clock.elapsed().as_millis();
    if took >= 30 && slow_line_due() {
        log::debug!(
            "Rundown timing took {took} ms for {} items",
            timing.leaves.len()
        );
    }
}

fn compute_into_untimed(tab: &RundownTab, settings: &DisplaySettings, timing: &mut Timing) {
    timing.leaves.clear();
    timing.group_lengths.clear();
    let mut w = Walk {
        settings,
        current: tab.current,
        first_at_current: None,
    };
    for item in &tab.items {
        walk(item, &mut w, timing, true, false);
    }
    timing.total_seconds = timing.leaves.iter().map(|l| l.seconds).sum();
    timing.remaining_seconds = timing.total_seconds;
    if tab.current.is_some() {
        let stop = w.first_at_current.unwrap_or(timing.leaves.len());
        let before: f64 = timing.leaves[..stop].iter().map(|l| l.seconds).sum();
        timing.remaining_seconds = (timing.total_seconds - before).max(0.0);
    }
}

/// The clock half of the bar: `None` without a hard out, else how far over
/// (positive) or under the rundown will finish.
pub fn hard_out_over(hard_out: &str, now_seconds: i32, remaining_seconds: f64) -> Option<f64> {
    let hard_out = parse_hard_out(hard_out);
    (hard_out >= 0).then(|| over_by(now_seconds, remaining_seconds, hard_out))
}

/// `hardOutEdited`: what the field holds after the operator leaves it.
/// Cleared is cleared; a time of day is tidied to `HH:MM:SS`; anything else
/// goes back to what it was.
pub fn edited_hard_out(typed: &str, previous: &str) -> String {
    use caspar_common::rundown_timing::format_time_of_day;
    let typed = typed.trim();
    if typed.is_empty() {
        return String::new();
    }
    let seconds = parse_hard_out(typed);
    if seconds < 0 {
        return previous.to_string();
    }
    format_time_of_day(seconds)
}

/// The hard-out field's validator, `^\d{0,2}(:\d{0,2}(:\d{0,2})?)?$`: whether
/// a keystroke's result may stand in the field at all.
pub fn hard_out_input_allowed(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    parts.len() <= 3
        && parts
            .iter()
            .all(|p| p.len() <= 2 && p.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ClipTiming, Group};

    fn settings() -> DisplaySettings {
        DisplaySettings::default()
    }

    fn timed(id: u64, ms: i32) -> RundownItem {
        let mut item = RundownItem::new(id, "TEMPLATE", "t");
        item.duration = ms;
        item
    }

    fn group(id: u64, ms: i32, children: Vec<RundownItem>) -> RundownItem {
        let mut item = RundownItem::new(id, "GROUP", "g");
        item.duration = ms;
        item.group = Some(Group {
            expanded: true,
            notes: String::new(),
            children,
        });
        item
    }

    fn tab(items: Vec<RundownItem>, current: Option<u64>) -> RundownTab {
        let mut tab = RundownTab::new(1, "");
        tab.items = items;
        tab.current = current.map(ItemId);
        tab
    }

    #[test]
    fn clips_count_their_trimmed_length() {
        let mut movie = RundownItem::new(1, "MOVIE", "m");
        movie.fps = 25.0;
        movie.clip = Some(ClipTiming {
            timecode: "00:00:10:00".into(),
            seek_frames: 50,
            length_frames: 0,
        });
        assert_eq!(item_seconds(&movie, &settings()), 8.0);

        let mut audio = RundownItem::new(2, "AUDIO", "a");
        audio.fps = 25.0;
        audio.clip = Some(ClipTiming {
            timecode: "00:00:10:00".into(),
            seek_frames: 50,
            length_frames: 0,
        });
        assert_eq!(
            item_seconds(&audio, &settings()),
            10.0,
            "audio ignores Seek"
        );
    }

    #[test]
    fn durations_follow_the_unit_setting() {
        let mut item = timed(1, 50);
        item.fps = 25.0;
        let mut frames = settings();
        frames.duration_unit = "Frames".into();
        assert_eq!(item_seconds(&item, &frames), 2.0);
        assert_eq!(item_seconds(&item, &settings()), 0.05);
    }

    #[test]
    fn disabled_rows_count_nothing() {
        let mut off = timed(2, 5000);
        off.disabled = true;
        let t = compute(&tab(vec![timed(1, 1000), off], None), &settings());
        assert_eq!(t.total_seconds, 1.0);
        assert_eq!(t.leaves.len(), 1);
    }

    #[test]
    fn a_group_with_its_own_duration_stands_for_its_items() {
        let g = group(10, 60_000, vec![timed(11, 5000), timed(12, 5000)]);
        let t = compute(&tab(vec![timed(1, 1000), g], None), &settings());
        assert_eq!(t.total_seconds, 61.0);
        assert_eq!(
            t.leaves.iter().map(|l| l.item.0).collect::<Vec<_>>(),
            [1, 10]
        );
        assert_eq!(
            t.group_lengths[&ItemId(10)],
            10.0,
            "the row still shows the sum"
        );
    }

    #[test]
    fn a_group_without_one_counts_what_is_in_it() {
        let g = group(10, 0, vec![timed(11, 5000), timed(12, 7000)]);
        let t = compute(&tab(vec![g, timed(2, 1000)], None), &settings());
        assert_eq!(t.total_seconds, 13.0);
        assert_eq!(
            t.leaves.iter().map(|l| l.item.0).collect::<Vec<_>>(),
            [11, 12, 2]
        );
    }

    // difference: panel-rundown/timing-bar-recomputes-every-frame-drawn
    #[test]
    fn from_selected_starts_at_the_selected_leaf() {
        let items = || vec![timed(1, 1000), timed(2, 2000), timed(3, 4000)];
        assert_eq!(
            compute(&tab(items(), Some(2)), &settings()).remaining_seconds,
            6.0
        );
        assert_eq!(
            compute(&tab(items(), None), &settings()).remaining_seconds,
            7.0
        );
    }

    #[test]
    fn from_selected_on_a_group_and_inside_a_planned_group() {
        // A group selected: from its first leaf.
        let open = || group(10, 0, vec![timed(11, 2000), timed(12, 3000)]);
        let t = compute(&tab(vec![timed(1, 1000), open()], Some(10)), &settings());
        assert_eq!(t.remaining_seconds, 5.0);

        // A row inside a group counted by its own Duration: from the group.
        let planned = group(10, 60_000, vec![timed(11, 2000), timed(12, 3000)]);
        let t = compute(&tab(vec![timed(1, 1000), planned], Some(12)), &settings());
        assert_eq!(t.remaining_seconds, 60.0);
    }

    #[test]
    fn hard_out_editing() {
        assert_eq!(edited_hard_out("21:00", ""), "21:00:00");
        assert_eq!(edited_hard_out("  ", "21:00:00"), "");
        assert_eq!(edited_hard_out("25:00", "21:00:00"), "21:00:00");
        assert!(hard_out_input_allowed("21:0"));
        assert!(hard_out_input_allowed(""));
        assert!(!hard_out_input_allowed("211"));
        assert!(!hard_out_input_allowed("1:2:3:4"));
        assert!(!hard_out_input_allowed("2a"));
        assert_eq!(hard_out_over("", 0, 0.0), None);
        assert_eq!(hard_out_over("01:00", 3600, 60.0), Some(60.0));
    }
}
