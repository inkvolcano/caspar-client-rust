//! What `Engine::after_auto_play` writes on each kind of item, and the
//! engine's bookkeeping queries.

use caspar_onair::{AfterAutoPlay, Engine, PlayItem};
use caspar_playout::media::movie::Movie;
use caspar_playout::media::still::Still;
use caspar_playout::media::template::Template;
use caspar_playout::media::PlayState;

fn armed_movie() -> Movie {
    Movie {
        send_auto_play: true,
        has_sent_auto_play: false,
        fire_at_end_of_clip: true,
        ..Movie::default()
    }
}

#[test]
fn after_auto_play_writes_each_kind_of_item_as_its_widget_did() {
    let mut engine: Engine<u32> = Engine::new();
    assert!(!engine.contains(1));
    engine.set_item(1, "main", PlayItem::Movie(armed_movie()));
    engine.set_item(2, "main", PlayItem::Movie(armed_movie()));
    engine.set_item(
        3,
        "main",
        PlayItem::Still(Still {
            send_auto_play: true,
            state: PlayState {
                loaded: true,
                paused: true,
                playing: true,
                ..PlayState::default()
            },
            ..Still::default()
        }),
    );
    engine.set_item(
        4,
        "main",
        PlayItem::Template(Template {
            send_auto_play: true,
            loaded: true,
            ..Template::default()
        }),
    );
    assert!(engine.contains(1) && engine.contains(4));
    assert!(!engine.contains(5));
    assert!(engine.is_idle());

    engine.after_auto_play(1, AfterAutoPlay::MovieStarted);
    let Some(PlayItem::Movie(movie)) = engine.item(1) else {
        panic!()
    };
    assert!(!movie.send_auto_play && movie.has_sent_auto_play && movie.state.playing);
    assert!(movie.fire_at_end_of_clip);

    engine.after_auto_play(2, AfterAutoPlay::MovieEnding);
    let Some(PlayItem::Movie(movie)) = engine.item(2) else {
        panic!()
    };
    assert!(!movie.fire_at_end_of_clip && movie.state.playing);
    assert!(movie.send_auto_play && !movie.has_sent_auto_play);

    engine.after_auto_play(3, AfterAutoPlay::StillStopped);
    let Some(PlayItem::Still(still)) = engine.item(3) else {
        panic!()
    };
    assert!(!still.send_auto_play);
    assert_eq!(still.state, PlayState::default());

    engine.after_auto_play(4, AfterAutoPlay::TemplateStopped);
    let Some(PlayItem::Template(template)) = engine.item(4) else {
        panic!()
    };
    assert!(!template.send_auto_play && !template.loaded);

    // A flag meant for another kind of item writes nothing.
    engine.set_item(5, "main", PlayItem::Movie(armed_movie()));
    engine.after_auto_play(5, AfterAutoPlay::TemplateStopped);
    engine.after_auto_play(5, AfterAutoPlay::Nothing);
    assert_eq!(engine.item(5), Some(&PlayItem::Movie(armed_movie())));
}

#[test]
fn window_events_name_only_their_commands() {
    use caspar_onair::gateway::{sent, WindowEvent};
    use caspar_onair::Event;
    use caspar_rundown_tabs::TabId;
    let events = vec![
        WindowEvent::Tab {
            tab: TabId(1),
            event: Event::Send {
                device: "main".into(),
                command: "PLAY 1-10 \"AMB\"".into(),
            },
        },
        WindowEvent::Tab {
            tab: TabId(2),
            event: Event::Rundown(caspar_rundown::Effect::StructureChanged),
        },
        WindowEvent::Tab {
            tab: TabId(2),
            event: Event::Send {
                device: "backup".into(),
                command: "STOP 1-10".into(),
            },
        },
    ];
    assert_eq!(events[0].sent(), Some(("main", "PLAY 1-10 \"AMB\"")));
    assert_eq!(events[1].sent(), None);
    assert_eq!(
        sent(&events),
        [("main", "PLAY 1-10 \"AMB\""), ("backup", "STOP 1-10")]
    );
}

#[test]
fn a_group_auto_loop_plays_again_only_while_on_and_enabled() {
    use caspar_onair::GroupItem;
    use caspar_playout::Effect;
    let fired = |disabled: bool, auto_loop: bool| {
        GroupItem {
            disabled,
            auto_loop,
            ..GroupItem::default()
        }
        .auto_loop_fired()
    };
    assert_ne!(fired(false, true), [Effect::AutoLoopStop]);
    assert_eq!(fired(true, true), [Effect::AutoLoopStop]);
    assert_eq!(fired(false, false), [Effect::AutoLoopStop]);
    assert_eq!(fired(true, false), [Effect::AutoLoopStop]);
}

#[test]
fn every_loopable_item_names_its_layer_and_a_group_matches_without_device() {
    use caspar_onair::item::LoopTarget;
    use caspar_onair::GroupItem;
    let mut movie = Movie::default();
    (movie.command.channel, movie.command.videolayer) = (2, 11);
    let mut still = Still::default();
    (still.command.channel, still.command.videolayer) = (3, 12);
    let mut template = Template::default();
    (template.command.channel, template.command.videolayer) = (4, 13);
    let group = GroupItem {
        channel: 5,
        videolayer: 14,
        ..GroupItem::default()
    };
    let target = |channel, videolayer, group| {
        Some(LoopTarget {
            channel,
            videolayer,
            group,
        })
    };
    assert_eq!(PlayItem::Movie(movie).loop_target(), target(2, 11, false));
    assert_eq!(PlayItem::Still(still).loop_target(), target(3, 12, false));
    assert_eq!(
        PlayItem::Template(template).loop_target(),
        target(4, 13, false)
    );
    assert_eq!(PlayItem::Group(group).loop_target(), target(5, 14, true));
}
