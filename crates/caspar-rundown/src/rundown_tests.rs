// The timing walk, repository changes, group summaries and OSC control.

use crate::basic::make;
use crate::item::types;
use crate::repository::RepositoryChangeKind;
use crate::testkit::*;
use crate::{Effect, ItemId, PlayoutType, RepositoryChange, RundownControl};

// ----- timing -----

/// a = 1 s, b = 2 s, c = 4 s, d = 8 s: every sum names its rows.
fn seconds(r: &R) -> impl Fn(ItemId) -> f64 + '_ {
    |id| match r.tree().item(id).label.as_str() {
        "a" => 1.0,
        "b" => 2.0,
        "c" => 4.0,
        "d" => 8.0,
        _ => 0.0,
    }
}

fn timed(r: &R) -> Vec<(String, f64)> {
    r.timing(&seconds(r))
        .items
        .iter()
        .map(|t| (label(r, Some(t.item)), t.seconds))
        .collect()
}

#[test]
fn the_total_is_every_row_in_play_order() {
    let r = build("a G[b c] d");
    let timing = r.timing(&seconds(&r));
    assert_eq!(
        timed(&r),
        [
            ("a".into(), 1.0),
            ("b".into(), 2.0),
            ("c".into(), 4.0),
            ("d".into(), 8.0)
        ]
    );
    assert_eq!(timing.total_seconds, 15.0);
    assert_eq!(timing.remaining_seconds, 15.0);
    assert_eq!(timing.group_lengths, [(id(&r, "G"), 6.0)]);
}

#[test]
fn what_is_left_counts_from_the_selected_row() {
    let mut r = build("a G[b c] d");
    for (current, left) in [("a", 15.0), ("c", 12.0), ("G", 14.0), ("d", 8.0)] {
        pick(&mut r, current);
        assert_eq!(r.timing(&seconds(&r)).remaining_seconds, left, "{current}");
    }
}

#[test]
fn disabled_rows_and_groups_count_nothing() {
    let mut r = build("a G[b H[c]] d");
    cmd(&mut r, "b").disabled = true;
    let timing = r.timing(&seconds(&r));
    assert_eq!(timing.total_seconds, 13.0);
    // Inner groups first.
    assert_eq!(
        timing.group_lengths,
        [(id(&r, "H"), 4.0), (id(&r, "G"), 4.0)]
    );

    cmd(&mut r, "G").disabled = true;
    let timing = r.timing(&seconds(&r));
    assert_eq!(timing.total_seconds, 9.0);
    assert!(timing.group_lengths.is_empty());
}

#[test]
fn a_group_with_a_duration_counts_as_that_and_not_its_rows() {
    let mut r = build("a G[b c] d");
    cmd(&mut r, "G").duration = 10_000;
    let timing = r.timing(&seconds(&r));
    assert_eq!(
        timed(&r),
        [("a".into(), 1.0), ("G".into(), 10.0), ("d".into(), 8.0)]
    );
    assert_eq!(timing.total_seconds, 19.0);
    // The group's own row still shows the sum of what is in it.
    assert_eq!(timing.group_lengths, [(id(&r, "G"), 6.0)]);

    // A row inside it selected: left counts from the group.
    pick(&mut r, "c");
    assert_eq!(r.timing(&seconds(&r)).remaining_seconds, 18.0);
}

// ----- repository changes -----

fn story(r: &mut R, name: &str, story: &str) {
    cmd(r, name).story_id = story.into();
}

fn add(story_id: &str, outline: &str) -> RepositoryChange<crate::BasicCommand> {
    let mut items = data(outline);
    for item in &mut items {
        item.item.command.story_id = story_id.into();
    }
    RepositoryChange {
        kind: RepositoryChangeKind::Add,
        story_id: story_id.into(),
        items,
    }
}

fn remove(story_id: &str) -> RepositoryChange<crate::BasicCommand> {
    RepositoryChange {
        kind: RepositoryChangeKind::Remove,
        story_id: story_id.into(),
        items: Vec::new(),
    }
}

fn stories() -> R {
    let mut r = build("a b c");
    story(&mut r, "a", "s1");
    story(&mut r, "b", "s1");
    story(&mut r, "c", "s2");
    r
}

#[test]
fn changes_wait_until_they_are_applied() {
    let mut r = stories();
    assert!(!r.has_repository_changes());
    r.add_repository_change(add("s1", "n G[x]"));
    r.add_repository_change(remove("s2"));
    assert!(r.has_repository_changes());
    assert_eq!(outline(&r), "a b c");

    pick(&mut r, "a");
    r.take_effects();
    r.apply_repository_changes();
    // The added items are for the selected story, so they keep waiting.
    assert_eq!(outline(&r), "a b");
    assert!(r.has_repository_changes());
    assert_eq!(
        r.take_effects(),
        [
            Effect::status("Updating rundown..."),
            Effect::StructureChanged,
            Effect::status("")
        ]
    );
}

