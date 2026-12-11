//! Behaviour of the control items, branch by branch of each widget's
//! `executeCommand`. The command text itself is checked against the
//! original by `tests/control_golden.rs`.

use super::testing::*;
use super::*;
use crate::effect::Scheduler;
use crate::target::{DeviceTarget, Targets};
use crate::PlayoutType::{self, *};

fn opacity(ton: bool) -> opacity::OpacityItem {
    opacity::OpacityItem {
        base: ItemBase {
            delay: 10,
            duration: 50,
            ..base()
        },
        opacity: 0.5,
        transition_duration: 12,
        tween: "Linear".into(),
        trigger_on_next: ton,
        defer: true,
    }
}

fn schedule(delay: i32, duration: i32, fps: i32) -> String {
    format!(
        "{:?}",
        Effect::SchedulePlayAndStop {
            scheduler: Scheduler::Main,
            delay,
            duration,
            delay_type: "Frames".into(),
            fps,
        }
    )
}

const CANCEL: &str = "Cancel(Main)";

// ------------------------------------------------------------- the engine --

#[test]
fn play_schedules_with_the_channel_rate() {
    let t = targets();
    let out = show(&opacity(false).execute(Play, &ctx(&t)));
    assert_eq!(out, [schedule(10, 50, 25)]);
}

// difference: playout/scheduler-s-frame-rate-parameter-int
// difference: playout/scheduler-s-frame-rate-int-29
#[test]
fn channel_two_rate_is_truncated_to_an_int() {
    let t = targets();
    let mut item = opacity(false);
    item.base.channel = 2;
    assert_eq!(
        show(&item.execute(Update, &ctx(&t))),
        [schedule(10, 50, 29)]
    );
}

#[test]
fn nothing_is_scheduled_past_the_last_channel_or_without_a_device() {
    let t = targets();
    let mut item = opacity(false);
    item.base.channel = 3;
    assert!(item.execute(Play, &ctx(&t)).is_empty());
    let no_device = crate::media::Context {
        channel_fps: None,
        ..ctx(&t)
    };
    assert!(opacity(false).execute(Play, &no_device).is_empty());
}

#[test]
fn a_negative_delay_never_plays() {
    let t = targets();
    let mut item = opacity(false);
    item.base.delay = -1;
    assert!(item.execute(Play, &ctx(&t)).is_empty());
    assert!(item.execute(Load, &ctx(&t)).is_empty());
}

#[test]
fn a_disabled_item_does_nothing() {
    let t = targets();
    let mut item = opacity(false);
    item.base.disabled = true;
    for kind in PlayoutType::ALL {
        assert!(item.execute(kind, &ctx(&t)).is_empty(), "{kind}");
    }
}

#[test]
fn play_now_goes_to_the_server_and_each_connected_shadow() {
    let t = targets();
    assert_eq!(
        show(&opacity(false).execute(PlayNow, &ctx(&t))),
        [
            "main: MIXER 1-10 OPACITY 0.5 12 Linear DEFER",
            "backup: MIXER 1-10 OPACITY 0.5 12 Linear DEFER",
        ]
    );
}

#[test]
fn mark_used_follows_the_play() {
    let t = targets();
    let c = crate::media::Context {
        mark_used_items: true,
        ..ctx(&t)
    };
    let out = show(&opacity(false).execute_play(&c));
    assert_eq!(out.last().unwrap(), "MarkUsed");
    // Stop does not mark.
    assert!(!show(&opacity(false).execute(Stop, &c)).contains(&"MarkUsed".to_string()));
}

#[test]
fn stop_cancels_then_sets_the_neutral_value_without_defer() {
    let t = targets();
    for kind in [Stop, Clear] {
        assert_eq!(
            show(&opacity(false).execute(kind, &ctx(&t))),
            [
                CANCEL,
                "main: MIXER 1-10 OPACITY 1 ",
                "backup: MIXER 1-10 OPACITY 1 "
            ]
        );
    }
}

