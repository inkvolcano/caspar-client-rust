//! Editing rows while they are on air (work item 324): the operator changes
//! a playing, looping or Duration-timed row's clip, channel, layer or delay,
//! moves it into or out of a group, deletes it (or its group), undoes and
//! redoes that, pastes over it, closes its tab or reloads the rundown, and
//! the original's and the port's AMCP are compared to the millisecond, as
//! for the timelines.
//!
//! The steps are the oracle's (`oracle/autoplay/autoplay_oracle.cpp`,
//! `runEdit`); here each one is done the way the window does it: the
//! Inspector's setters on the row's command, the rundown's own edit
//! operations (`caspar_rundown::Rundown`), its clipboard and undo stack, a
//! reload that empties the rundown and reads the file again, and a closed
//! tab whose on-air state is dropped (`HostedPanels::play` keeps on-air
//! state only for open tabs).

use super::*;

use caspar_rundown::Clipboard;

/// What the edit steps keep between steps of a case.
#[derive(Default)]
pub(super) struct EditState {
    /// Ctrl+C's copy.
    clipboard: Option<Clipboard<Command>>,
    /// The tab was closed: nothing of it runs any more.
    pub(super) closed: bool,
}

/// The edit verbs; `play`, `stop` and the rest are not edits.
pub(super) fn is_edit(action: &str) -> bool {
    matches!(
        action,
        "set"
            | "delete"
            | "group"
            | "ungroup"
            | "into"
            | "outof"
            | "copy"
            | "paste"
            | "pasteprops"
            | "undo"
            | "redo"
            | "reload"
            | "close"
    )
}

/// Selects `rows` (paths joined by commas; the first is current), as the
/// oracle's `selectRows`. False when a path names no row.
fn select(rundown: &mut CommandRundown, rows: &str) -> bool {
    let mut ids = Vec::new();
    for path in rows.split(',') {
        match find_row(rundown, path) {
            Some(id) => ids.push(id),
            None => return false,
        }
    }
    rundown.select(ids.first().copied(), &ids);
    true
}

/// An Inspector edit on the row's command (what the Inspector's editors
/// call); the Target as `InspectorEvent::TargetChanged` sets it.
fn set_property(rundown: &mut CommandRundown, id: ItemId, property: &str, value: &str) {
    let number = || value.parse::<i32>().unwrap_or(0);
    let flag = value == "true";
    let item = &mut rundown.tree_mut().node_mut(id).item;
    match property {
        "channel" => item.command.base_mut().set_channel(number()),
        "videolayer" => item.command.base_mut().set_videolayer(number()),
        "delay" => item.command.base_mut().set_delay(number()),
        "duration" => item.command.base_mut().set_duration(number()),
        "target" => {
            item.name = value.to_string();
            match &mut item.command {
                Command::Movie(c) => c.set_video_name(value),
                Command::Still(c) => c.set_image_name(value),
                Command::Template(c) => c.set_template_name(value),
                _ => {}
            }
        }
        "loop" => match &mut item.command {
            Command::Movie(c) => c.set_loop(flag),
            Command::Group(c) => c.set_loop(flag),
            _ => {}
        },
        "autoPlay" => match &mut item.command {
            Command::Movie(c) => c.set_auto_play(flag),
            Command::Still(c) => c.set_auto_play(flag),
            Command::Template(c) => c.set_auto_play(flag),
            Command::Group(c) => c.set_auto_play(flag),
            _ => {}
        },
        other => panic!("no such edit property: {other}"),
    }
}