#[test]
fn added_items_go_after_the_last_row_of_their_story_or_to_the_top() {
    let mut r = stories();
    pick(&mut r, "c");
    r.add_repository_change(add("s1", "n G[x]"));
    r.add_repository_change(add("s9", "top"));
    r.apply_repository_changes();
    // Groups arrive collapsed.
    assert_eq!(outline(&r), "top a b n G(x) c");
    assert!(!r.has_repository_changes());
    assert_eq!(label(&r, r.current()), "c");
}

#[test]
fn a_removal_takes_every_top_level_row_of_the_story_except_under_the_selection() {
    let mut r = build("a G[x] c");
    story(&mut r, "a", "s1");
    story(&mut r, "G", "s1");
    story(&mut r, "c", "s2");
    // A row inside a group is in the group's story.
    pick(&mut r, "x");
    r.add_repository_change(remove("s1"));
    r.apply_repository_changes();
    assert_eq!(outline(&r), "a G[x] c");
    assert!(r.has_repository_changes());

    pick(&mut r, "c");
    r.apply_repository_changes();
    assert_eq!(outline(&r), "c");
    assert!(!r.has_repository_changes());
}

// ----- group summaries -----

#[test]
fn a_group_counts_the_rows_directly_in_it_by_type() {
    let mut r = build("G[s:a m:b m:c t:d H[m:deep] e]");
    let g = id(&r, "G");
    let mut audio = make::item(types::AUDIO, "f");
    audio.command.channel = 3;
    r.append_to_group(g, audio);

    let info = r.group_info(g);
    assert_eq!(
        (
            info.images,
            info.videos,
            info.templates,
            info.audio,
            info.others
        ),
        (1, 2, 1, 1, 2)
    );
    assert_eq!(info.channels.iter().copied().collect::<Vec<_>>(), [1, 3]);
    assert_eq!(r.group_info(id(&r, "H")).videos, 1);
}

// ----- OSC control -----

#[test]
fn remote_control_needs_to_be_allowed_and_a_button_going_down() {
    let mut r = build("a b c");
    let h = TestHost::default();
    pick(&mut r, "b");
    assert!(!r.allow_remote_triggering());
    assert!(!r.remote_control(&h, RundownControl::Up, Some(1), false));
    assert_eq!(label(&r, r.current()), "b");

    r.set_allow_remote_triggering(true);
    assert!(!r.remote_control(&h, RundownControl::Up, None, false));
    assert!(!r.remote_control(&h, RundownControl::Up, Some(0), false));
    assert!(r.remote_control(&h, RundownControl::Up, Some(1), false));
    assert_eq!(label(&r, r.current()), "a");
    r.remote_control(&h, RundownControl::Bottom, Some(1), false);
    assert_eq!(label(&r, r.current()), "c");
    r.remote_control(&h, RundownControl::Top, Some(1), false);
    assert_eq!(label(&r, r.current()), "a");
    r.remote_control(&h, RundownControl::Down, Some(1), false);
    assert_eq!(label(&r, r.current()), "b");
}

#[test]
fn a_remote_command_runs_on_the_current_row() {
    let mut r = build("a b");
    let h = TestHost::default();
    r.set_allow_remote_triggering(true);
    let stop = RundownControl::Command(PlayoutType::Stop);
    assert!(!r.remote_control(&h, stop, Some(1), false));

    pick(&mut r, "b");
    r.take_effects();
    assert!(r.remote_control(&h, stop, Some(1), false));
    let effects = r.take_effects();
    assert_eq!(executes(&r, &effects), ["b:Stop"]);
}

#[test]
fn play_now_if_channel_plays_the_rows_on_that_channel() {
    let mut r = build("G[a b c] d");
    let h = TestHost::default();
    r.set_allow_remote_triggering(true);
    cmd(&mut r, "b").channel = 2;
    cmd(&mut r, "c").channel = 2;
    let c = id(&r, "c");
    r.tree_mut().node_mut(c).item.device_name = "atem".into();

    let control = RundownControl::PlayNowIfChannel;
    assert!(!r.remote_control(&h, control, Some(2), false));

    pick(&mut r, "G");
    r.take_effects();
    assert!(r.remote_control(&h, control, Some(2), false));
    let effects = r.take_effects();
    // Only CasparCG devices.
    assert_eq!(executes(&r, &effects), ["b:PlayNow"]);
    assert!(!r.remote_control(&h, control, Some(7), false));

    pick(&mut r, "d");
    assert!(r.remote_control(&h, control, Some(1), false));
    assert!(!r.remote_control(&h, control, Some(2), false));
}