#[test]
fn clears_cancel_and_clear_the_mixer() {
    let t = targets();
    assert_eq!(
        show(&opacity(false).execute(ClearVideoLayer, &ctx(&t))),
        [CANCEL, "main: MIXER 1-10 CLEAR", "backup: MIXER 1-10 CLEAR"]
    );
    assert_eq!(
        show(&opacity(false).execute(ClearChannel, &ctx(&t))),
        [
            CANCEL,
            "main: CLEAR 1",
            "main: MIXER 1 CLEAR",
            "backup: CLEAR 1",
            "backup: MIXER 1 CLEAR"
        ]
    );
}

#[test]
fn preview_uses_each_servers_own_preview_channel() {
    let t = targets();
    assert_eq!(
        show(&opacity(false).execute(Preview, &ctx(&t))),
        [
            "main: MIXER 2-10 OPACITY 0.5 12 Linear DEFER",
            "backup: MIXER 4-10 OPACITY 0.5 12 Linear DEFER",
        ]
    );
}

#[test]
fn trigger_on_next_moves_play_to_next() {
    let t = targets();
    let ton = opacity(true);
    assert!(ton.execute(Play, &ctx(&t)).is_empty());
    assert_eq!(ton.execute(Next, &ctx(&t)).len(), 2);
    // Update and Load still schedule.
    assert_eq!(show(&ton.execute(Update, &ctx(&t))), [schedule(10, 50, 25)]);
    assert_eq!(show(&ton.execute(Load, &ctx(&t))), [schedule(10, 50, 25)]);
    // Without the box ticked, Next does nothing.
    assert!(opacity(false).execute(Next, &ctx(&t)).is_empty());
}

#[test]
fn unanswered_actions_do_nothing() {
    let t = targets();
    for kind in [PauseResume, Invoke] {
        assert!(opacity(false).execute(kind, &ctx(&t)).is_empty());
    }
}

#[test]
fn timers_run_play_and_stop() {
    let t = targets();
    assert_eq!(opacity(false).execute_play(&ctx(&t)).len(), 2);
    assert_eq!(show(&opacity(false).execute_stop(&ctx(&t)))[0], CANCEL);
}

// difference: playout/primary-device-also-marked-shadow-receives
#[test]
fn a_primary_that_is_also_a_shadow_is_sent_twice() {
    let main = DeviceTarget::new("main", true, 0);
    let t = Targets {
        primary: Some(main.clone()),
        shadows: vec![main],
    };
    assert_eq!(opacity(false).execute(PlayNow, &ctx(&t)).len(), 2);
}

// ----------------------------------------------------- per-item overrides --

fn rotation() -> rotation::RotationItem {
    rotation::RotationItem {
        base: base(),
        rotation: 45.0,
        transition_duration: 0,
        tween: "Linear".into(),
        trigger_on_next: true,
        defer: false,
    }
}

#[test]
fn rotation_answers_next_and_resets_to_zero() {
    let t = targets();
    assert_eq!(
        show(&rotation().execute(Next, &ctx(&t)))[0],
        "main: MIXER 1-10 ROTATION 45 0 Linear "
    );
    assert_eq!(
        show(&rotation().execute(Stop, &ctx(&t)))[1],
        "main: MIXER 1-10 ROTATION 0 "
    );
}

fn volume() -> volume::VolumeItem {
    volume::VolumeItem {
        base: base(),
        volume: 0.25,
        transition_duration: 5,
        tween: "Linear".into(),
        defer: false,
    }
}

#[test]
fn volume_ignores_load_and_preview() {
    let t = targets();
    assert!(volume().execute(Load, &ctx(&t)).is_empty());
    assert!(volume().execute(Preview, &ctx(&t)).is_empty());
    assert_eq!(volume().execute(Update, &ctx(&t)).len(), 1);
}

#[test]
fn blend_mode_stops_to_normal() {
    let t = targets();
    let item = blend_mode::BlendModeItem {
        base: base(),
        blend_mode: "Screen".into(),
    };
    assert_eq!(
        show(&item.execute(PlayNow, &ctx(&t)))[0],
        "main: MIXER 1-10 BLEND Screen"
    );
    assert_eq!(
        show(&item.execute(Stop, &ctx(&t)))[1],
        "main: MIXER 1-10 BLEND Normal"
    );
}