/// Does one edit step on the port. `row` is the step's row and what
/// follows it (`set`'s property and value).
pub(super) fn apply(run: &mut Run, case: &Case, at: u64, action: &str, row: &str) {
    let desk = &mut run.edit;
    if desk.closed {
        return;
    }
    let (rows, args) = row.split_once(' ').unwrap_or((row, ""));
    let rundown = run.player.rundown_mut();
    match action {
        "close" => {
            desk.closed = true;
            return;
        }
        "undo" => {
            rundown.undo();
        }
        "redo" => {
            rundown.redo();
        }
        "reload" => {
            // RundownTreeWidget::reloadRundown: emptied, then the file read
            // again (the edits since it was saved are gone).
            rundown.remove_all_items();
            // What emptying it sends is compared too (the original sends
            // nothing).
            let events = run.player.settle(&Desk, &run.studio, at);
            run.record(at, events);
            let rundown = run.player.rundown_mut();
            rundown
                .open_xml(&case.xml)
                .expect("the case's rundown opens");
            let first = rundown.tree().children(None).first().copied();
            rundown.set_current(first);
        }
        _ => {
            if !select(rundown, rows) {
                return;
            }
            match action {
                "set" => {
                    let (property, value) = args.split_once(' ').unwrap_or((args, ""));
                    let id = rundown.current().expect("a row was selected");
                    set_property(rundown, id, property, value);
                }
                "delete" => rundown.remove_selected_items(),
                "group" => {
                    rundown.group_items(Command::for_item_type("GROUP").unwrap());
                }
                "ungroup" => rundown.ungroup_items(),
                "into" => rundown.move_item_into_group(),
                "outof" => rundown.move_item_out_of_group(),
                "copy" => desk.clipboard = Some(rundown.copy_selected_items()),
                "paste" => {
                    if let Some(clipboard) = desk.clipboard.as_mut() {
                        rundown.paste_clipboard(clipboard);
                    }
                }
                "pasteprops" => {
                    if let Some(clipboard) = desk.clipboard.as_ref() {
                        rundown.paste_item_properties(clipboard, false);
                    }
                }
                other => panic!("not an edit: {other}"),
            }
        }
    }
    let events = run.player.settle(&Desk, &run.studio, at);
    run.record(at, events);
}

// ---------------------------------------------------------------------------
// The matrix
// ---------------------------------------------------------------------------

fn movie(label: &str, clip: &str, layer: i32, extra: &str) -> String {
    let flag = |name: &str| extra.contains(name);
    let delay = number(extra, "delay=");
    let duration = number(extra, "duration=");
    format!(
        "<item><type>MOVIE</type><devicename>{MAIN}</devicename><label>{label}</label>\
         <name>{clip}</name><channel>1</channel><videolayer>{layer}</videolayer>\
         <delay>{delay}</delay><duration>{duration}</duration>{COMMON}\
         <transition>CUT</transition><transitionDuration>0</transitionDuration>\
         <tween>Linear</tween><direction>RIGHT</direction><seek>0</seek><length>0</length>\
         <loop>{looped}</loop><freezeonload>false</freezeonload><triggeronnext>false</triggeronnext>\
         <autoplay>{auto_play}</autoplay><autoloop>false</autoloop><autoloopdelay>1</autoloopdelay>\
         <color>Transparent</color><timecode></timecode></item>",
        looped = flag("loop "),
        auto_play = flag("autoplay"),
    )
}

fn still(label: &str, layer: i32, extra: &str) -> String {
    let delay = number(extra, "delay=");
    let duration = number(extra, "duration=");
    format!(
        "<item><type>STILL</type><devicename>{MAIN}</devicename><label>{label}</label>\
         <name>STILLS/{label}</name><channel>1</channel><videolayer>{layer}</videolayer>\
         <delay>{delay}</delay><duration>{duration}</duration>{COMMON}\
         <transition>CUT</transition><transitionDuration>0</transitionDuration>\
         <tween>Linear</tween><direction>RIGHT</direction><useauto>false</useauto>\
         <triggeronnext>false</triggeronnext><autoplay>{auto_play}</autoplay>\
         <autoloop>false</autoloop><autoloopdelay>1</autoloopdelay><color>Transparent</color></item>",
        auto_play = extra.contains("autoplay"),
    )
}

fn template(label: &str, layer: i32, extra: &str) -> String {
    let duration = number(extra, "duration=");
    format!(
        "<item><type>TEMPLATE</type><devicename>{MAIN}</devicename><label>{label}</label>\
         <name>STRAPS/LOWER_THIRD</name><channel>1</channel><videolayer>{layer}</videolayer>\
         <delay>0</delay><duration>{duration}</duration>{COMMON}\
         <flashlayer>1</flashlayer><invokes><invoke></invoke></invokes>\
         <invokehotkeyindex>0</invokehotkeyindex><invokelabels><invokelabel></invokelabel></invokelabels>\
         <usestoreddata>false</usestoreddata><useuppercasedata>false</useuppercasedata>\
         <triggeronnext>false</triggeronnext><autoplay>false</autoplay>\
         <sendasjson>false</sendasjson><newlinebehavior>2</newlinebehavior>\
         <autoloop>false</autoloop><autoloopdelay>1</autoloopdelay>\
         <templatedata><componentdata><id>f0</id><value>{label}</value></componentdata></templatedata>\
         <color>Transparent</color></item>"
    )
}

fn group(label: &str, extra: &str, rows: &[String]) -> String {
    format!(
        "<item><type>GROUP</type><label>{label}</label><expanded>true</expanded>\
         <channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration>{COMMON}\
         <notes></notes><autoplay>{auto_play}</autoplay><loop>{looped}</loop>\
         <autoloop>false</autoloop><autoloopdelay>1</autoloopdelay><color>Transparent</color>\
         <items>{rows}</items></item>",
        auto_play = extra.contains("autoplay"),
        looped = extra.contains("loop"),
        rows = rows.concat(),
    )
}

fn number(extra: &str, key: &str) -> u64 {
    extra
        .split(' ')
        .find_map(|word| word.strip_prefix(key))
        .map_or(0, |n| n.parse().unwrap())
}

fn case(name: &str, rows: &[String], steps: &[(u64, &str)], end: u64) -> Case {
    Case {
        name: name.to_string(),
        delay_type: "Milliseconds".into(),
        duration_unit: "Milliseconds".into(),
        xml: format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><items>\
             <allowremotetriggering>false</allowremotetriggering>{}</items>",
            rows.concat()
        ),
        steps: steps
            .iter()
            .map(|(at, step)| {
                let (action, row) = step.split_once(' ').unwrap_or((step, ""));
                (*at, action.to_string(), row.to_string())
            })
            .collect(),
        end,
    }
}