#[test]
fn chroma_stops_to_none() {
    let t = targets();
    let item = chroma::ChromaItem {
        base: base(),
        key: "Green".into(),
        threshold: 0.34,
        spread: 0.44,
        spill: 1.0,
    };
    assert_eq!(
        show(&item.execute(PlayNow, &ctx(&t)))[0],
        "main: MIXER 1-10 CHROMA Green 0.34 0.44 1"
    );
    assert_eq!(
        show(&item.execute(Stop, &ctx(&t)))[1],
        "main: MIXER 1-10 CHROMA None 0 0 0"
    );
}

fn clip() -> clip::ClipItem {
    clip::ClipItem {
        base: ItemBase {
            duration: 250,
            ..base()
        },
        left: 0.1,
        top: 0.2,
        width: 0.5,
        height: 0.6,
        transition_duration: 12,
        tween: "Linear".into(),
        defer: false,
    }
}

// difference: playout/shadows-get-transition-duration-clip-crop
#[test]
fn clip_and_crop_send_shadows_the_transition_duration() {
    let t = targets();
    assert_eq!(
        show(&clip().execute(PlayNow, &ctx(&t))),
        [
            "main: MIXER 1-10 CLIP 0.1 0.2 0.5 0.6 12 Linear ",
            "backup: MIXER 1-10 CLIP 0.1 0.2 0.5 0.6 12 Linear ",
        ]
    );
    assert_eq!(
        show(&clip().execute(Preview, &ctx(&t))),
        [
            "main: MIXER 2-10 CLIP 0.1 0.2 0.5 0.6 12 Linear ",
            "backup: MIXER 4-10 CLIP 0.1 0.2 0.5 0.6 12 Linear ",
        ]
    );
    let crop = crop::CropItem {
        base: clip().base,
        left: 0.0,
        top: 0.0,
        right: 1.0,
        bottom: 0.5,
        transition_duration: 1,
        tween: "Linear".into(),
        defer: true,
    };
    assert_eq!(
        show(&crop.execute(PlayNow, &ctx(&t)))[1],
        "backup: MIXER 1-10 CROP 0 0 1 0.5 1 Linear DEFER"
    );
    assert_eq!(
        show(&crop.execute(Stop, &ctx(&t)))[1],
        "main: MIXER 1-10 CROP 0 0 1 1 "
    );
}

#[test]
fn commit_and_reset_only_cancel_on_stop_and_clears() {
    let t = targets();
    let commit = commit::CommitItem {
        base: ItemBase {
            duration: 40,
            ..base()
        },
    };
    let reset = reset::ResetItem {
        base: commit.base.clone(),
    };
    for kind in [Stop, Clear, ClearVideoLayer, ClearChannel] {
        assert_eq!(show(&commit.execute(kind, &ctx(&t))), [CANCEL], "{kind}");
        assert_eq!(show(&reset.execute(kind, &ctx(&t))), [CANCEL], "{kind}");
    }
    // Neither answers Load; Commit keeps its duration, Reset schedules 0.
    assert!(commit.execute(Load, &ctx(&t)).is_empty());
    assert!(reset.execute(Load, &ctx(&t)).is_empty());
    assert_eq!(show(&commit.execute(Play, &ctx(&t))), [schedule(0, 40, 25)]);
    assert_eq!(show(&reset.execute(Play, &ctx(&t))), [schedule(0, 0, 25)]);
    assert_eq!(
        show(&commit.execute(PlayNow, &ctx(&t))),
        ["main: MIXER 1 COMMIT", "backup: MIXER 1 COMMIT"]
    );
    assert_eq!(
        show(&reset.execute(PlayNow, &ctx(&t))),
        ["main: MIXER 1-10 CLEAR", "backup: MIXER 1-10 CLEAR"]
    );
    assert!(reset.execute(Preview, &ctx(&t)).is_empty());
}