/// The matrix: every edit on a row that is playing, looping, waiting for
/// its delay or for its Duration STOP. Clips are `<name>_<frames>` at 25
/// fps (`CLIPS/A_100` is 4 s).
pub(super) fn cases() -> Vec<Case> {
    // A still with a Duration STOP at 3 s, and another row to edit.
    let timed = || {
        vec![
            still("Timed", 20, "duration=3000"),
            still("Other", 21, "duration=6000"),
        ]
    };
    // A still waiting 2 s for its delay.
    let delayed = || vec![still("Delayed", 30, "delay=2000"), still("Other", 31, "")];
    // A 2 s movie with Auto-Loop (1 s), switched on by the `autoloop` step.
    let looper = || {
        vec![
            movie("Looper", "CLIPS/L_50", 40, ""),
            still("Other", 41, ""),
        ]
    };
    // A movie that hands over to the next row by Auto Play.
    let handover = || {
        vec![
            movie("Opener", "CLIPS/A_75", 10, "autoplay"),
            still("After", 10, "autoplay duration=2000"),
        ]
    };
    // A group that plays its rows one after the other.
    let auto_group = |extra: &str| {
        vec![group(
            "Show",
            extra,
            &[
                movie("One", "CLIPS/G1_50", 10, "autoplay"),
                movie("Two", "CLIPS/G2_50", 10, "autoplay"),
                still("Three", 10, "autoplay duration=1500"),
            ],
        )]
    };
    // A group of two timed stills, then a timed still after it.
    let group_then_timed = || {
        vec![
            group(
                "Box",
                "",
                &[
                    still("In1", 50, "duration=4000"),
                    still("In2", 51, "duration=4000"),
                ],
            ),
            still("Timed", 20, "duration=3000"),
        ]
    };

    let mut cases = vec![
        // The clip, channel, layer, delay, Duration of a timed row.
        case(
            "timed-layer",
            &timed(),
            &[(0, "play 0"), (1000, "set 0 videolayer 25")],
            6000,
        ),
        case(
            "timed-channel",
            &timed(),
            &[(0, "play 0"), (1000, "set 0 channel 2")],
            6000,
        ),
        case(
            "timed-duration-longer",
            &timed(),
            &[(0, "play 0"), (1000, "set 0 duration 5000")],
            8000,
        ),
        case(
            "timed-duration-shorter",
            &timed(),
            &[(0, "play 0"), (1000, "set 0 duration 500")],
            6000,
        ),
        case(
            "timed-target",
            &timed(),
            &[(0, "play 0"), (1000, "set 0 target STILLS/NEW")],
            6000,
        ),
        case(
            "timed-replay-after-layer",
            &timed(),
            &[
                (0, "play 0"),
                (1000, "set 0 videolayer 25"),
                (1500, "play 0"),
            ],
            7000,
        ),
        case(
            "template-timed-layer",
            &[template("Strap", 60, "duration=2000")],
            &[(0, "play 0"), (500, "set 0 videolayer 61")],
            5000,
        ),
        // A delayed row before its delay has passed.
        case(
            "delayed-delay",
            &delayed(),
            &[(0, "play 0"), (500, "set 0 delay 4000")],
            6000,
        ),
        case(
            "delayed-layer",
            &delayed(),
            &[(0, "play 0"), (500, "set 0 videolayer 35")],
            6000,
        ),
        case(
            "delayed-target",
            &delayed(),
            &[(0, "play 0"), (500, "set 0 target STILLS/NEW")],
            6000,
        ),
        case(
            "delayed-delete",
            &delayed(),
            &[(0, "play 0"), (500, "delete 0")],
            6000,
        ),
        case(
            "delayed-close",
            &delayed(),
            &[(0, "play 0"), (500, "close")],
            6000,
        ),
        // A looping row.
        case(
            "loop-layer",
            &looper(),
            &[(0, "autoloop 0"), (2500, "set 0 videolayer 45")],
            12000,
        ),
        case(
            "loop-target",
            &looper(),
            &[(0, "autoloop 0"), (2500, "set 0 target CLIPS/N_25")],
            12000,
        ),
        case(
            "loop-channel",
            &looper(),
            &[(0, "autoloop 0"), (2500, "set 0 channel 2")],
            12000,
        ),
        case(
            "loop-delete",
            &looper(),
            &[(0, "autoloop 0"), (2500, "delete 0")],
            12000,
        ),
        case(
            "loop-delete-other",
            &looper(),
            &[(0, "autoloop 0"), (2500, "delete 1")],
            12000,
        ),
        case(
            "loop-close",
            &looper(),
            &[(0, "autoloop 0"), (2500, "close")],
            12000,
        ),
        case(
            "loop-reload",
            &looper(),
            &[(0, "autoloop 0"), (2500, "reload")],
            12000,
        ),
        case(
            "loop-undo-delete",
            &looper(),
            &[
                (0, "autoloop 0"),
                (2500, "delete 1"),
                (3200, "undo"),
                (3900, "redo"),
            ],
            12000,
        ),
        case(
            "loop-group",
            &looper(),
            &[(0, "autoloop 0"), (2500, "group 0")],
            12000,
        ),
        // A movie's own LOOP switched while it plays.
        case(
            "movie-loop-off",
            &[movie("Clip", "CLIPS/A_100", 10, "loop ")],
            &[(0, "play 0"), (1000, "set 0 loop false")],
            6000,
        ),
        case(
            "movie-loop-on",
            &[movie("Clip", "CLIPS/A_100", 10, "")],
            &[(0, "play 0"), (1000, "set 0 loop true")],
            6000,
        ),
        case(
            "movie-loop-on-stopped",
            &[movie("Clip", "CLIPS/A_100", 10, "")],
            &[(0, "play 0"), (1000, "stop 0"), (1500, "set 0 loop true")],
            6000,
        ),
        // A movie that hands over by Auto Play.
        case(
            "handover-layer",
            &handover(),
            &[(0, "play 0"), (1000, "set 0 videolayer 12")],
            8000,
        ),
        case(
            "handover-target",
            &handover(),
            &[(0, "play 0"), (1000, "set 0 target CLIPS/B_50")],
            8000,
        ),
        case(
            "handover-next-layer",
            &handover(),
            &[(0, "play 0"), (1000, "set 1 videolayer 12")],
            8000,
        ),
        case(
            "handover-autoplay-off",
            &handover(),
            &[(0, "play 0"), (1000, "set 0 autoPlay false")],
            8000,
        ),
        case(
            "handover-delete-next",
            &handover(),
            &[(0, "play 0"), (1000, "delete 1")],
            8000,
        ),
        case(
            "handover-delete-playing",
            &handover(),
            &[(0, "play 0"), (1000, "delete 0")],
            8000,
        ),
        // A group playing its rows.
        case(
            "group-child-layer",
            &auto_group("autoplay"),
            &[(0, "play 0"), (500, "set 0.1 videolayer 15")],
            10000,
        ),
        case(
            "group-delete",
            &auto_group("autoplay"),
            &[(0, "play 0"), (1000, "delete 0")],
            10000,
        ),
        case(
            "group-delete-playing-child",
            &auto_group("autoplay"),
            &[(0, "play 0"), (1000, "delete 0.0")],
            10000,
        ),
        case(
            "group-delete-next-child",
            &auto_group("autoplay"),
            &[(0, "play 0"), (1000, "delete 0.1")],
            10000,
        ),
        case(
            "group-ungroup",
            &auto_group("autoplay"),
            &[(0, "play 0"), (1000, "ungroup 0")],
            10000,
        ),
        case(
            "group-child-out",
            &auto_group("autoplay"),
            &[(0, "play 0"), (1000, "outof 0.0")],
            10000,
        ),
        case(
            "group-undo-delete",
            &auto_group("autoplay"),
            &[
                (0, "play 0"),
                (1000, "delete 0"),
                (1500, "undo"),
                (2000, "play 0"),
                (2500, "redo"),
            ],
            10000,
        ),
        case(
            "group-close",
            &auto_group("autoplay"),
            &[(0, "play 0"), (1000, "close")],
            10000,
        ),
        case(
            "group-reload",
            &auto_group("autoplay"),
            &[(0, "play 0"), (1000, "reload")],
            10000,
        ),
        case(
            "looping-group-child-layer",
            &auto_group("autoplay loop"),
            &[(0, "play 0"), (2500, "set 0.0 videolayer 16")],
            14000,
        ),
        case(
            "looping-group-delete-child",
            &auto_group("autoplay loop"),
            &[(0, "play 0"), (2500, "delete 0.2")],
            14000,
        ),
        case(
            "looping-group-loop-off",
            &auto_group("autoplay loop"),
            &[(0, "play 0"), (2500, "set 0 loop false")],
            14000,
        ),
        // Moving a timed row into, out of, or around a group.
        case(
            "timed-into-group",
            &group_then_timed(),
            &[(0, "play 1"), (1000, "into 1")],
            7000,
        ),
        case(
            "timed-out-of-group",
            &group_then_timed(),
            &[(0, "play 0.0"), (1000, "outof 0.0")],
            7000,
        ),
        case(
            "timed-grouped",
            &timed(),
            &[(0, "play 0"), (1000, "group 0")],
            7000,
        ),
        case(
            "timed-grouped-both",
            &timed(),
            &[(0, "play 0"), (200, "play 1"), (1000, "group 0,1")],
            8000,
        ),
        case(
            "timed-ungrouped",
            &group_then_timed(),
            &[(0, "play 0.0"), (1000, "ungroup 0")],
            7000,
        ),
        case(
            "group-of-timed-deleted",
            &group_then_timed(),
            &[(0, "play 0.0"), (100, "play 0.1"), (1000, "delete 0")],
            7000,
        ),
        // Deleting a timed row, and undoing and redoing that.
        case(
            "timed-delete",
            &timed(),
            &[(0, "play 0"), (1000, "delete 0")],
            6000,
        ),
        case(
            "timed-delete-undo",
            &timed(),
            &[(0, "play 0"), (1000, "delete 0"), (1500, "undo")],
            6000,
        ),
        case(
            "timed-delete-undo-redo",
            &timed(),
            &[
                (0, "play 0"),
                (1000, "delete 0"),
                (1500, "undo"),
                (2000, "redo"),
            ],
            6000,
        ),
        case(
            "timed-undo-other-edit",
            &timed(),
            &[(0, "play 0"), (500, "delete 1"), (1000, "undo")],
            6000,
        ),
        case(
            "timed-undo-replay",
            &timed(),
            &[
                (0, "play 0"),
                (500, "delete 0"),
                (1000, "undo"),
                (1200, "play 0"),
            ],
            6000,
        ),
        // Pasting next to it and over it.
        case(
            "timed-paste-after",
            &timed(),
            &[(0, "play 0"), (500, "copy 1"), (1000, "paste 0")],
            8000,
        ),
        case(
            "timed-paste-props",
            &timed(),
            &[(0, "play 0"), (500, "copy 1"), (1000, "pasteprops 0")],
            8000,
        ),
        case(
            "timed-paste-props-then-play",
            &timed(),
            &[
                (0, "play 0"),
                (500, "copy 1"),
                (1000, "pasteprops 0"),
                (1500, "play 0"),
            ],
            9000,
        ),
        case(
            "loop-paste-props",
            &looper(),
            &[
                (0, "autoloop 0"),
                (2000, "copy 0"),
                (2500, "set 0 videolayer 46"),
                (2600, "pasteprops 0"),
            ],
            12000,
        ),
        // Closing the tab and reloading the rundown.
        case(
            "timed-close",
            &timed(),
            &[(0, "play 0"), (1000, "close")],
            6000,
        ),
        case(
            "timed-reload",
            &timed(),
            &[(0, "play 0"), (1000, "reload")],
            6000,
        ),
        case(
            "timed-reload-replay",
            &timed(),
            &[(0, "play 0"), (1000, "reload"), (1500, "play 0")],
            6000,
        ),
        case(
            "timed-edited-reload",
            &timed(),
            &[
                (0, "play 0"),
                (500, "set 0 videolayer 25"),
                (1000, "reload"),
            ],
            6000,
        ),
        case(
            "handover-close",
            &handover(),
            &[(0, "play 0"), (1000, "close")],
            8000,
        ),
        case(
            "handover-reload",
            &handover(),
            &[(0, "play 0"), (1000, "reload")],
            8000,
        ),
        // The cases above that move a row, without the move: what the port
        // sends for them (see KEPT).
        case(
            "timed-into-group-unmoved",
            &group_then_timed(),
            &[(0, "play 1")],
            7000,
        ),
        case(
            "timed-out-of-group-unmoved",
            &group_then_timed(),
            &[(0, "play 0.0")],
            7000,
        ),
        case("timed-grouped-unmoved", &timed(), &[(0, "play 0")], 7000),
        case(
            "timed-grouped-both-unmoved",
            &timed(),
            &[(0, "play 0"), (200, "play 1")],
            8000,
        ),
        case("loop-unmoved", &looper(), &[(0, "autoloop 0")], 12000),
        case(
            "loop-delete-at-undo",
            &looper(),
            &[(0, "autoloop 0"), (3200, "delete 0")],
            12000,
        ),
    ];
    for case in &mut cases {
        case.name = format!("edit-{}", case.name);
    }
    cases
}