// difference: playout/commit-preview-each-shadow-own-preview-channel
#[test]
fn commit_preview_sends_each_shadow_its_own_preview_channel() {
    let t = targets();
    let commit = commit::CommitItem { base: base() };
    assert_eq!(
        show(&commit.execute(Preview, &ctx(&t))),
        ["main: MIXER 2 COMMIT", "backup: MIXER 4 COMMIT"]
    );
    // A server without a preview channel is skipped, the primary too.
    let t = Targets {
        primary: Some(DeviceTarget::new("main", true, 0)),
        shadows: vec![DeviceTarget::new("backup", true, 4)],
    };
    assert_eq!(
        show(&commit.execute(Preview, &ctx(&t))),
        ["backup: MIXER 4 COMMIT"]
    );
    // With the item's server unknown the shadows still commit.
    let t = Targets {
        primary: None,
        shadows: vec![DeviceTarget::new("backup", true, 4)],
    };
    assert_eq!(
        show(&commit.execute(Preview, &ctx(&t))),
        ["backup: MIXER 4 COMMIT"]
    );
}

fn grid() -> grid::GridItem {
    grid::GridItem {
        base: ItemBase {
            duration: 99,
            ..base()
        },
        grid: 2,
        transition_duration: 10,
        tween: "Linear".into(),
        defer: false,
    }
}

#[test]
fn grid_plays_on_the_channel_and_schedules_no_stop() {
    let t = targets();
    assert_eq!(
        show(&grid().execute(PlayNow, &ctx(&t))),
        [
            "main: MIXER 1 GRID 2 10 Linear ",
            "backup: MIXER 1 GRID 2 10 Linear "
        ]
    );
    assert_eq!(show(&grid().execute(Play, &ctx(&t))), [schedule(0, 0, 25)]);
    assert!(grid().execute_stop(&ctx(&t)).is_empty());
}

// difference: playout/grid-clear-reaches-shadows
#[test]
fn grid_stop_clears_its_layers_on_every_server() {
    let t = targets();
    let mut expected = vec![CANCEL.to_string()];
    for device in ["main", "backup"] {
        for layer in 1..=4 {
            expected.push(format!("{device}: MIXER 1-{layer} CLEAR"));
        }
    }
    for kind in [Stop, Clear, ClearVideoLayer] {
        assert_eq!(show(&grid().execute(kind, &ctx(&t))), expected, "{kind}");
    }
    // Clear Channel is the usual one.
    assert_eq!(show(&grid().execute(ClearChannel, &ctx(&t))).len(), 5);
    // With the item's server offline the connected shadow is still cleared.
    let t = Targets {
        primary: Some(DeviceTarget::new("main", false, 0)),
        shadows: vec![DeviceTarget::new("backup", true, 0)],
    };
    assert_eq!(show(&grid().execute(Stop, &ctx(&t))).len(), 5);
}

#[test]
fn keyer_plays_one_and_stops_zero() {
    let t = targets();
    let item = keyer::KeyerItem {
        base: base(),
        defer: true,
    };
    assert_eq!(
        show(&item.execute(PlayNow, &ctx(&t)))[0],
        "main: MIXER 1-10 KEYER 1 DEFER"
    );
    assert_eq!(
        show(&item.execute(Stop, &ctx(&t)))[1],
        "main: MIXER 1-10 KEYER 0 "
    );
}

#[test]
fn fill_and_perspective_send_mipmap_first() {
    let t = targets();
    let fill = fill::FillItem {
        base: base(),
        position_x: 0.25,
        position_y: 0.0,
        scale_x: 0.5,
        scale_y: 0.5,
        transition_duration: 20,
        tween: "EaseInSine".into(),
        trigger_on_next: false,
        defer: false,
        use_mipmap: true,
    };
    assert_eq!(
        show(&fill.execute(PlayNow, &ctx(&t)))[..2],
        [
            "main: MIXER 1-10 MIPMAP 1",
            "main: MIXER 1-10 FILL 0.25 0 0.5 0.5 20 EaseInSine "
        ]
    );
    assert_eq!(
        show(&fill.execute(Stop, &ctx(&t)))[1..3],
        [
            "main: MIXER 1-10 MIPMAP 0",
            "main: MIXER 1-10 FILL 0 0 1 1 "
        ]
    );
    let perspective = perspective::PerspectiveItem {
        base: base(),
        upper_left_x: 0.0,
        upper_left_y: 0.0,
        upper_right_x: 1.0,
        upper_right_y: 0.0,
        lower_right_x: 1.0,
        lower_right_y: 1.0,
        lower_left_x: 0.0,
        lower_left_y: 1.0,
        transition_duration: 0,
        tween: "Linear".into(),
        trigger_on_next: false,
        defer: false,
        use_mipmap: false,
    };
    assert_eq!(
        show(&perspective.execute(Stop, &ctx(&t)))[1..3],
        [
            "main: MIXER 1-10 MIPMAP 0",
            "main: MIXER 1-10 PERSPECTIVE 0 0 1 0 1 1 0 1 "
        ]
    );
}

#[test]
fn which_mixer_items_have_trigger_on_next() {
    let t = targets();
    let base = base();
    let anchor = anchor::AnchorItem {
        base: base.clone(),
        position_x: 0.0,
        position_y: 0.0,
        transition_duration: 0,
        tween: "Linear".into(),
        trigger_on_next: true,
        defer: false,
    };
    assert!(anchor.execute(Play, &ctx(&t)).is_empty());
    assert!(!anchor.execute(Next, &ctx(&t)).is_empty());
    // Brightness has no such box: Next does nothing, Play schedules.
    let brightness = brightness::BrightnessItem {
        base,
        brightness: 1.5,
        transition_duration: 0,
        tween: "Linear".into(),
        defer: false,
    };
    assert!(brightness.execute(Next, &ctx(&t)).is_empty());
    assert_eq!(brightness.execute(Play, &ctx(&t)).len(), 1);
}

// --------------------------------------------------------- control items --

fn ms(delay: i32) -> String {
    format!(
        "{:?}",
        Effect::SchedulePlayAndStop {
            scheduler: Scheduler::Main,
            delay,
            duration: 0,
            delay_type: "Milliseconds".into(),
            fps: 0,
        }
    )
}

// difference: playout/gpi-osc-http-shell-playout-command
#[test]
fn gpi_output_needs_the_gpi_box_only_for_a_delayed_play() {
    let t = targets();
    let item = gpi_output::GpiOutputItem {
        base: ItemBase {
            delay: 300,
            ..base()
        },
        gpo_port: 3,
        trigger_on_next: false,
    };
    assert_eq!(show(&item.execute(Play, &ctx(&t), true)), [ms(300)]);
    assert!(item.execute(Play, &ctx(&t), false).is_empty());
    assert_eq!(
        show(&item.execute(PlayNow, &ctx(&t), false)),
        ["Control(GpoTrigger { port: 3 })"]
    );
    for kind in [Stop, Clear, ClearVideoLayer, ClearChannel] {
        assert_eq!(show(&item.execute(kind, &ctx(&t), true)), [CANCEL]);
    }
    assert!(item.execute(Load, &ctx(&t), true).is_empty());
}

#[test]
fn http_items_need_a_url_to_schedule() {
    let t = targets();
    let mut item = http::HttpItem {
        method: http::Method::Post,
        base: base(),
        url: String::new(),
        http_data: vec![("a".into(), "1".into())],
        trigger_on_next: true,
    };
    assert!(item.execute(Update, &ctx(&t)).is_empty());
    item.url = "http://x/".into();
    assert_eq!(show(&item.execute(Update, &ctx(&t))), [ms(0)]);
    // Trigger on next: Play does nothing, Next sends.
    assert!(item.execute(Play, &ctx(&t)).is_empty());
    assert_eq!(
        item.execute(Next, &ctx(&t)),
        [Effect::Control(ControlEffect::HttpPost {
            url: "http://x/".into(),
            data: vec![("a".into(), "1".into())]
        })]
    );
}

#[test]
fn osc_values_convert_as_qt_does() {
    use osc_output::{value, OscValue::*};
    assert_eq!(value("Boolean", "true"), Some(Bool(true)));
    assert_eq!(value("Boolean", "True"), Some(Bool(false)));
    assert_eq!(value("Integer", " 42 "), Some(Int(42)));
    assert_eq!(value("Integer", "3.5"), Some(Int(0)));
    assert_eq!(value("Integer", "2147483648"), Some(Int(0)));
    assert_eq!(value("Double", "abc"), Some(Double(0.0)));
    assert_eq!(value("Float", "1e40"), Some(Float(f32::INFINITY)));
    assert_eq!(value("String", "hi"), Some(String("hi".into())));
    assert_eq!(value("Blob", "x"), None);
}