/// The cases where the port deliberately does not do what the original
/// does: `(case, what the original sends for a case the port is held to
/// instead, the difference)`.
///
/// - `onair/moved-row-keeps-its-timers`: the original moves a row by
///   building a new widget from a copy of it and deleting the old one
///   (`cloneItem` in Move Into Group, Move Out of Group, Group and
///   Ungroup), so the row's pending Duration STOP and delayed commands die
///   with the old widget, its Auto-Loop countdown starts again, and the new
///   widget of a playing movie sends `CALL <channel>-<layer> LOOP` as its
///   command is filled in. The port moves the row itself: its timers run on
///   and nothing is sent. Held to the same case without the move.
/// - `onair/autoloop-on-open`: Undo and Redo rebuild every row from the
///   snapshot, and the original arms the Auto-Loop of a row read with it on,
///   so a looping row loops on after an undo (with a new count). The port
///   reads rows quietly, as on open: like every other timer of the rundown,
///   the loop ends at the undo. Held to the row deleted at that moment.
/// - `onair/paste-properties-acts-on-changes`: Paste Item Properties (and
///   the Inspector's Loop box on several selected rows) sets the row's
///   command, whose setters signal even when a value stays the same, so a
///   playing movie sends `CALL ... LOOP` and its Auto-Loop countdown starts
///   again. The port reacts to what changed: held to the loop with no paste.
///
/// A case names itself when the move changes what plays in both (ungrouping
/// a group that plays its rows ends its autoplay in both, a movie moved out
/// of one is played again after the group); only the CALLs at the moment of
/// the move are left out of the original's then.
pub(super) const KEPT: &[(&str, &str, &str)] = &[
    (
        "edit-timed-into-group",
        "edit-timed-into-group-unmoved",
        MOVED,
    ),
    (
        "edit-timed-out-of-group",
        "edit-timed-out-of-group-unmoved",
        MOVED,
    ),
    (
        "edit-timed-ungrouped",
        "edit-timed-out-of-group-unmoved",
        MOVED,
    ),
    ("edit-timed-grouped", "edit-timed-grouped-unmoved", MOVED),
    (
        "edit-timed-grouped-both",
        "edit-timed-grouped-both-unmoved",
        MOVED,
    ),
    ("edit-group-child-out", "edit-group-child-out", MOVED),
    ("edit-group-ungroup", "edit-group-ungroup", MOVED),
    ("edit-loop-group", "edit-loop-unmoved", MOVED),
    (
        "edit-loop-undo-delete",
        "edit-loop-delete-at-undo",
        "onair/autoloop-on-open",
    ),
    (
        "edit-loop-paste-props",
        "edit-loop-unmoved",
        "onair/paste-properties-acts-on-changes",
    ),
];