#[test]
fn osc_output_sends_to_the_looked_up_output() {
    let t = targets();
    let item = osc_output::OscOutputItem {
        base: base(),
        output: "Lights".into(),
        path: "/cue".into(),
        message: "7".into(),
        message_type: "Integer".into(),
        use_bundle: true,
        trigger_on_next: false,
    };
    let target = osc_output::OscOutputTarget {
        address: "10.0.0.5".into(),
        port: 8000,
    };
    assert_eq!(
        item.execute(PlayNow, &ctx(&t), &target),
        [Effect::Control(ControlEffect::Osc(osc_output::OscSend {
            address: "10.0.0.5".into(),
            port: 8000,
            path: "/cue".into(),
            value: osc_output::OscValue::Int(7),
            use_bundle: true,
        }))]
    );
    let no_path = osc_output::OscOutputItem {
        path: String::new(),
        ..item
    };
    assert!(no_path.execute(Play, &ctx(&t), &target).is_empty());
}

fn custom() -> custom_command::CustomCommandItem {
    custom_command::CustomCommandItem {
        base: ItemBase {
            delay: 5,
            duration: 7,
            ..base()
        },
        stop_command: "STOP 1-10".into(),
        play_command: "PLAY 1-10 AMB".into(),
        load_command: "LOADBG 1-10 AMB".into(),
        next_command: "CG 1-10 NEXT 1".into(),
        update_command: "CG 1-10 UPDATE 1 x".into(),
        clear_command: "CLEAR 1-10".into(),
        ..Default::default()
    }
}

#[test]
fn custom_command_sends_each_actions_text() {
    let t = targets();
    let c = ctx(&t);
    assert_eq!(show(&custom().execute(Play, &c)), [schedule(5, 7, 25)]);
    assert_eq!(
        show(&custom().execute(Load, &c)),
        ["main: LOADBG 1-10 AMB", "backup: LOADBG 1-10 AMB"]
    );
    assert_eq!(show(&custom().execute(Next, &c))[0], "main: CG 1-10 NEXT 1");
    assert_eq!(
        show(&custom().execute(Stop, &c)),
        [CANCEL, "main: STOP 1-10", "backup: STOP 1-10"]
    );
    assert_eq!(show(&custom().execute(Clear, &c))[1], "main: CLEAR 1-10");
    // An empty command sends nothing, but the clears still cancel.
    assert_eq!(show(&custom().execute(ClearChannel, &c)), [CANCEL]);
    assert!(custom().execute(Invoke, &c).is_empty());
    assert!(custom().execute(PauseResume, &c).is_empty());
}

#[test]
fn custom_command_update_uses_the_update_timer() {
    let t = targets();
    let c = ctx(&t);
    assert_eq!(
        custom().execute(Update, &c),
        [Effect::ScheduleUpdate {
            delay: 5,
            delay_type: "Frames".into(),
            fps: 25
        }]
    );
    assert_eq!(
        show(&custom().execute_update(&c))[0],
        "main: CG 1-10 UPDATE 1 x"
    );
}

#[test]
fn custom_command_with_trigger_on_next() {
    let t = targets();
    let c = ctx(&t);
    let item = custom_command::CustomCommandItem {
        trigger_on_next: true,
        ..custom()
    };
    assert!(item.execute(Play, &c).is_empty());
    // Next plays rather than sending the next command.
    assert_eq!(show(&item.execute(Next, &c))[0], "main: PLAY 1-10 AMB");
}

#[test]
fn playout_command_presses_the_rundowns_keys() {
    use playout_command::*;
    let t = targets();
    let item = |text: &str| PlayoutCommandItem {
        base: ItemBase {
            delay: 40,
            ..base()
        },
        playout_command: text.into(),
    };
    assert_eq!(show(&item("Play").execute(Play)), [ms(40)]);
    assert_eq!(show(&item("Play").execute(PlayNow)), [ms(0)]);
    assert!(item("Play").execute(Stop).is_empty());
    let key = |f, shift| {
        vec![Effect::Control(ControlEffect::ExecutePlayoutCommand(
            PlayoutKey {
                key: FunctionKey(f),
                shift,
            },
        ))]
    };
    assert_eq!(item("Stop").execute_play(&ctx(&t)), key(1, false));
    assert_eq!(item("Play Now").execute_play(&ctx(&t)), key(2, true));
    assert_eq!(item("Pause / Resume").execute_play(&ctx(&t)), key(4, false));
    assert_eq!(item("Clear").execute_play(&ctx(&t)), key(10, false));
    assert_eq!(item("Clear Channel").execute_play(&ctx(&t)), key(12, false));
    assert_eq!(
        item("Go to Bottom").execute_play(&ctx(&t)),
        [Effect::Control(ControlEffect::RundownGoTo { bottom: true })]
    );
    assert!(item("play").execute_play(&ctx(&t)).is_empty());
}

#[test]
fn stop_auto_loops_fires_at_once() {
    let t = targets();
    let item = stop_auto_loops::StopAutoLoopsItem {
        base: ItemBase {
            delay: 1000,
            ..base()
        },
    };
    for kind in [Play, PlayNow, Update, Next] {
        assert_eq!(
            item.execute(kind, &ctx(&t)),
            [Effect::Control(ControlEffect::StopAllAutoLoops)]
        );
    }
    assert!(item.execute(Stop, &ctx(&t)).is_empty());
}

#[test]
fn separators_and_gateways_take_no_part() {
    let sep = separator::SeparatorItem { base: base() };
    assert!(!sep.execute());
    let gw = gateway::GatewayItem {
        kind: gateway::GatewayKind::Focus,
        base: ItemBase {
            disabled: true,
            ..base()
        },
    };
    assert!(gw.execute());
}

// ------------------------------------------------------------------ shell --

fn shell(line: &str) -> shell_command::ShellCommandItem {
    shell_command::ShellCommandItem {
        base: base(),
        command_line: line.into(),
        working_directory: "  ".into(),
        wait_for_finish: false,
        timeout: 5,
        trigger_on_next: false,
    }
}

#[test]
fn shell_refuses_when_turned_off() {
    let t = targets();
    assert_eq!(
        shell("  echo hi ").execute(PlayNow, &ctx(&t), false, false),
        [
            Effect::Control(ControlEffect::Statusbar(
                "Shell commands are turned off \u{2014} refused \"echo hi\"".into()
            )),
            Effect::Control(ControlEffect::LogResponse {
                kind: "SHELL".into(),
                request: "echo hi".into(),
                code: 0,
                text: shell_command::REFUSED_LOG.into(),
            }),
        ]
    );
}

#[test]
fn shell_runs_the_split_command() {
    let t = targets();
    let out = shell(r#"  "/opt/my tools/go" -x "a b"  "#).execute(PlayNow, &ctx(&t), true, false);
    assert_eq!(
        out,
        [Effect::Control(ControlEffect::ShellRun(
            shell_command::ShellRun {
                command_line: r#""/opt/my tools/go" -x "a b""#.into(),
                program: "/opt/my tools/go".into(),
                arguments: vec!["-x".into(), "a b".into()],
                working_directory: None,
                wait_seconds: None,
            }
        ))]
    );
    // A blank line never schedules or runs.
    assert!(shell("   ").execute(Play, &ctx(&t), true, false).is_empty());
    assert!(shell("   ")
        .execute(PlayNow, &ctx(&t), true, false)
        .is_empty());
}

#[test]
fn shell_stop_kills_a_running_program() {
    let t = targets();
    assert_eq!(
        shell(" sleep 9").execute(Stop, &ctx(&t), true, true),
        [
            Effect::Cancel(Scheduler::Main),
            Effect::Control(ControlEffect::ShellKill),
            Effect::Control(ControlEffect::Statusbar(
                "Shell: killed \" sleep 9\"".into()
            )),
        ]
    );
    assert_eq!(
        shell("sleep 9").execute(Stop, &ctx(&t), true, false),
        [Effect::Cancel(Scheduler::Main)]
    );
}

/// `src/Tests/ShellCommandTest.cpp`'s two checks on `QProcess::splitCommand`,
/// which the shell command widget hands its stored line to.
mod shell_command_test {
    use super::super::shell_command::split_command;

    #[test]
    fn quoted_paths_split_the_way_a_terminal_would_split_them() {
        // The widget runs the first token as the program. If that ever stopped
        // honouring quotes, every path with a space in it would silently become
        // the wrong program name, so the assumption is pinned here rather than
        // trusted.
        let parts = split_command("\"C:/Program Files/kit/router.exe\" --take 3");

        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], "C:/Program Files/kit/router.exe");
        assert_eq!(parts[1], "--take");
        assert_eq!(parts[2], "3");
    }

    #[test]
    fn an_empty_command_line_yields_no_program() {
        // executePlay() returns early on an empty line; this is the reason it
        // has to, because there would be no program to name.
        assert!(split_command("").is_empty());
        assert!(split_command("   ").is_empty());
    }
}