const MOVED: &str = "onair/moved-row-keeps-its-timers";

/// The moments of a case's move steps.
fn moves(case: &Case) -> Vec<u64> {
    case.steps
        .iter()
        .filter(|(_, action, _)| matches!(action.as_str(), "into" | "outof" | "group" | "ungroup"))
        .map(|(at, _, _)| *at)
        .collect()
}

/// What the port is held to for a kept case: the original's AMCP for the
/// case without the move, less the new widgets' CALLs at the move.
pub(super) fn kept_expectation(
    case: &Case,
    twin: &Transcript,
) -> BTreeMap<String, Vec<(u64, String)>> {
    let moves = moves(case);
    twin.amcp
        .iter()
        .map(|(server, sent)| {
            let kept = sent
                .iter()
                .filter(|(at, command)| {
                    !(moves.contains(at)
                        && command.starts_with("CALL ")
                        && command.contains(" LOOP "))
                })
                .cloned()
                .collect();
            (server.clone(), kept)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The Loop CALL, in the orders the window can meet it
// ---------------------------------------------------------------------------

/// A looping clip playing on 1-10 of Studio A, its rundown and player.
fn looping_clip() -> (Run, ItemId) {
    let (mut run, item) = clips(&[movie("Clip", "CLIPS/A_100", 10, "loop ")]);
    let events = run.player.execute(
        &Desk,
        &run.studio,
        0,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(item),
        false,
    );
    run.record(0, events);
    (run, item)
}

/// A rundown of `rows` on a player, nothing played; the first row.
fn clips(rows: &[String]) -> (Run, ItemId) {
    let case = case("loop-call", rows, &[], 6000);
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown.open_xml(&case.xml).unwrap();
    rundown.take_effects();
    let run = Run {
        player: Player::new(rundown),
        studio: Studio {
            settings: Settings {
                delay_type: case.delay_type.clone(),
                duration_unit: case.duration_unit.clone(),
                ..Settings::default()
            },
            down: BTreeMap::new(),
        },
        sent: BTreeMap::new(),
        edit: EditState::default(),
    };
    let item = find_row(run.player.rundown(), "0").unwrap();
    (run, item)
}

fn calls(run: &Run) -> Vec<(String, String)> {
    run.sent
        .iter()
        .flat_map(|(server, sent)| {
            sent.iter()
                .filter(|(_, command)| command.starts_with("CALL "))
                .map(move |(_, command)| (server.clone(), command.clone()))
        })
        .collect()
}

/// A movie OSC message (or a timer) that refreshes the engine's copy of the
/// row between the Loop switch and the next settle must not swallow the
/// CALL (`RundownMovieWidget::loopChanged` sends it from the setter).
#[test]
fn a_loop_switch_followed_by_osc_still_sends_the_call() {
    let (mut run, item) = looping_clip();
    if let Command::Movie(c) = run.player.rundown_mut().tree_mut().command_mut(item) {
        c.set_loop(false);
    }
    let events = run.player.movie_osc(
        &Desk,
        &run.studio,
        500,
        item,
        MovieOscMessage::Name("CLIPS/A_100.mov".into()),
    );
    run.record(500, events);
    let events = run.player.settle(&Desk, &run.studio, 520);
    run.record(520, events);
    assert_eq!(
        calls(&run),
        vec![
            (BACKUP.to_string(), "CALL 1-10 LOOP 0".to_string()),
            (MAIN.to_string(), "CALL 1-10 LOOP 0".to_string()),
        ]
    );
    // Told once.
    let events = run.player.settle(&Desk, &run.studio, 600);
    assert!(events.iter().all(|e| !matches!(e, Event::Send { .. })));
}

/// The CALL goes to the row's server as it is now (`model.getDeviceName()`,
/// which the Inspector's server box changes), not the one it played on.
#[test]
fn a_loop_switch_goes_to_the_row_s_server_as_it_is_now() {
    let (mut run, item) = looping_clip();
    let node = run.player.rundown_mut().tree_mut().node_mut(item);
    node.item.device_name = "Studio B".into();
    if let Command::Movie(c) = &mut node.item.command {
        c.set_loop(false);
    }
    let events = run.player.settle(&Desk, &run.studio, 500);
    run.record(500, events);
    // Studio B is not one of this desk's servers (it has no primary target
    // here); the shadow still hears it. Studio A must not.
    assert_eq!(
        calls(&run),
        vec![(BACKUP.to_string(), "CALL 1-10 LOOP 0".to_string())]
    );
}

/// A row that heard its layer while idle, had its Loop switched then, and is
/// later turned playing by OSC alone (another row put the same clip on that
/// layer) sends nothing: the widget sends `CALL ... LOOP` only from the
/// setter while it plays, and OSC sets `playing` silently.
#[test]
fn a_loop_switched_while_idle_sends_nothing_when_osc_turns_the_row_playing() {
    for looping in [true, false] {
        let flag = if looping { "loop " } else { "" };
        let (mut run, a) = clips(&[
            movie("A", "CLIPS/A_100", 10, flag),
            movie("B", "CLIPS/A_100", 10, flag),
        ]);
        let b = find_row(run.player.rundown(), "1").unwrap();
        let name = || MovieOscMessage::Name("CLIPS/A_100.mov".into());
        // B hears the layer while idle, then its Loop is switched.
        let events = run.player.movie_osc(&Desk, &run.studio, 100, b, name());
        run.record(100, events);
        if let Command::Movie(c) = run.player.rundown_mut().tree_mut().command_mut(b) {
            c.set_loop(!looping);
        }
        let events = run.player.settle(&Desk, &run.studio, 150);
        run.record(150, events);
        // A plays; its clip's OSC reaches both rows.
        let events = run.player.execute(
            &Desk,
            &run.studio,
            200,
            PlayoutType::PlayNow,
            ActionSource::KeyPress,
            Some(a),
            false,
        );
        run.record(200, events);
        for (at, time) in [(400, 0.2), (600, 0.4), (800, 0.6)] {
            for row in [a, b] {
                for message in [
                    MovieOscMessage::FramesPerSecond(25.0),
                    MovieOscMessage::Clip {
                        clip_in: 0.0,
                        length: 4.0,
                    },
                    name(),
                    MovieOscMessage::Time { time, total: 4.0 },
                ] {
                    let events = run.player.movie_osc(&Desk, &run.studio, at, row, message);
                    run.record(at, events);
                }
            }
            let events = run.player.settle(&Desk, &run.studio, at + 10);
            run.record(at + 10, events);
            let events = run.player.poll(&Desk, &run.studio, at + 20);
            run.record(at + 20, events);
        }
        assert_eq!(calls(&run), Vec::new(), "Loop {looping}: {:?}", run.sent);
        // B does play now: a switch made now is sent.
        if let Command::Movie(c) = run.player.rundown_mut().tree_mut().command_mut(b) {
            c.set_loop(looping);
        }
        let events = run.player.settle(&Desk, &run.studio, 900);
        run.record(900, events);
        let call = format!("CALL 1-10 LOOP {}", u8::from(looping));
        assert_eq!(
            calls(&run),
            vec![(BACKUP.to_string(), call.clone()), (MAIN.to_string(), call)],
            "B was not playing: the test does not reach the case"
        );
    }
}