#[cfg(unix)]
mod process {
    use super::super::shell_command::*;
    use super::super::{ControlEffect, Effect};

    fn run_line(line: &str, wait: Option<i32>) -> Vec<Effect> {
        let mut parts = split_command(line);
        let program = parts.remove(0);
        let r = ShellRun {
            command_line: line.into(),
            program,
            arguments: parts,
            working_directory: None,
            wait_seconds: wait,
        };
        run(&r).0
    }

    fn texts(effects: &[Effect]) -> Vec<String> {
        effects
            .iter()
            .map(|e| match e {
                Effect::Control(ControlEffect::LogResponse { code, text, .. }) => {
                    format!("log {code} {text}")
                }
                Effect::Control(ControlEffect::Statusbar(s)) => format!("status {s}"),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_waited_program_reports_merged_output_and_exit_code() {
        let out = run_line(r#"sh -c "echo out; echo err >&2; exit 3""#, Some(10));
        assert_eq!(
            texts(&out),
            [
                "log 3 out\nerr",
                r#"status Shell: "sh -c "echo out; echo err >&2; exit 3"" exited 3"#
            ]
        );
    }

    #[test]
    fn a_missing_program_cannot_start() {
        let out = run_line("definitely-not-a-program-xyz", Some(1));
        assert_eq!(
            texts(&out),
            [
                "log -1 Could not start: execvp: No such file or directory",
                "status Shell: Could not start: execvp: No such file or directory",
                // waitForFinished fails at once on a process that never ran.
                r#"status Shell: "definitely-not-a-program-xyz" timed out after 1s and was killed"#
            ]
        );
    }

    #[test]
    fn a_program_past_its_timeout_is_killed() {
        let out = run_line("sleep 30", Some(0));
        assert_eq!(
            texts(&out),
            [
                "log 9 The program was killed or crashed.",
                r#"status Shell: "sleep 30" exited 9"#,
                r#"status Shell: "sleep 30" timed out after 0s and was killed"#
            ]
        );
    }
}

// difference: playout/commit-preview-each-shadow-own-preview-channel
// difference: playout/grid-clear-reaches-shadows
#[test]
fn an_unknown_item_server_still_reaches_the_shadows() {
    let t = Targets {
        primary: None,
        shadows: vec![DeviceTarget::new("backup", true, 4)],
    };
    let commit = commit::CommitItem { base: base() };
    assert_eq!(
        show(&commit.execute(Preview, &ctx(&t))),
        ["backup: MIXER 4 COMMIT"]
    );
    for kind in [Stop, Clear, ClearVideoLayer] {
        assert_eq!(show(&grid().execute(kind, &ctx(&t))).len(), 5, "{kind}");
    }
}

// difference: playout/channel-below-1
// difference: playout/channel-below-1-treated-like-channel
#[test]
fn a_channel_below_one_schedules_nothing() {
    let t = targets();
    for channel in [0, -1] {
        let mut item = opacity(false);
        item.base.channel = channel;
        for kind in [Play, Update, Load] {
            assert!(item.execute(kind, &ctx(&t)).is_empty(), "{channel} {kind}");
        }
    }
}
