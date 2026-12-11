//! Ported from `src/Tests/EventManagerTest.cpp`, then the parts of
//! `EventManager` that suite does not reach.
//!
//! The original tests share one global `EventManager` and reset it first;
//! each test here has its own. A `QSignalSpy` is a subscription.

use std::collections::BTreeSet;
use std::sync::Arc;

use caspar_core::event_manager::{EventManager, NEW_ITEM_LABELS};
use caspar_core::events::*;
use caspar_core::interfaces::{
    rundown, Command, CommandRef, LibraryModel, LibraryModelRef, PlayoutType,
};

#[test]
fn preview_mode_toggle() {
    let em = EventManager::new();
    em.set_preview_mode(false);
    assert!(!em.preview_mode());

    let mut spy = em.subscribe();
    em.set_preview_mode(true);
    assert!(em.preview_mode());
    assert_eq!(
        spy.drain(),
        vec![Event::PreviewModeChanged { active: true }]
    );
}

#[test]
fn preview_mode_no_signal_on_same_value() {
    let em = EventManager::new();
    em.set_preview_mode(false);

    let mut spy = em.subscribe();
    em.set_preview_mode(false);
    assert_eq!(spy.len(), 0);
    assert!(spy.try_recv().is_none());
}

#[test]
fn autostep_mode_toggle() {
    let em = EventManager::new();
    em.set_autostep_mode(false);

    let mut spy = em.subscribe();
    em.set_autostep_mode(true);
    assert!(em.autostep_mode());
    assert_eq!(spy.len(), 1);
    assert_eq!(
        spy.try_recv(),
        Some(Event::AutostepModeChanged { active: true })
    );
}

#[test]
fn big_bold_mode_toggle() {
    let em = EventManager::new();
    em.set_big_bold_mode(false);

    let mut spy = em.subscribe();
    em.set_big_bold_mode(true);
    assert!(em.big_bold_mode());
    assert_eq!(spy.len(), 1);
    assert_eq!(
        spy.try_recv(),
        Some(Event::BigBoldModeChanged { active: true })
    );
}

#[test]
fn undo_limit_changed_signal() {
    let em = EventManager::new();

    let mut spy = em.subscribe();
    em.fire(Event::UndoLimitChanged { limit: 25 });
    assert_eq!(spy.len(), 1);
    assert_eq!(spy.try_recv(), Some(Event::UndoLimitChanged { limit: 25 }));
}

#[test]
fn gateway_label_provider() {
    let em = EventManager::new();

    em.set_gateway_exit_label_provider(Some(Arc::new(|gateway_id: &str| {
        if gateway_id == "gw1" {
            vec!["Exit A".to_string(), "Exit B".to_string()]
        } else {
            Vec::new()
        }
    })));

    assert_eq!(em.gateway_exit_labels("gw1"), vec!["Exit A", "Exit B"]);
    assert_eq!(em.gateway_exit_labels("unknown"), Vec::<String>::new());
}

#[test]
fn null_gateway_provider_returns_empty() {
    let em = EventManager::new();
    em.set_gateway_exit_label_provider(None);
    assert_eq!(em.gateway_exit_labels("anything"), Vec::<String>::new());
}

// ---------------------------------------------------------------------------
// Not in the original suite.
// ---------------------------------------------------------------------------

#[test]
fn a_provider_can_be_taken_away_again() {
    let em = EventManager::new();
    em.set_gateway_exit_label_provider(Some(Arc::new(|_: &str| vec!["Exit".to_string()])));
    assert_eq!(em.gateway_exit_labels("gw"), vec!["Exit"]);
    em.set_gateway_exit_label_provider(None);
    assert!(em.gateway_exit_labels("gw").is_empty());
}

#[test]
fn gateway_entrance_provider() {
    let em = EventManager::new();
    assert!(em.gateway_entrances(rundown::AUTOPLAYGATEWAY).is_empty());

    em.set_gateway_entrance_provider(Some(Arc::new(|kind: &str| {
        if kind == rundown::AUTOPLAYGATEWAY {
            vec![("id-1".to_string(), "Opener".to_string())]
        } else {
            Vec::new()
        }
    })));

    assert_eq!(
        em.gateway_entrances(rundown::AUTOPLAYGATEWAY),
        vec![("id-1".to_string(), "Opener".to_string())]
    );
    assert!(em.gateway_entrances(rundown::COMMANDGATEWAY).is_empty());

    em.set_gateway_entrance_provider(None);
    assert!(em.gateway_entrances(rundown::AUTOPLAYGATEWAY).is_empty());
}

#[test]
fn a_provider_may_ask_the_manager_something() {
    let em = Arc::new(EventManager::new());
    let inner = Arc::downgrade(&em);
    em.set_gateway_exit_label_provider(Some(Arc::new(move |_: &str| {
        let em = inner.upgrade().unwrap();
        vec![format!("preview={}", em.preview_mode())]
    })));
    assert_eq!(em.gateway_exit_labels("gw"), vec!["preview=false"]);
}

#[test]
fn every_mode_setter_is_silent_when_nothing_changes() {
    let em = EventManager::new();
    let mut spy = em.subscribe();

    em.set_preview_mode(false);
    em.set_preview_modifier_held(false);
    em.set_autostep_mode(false);
    em.set_big_bold_mode(false);
    assert!(spy.is_empty());

    em.set_preview_mode(true);
    em.set_preview_mode(true);
    em.set_preview_modifier_held(true);
    em.set_preview_modifier_held(true);
    em.set_autostep_mode(true);
    em.set_autostep_mode(true);
    em.set_big_bold_mode(true);
    em.set_big_bold_mode(true);
    em.set_preview_modifier_held(false);
    em.set_big_bold_mode(false);
    em.set_autostep_mode(false);
    em.set_preview_mode(false);

    assert_eq!(
        spy.drain(),
        vec![
            Event::PreviewModeChanged { active: true },
            Event::PreviewModifierHeld { held: true },
            Event::AutostepModeChanged { active: true },
            Event::BigBoldModeChanged { active: true },
            Event::PreviewModifierHeld { held: false },
            Event::BigBoldModeChanged { active: false },
            Event::AutostepModeChanged { active: false },
            Event::PreviewModeChanged { active: false },
        ]
    );
    assert!(!em.preview_mode());
    assert!(!em.autostep_mode());
    assert!(!em.big_bold_mode());
}

#[test]
fn the_inspector_target_moves_on_for_the_three_events_that_retarget_it() {
    let em = EventManager::new();
    assert_eq!(em.inspector_target_generation(), 0);

    em.fire(RundownItemSelectedEvent::new(None, None));
    assert_eq!(em.inspector_target_generation(), 1);

    em.fire(LibraryItemSelectedEvent::new(None, None));
    assert_eq!(em.inspector_target_generation(), 2);

    em.fire(EmptyRundownEvent);
    assert_eq!(em.inspector_target_generation(), 3);

    // Nothing else does.
    em.fire(StatusbarEvent::new("hello"));
    em.fire(CurrentItemChangedEvent::new(Some(ItemId(1)), None));
    em.fire(LabelChangedEvent::new("label"));
    em.fire(Event::RundownStructureChanged);
    assert_eq!(em.inspector_target_generation(), 3);
}

#[test]
fn the_inspector_target_has_moved_by_the_time_the_event_is_heard() {
    let em = EventManager::new();
    let mut spy = em.subscribe();
    em.fire(EmptyRundownEvent);
    assert!(spy.try_recv().is_some());
    assert_eq!(em.inspector_target_generation(), 1);
}

// difference: core/signals-queued-not-called
#[test]
fn events_are_heard_in_the_order_they_were_fired() {
    let em = EventManager::new();
    let mut spy = em.subscribe();

    em.fire(Event::ClearDelayedCommands);
    em.fire(Event::RundownGoTo { bottom: true });
    em.fire(DurationChangedEvent::new(1500));
    em.fire(Event::MuteAudio { mute: true });
    em.fire(Event::ChannelCleared {
        device_name: "Server".to_string(),
        channel: 1,
        videolayer: -1,
    });
    em.fire(Event::RundownItemStopped {
        item: Some(ItemId(7)),
        channel: 2,
        whole_channel: true,
    });

    let names: Vec<&str> = spy.drain().iter().map(Event::name).collect();
    assert_eq!(
        names,
        vec![
            "clearDelayedCommands",
            "rundownGoTo",
            "durationChanged",
            "muteAudio",
            "channelCleared",
            "rundownItemStopped",
        ]
    );
}

#[test]
fn a_filtered_subscription_hears_only_its_signals() {
    let em = EventManager::new();
    let mut statusbar = em.subscribe_where(|event| matches!(event, Event::Statusbar(_)));

    em.fire(PlaybackProgressEvent::new(
        1, 10, "clip", "MOVIE", 1.0, 10.0, 1.0, 10.0, 25.0, false, false,
    ));
    em.fire(StatusbarEvent::new("Refreshing library..."));
    em.fire(Event::RebuildLayout);

    assert_eq!(
        statusbar.drain(),
        vec![Event::Statusbar(StatusbarEvent::new(
            "Refreshing library..."
        ))]
    );
}

#[test]
fn there_is_a_variant_for_every_signal_of_the_original() {
    let golden: BTreeSet<&str> = include_str!("golden/signals.golden").lines().collect();
    let ported: BTreeSet<&str> = Event::NAMES.iter().copied().collect();
    assert_eq!(golden.len(), 89);
    assert_eq!(
        Event::NAMES.len(),
        ported.len(),
        "a signal name is used twice"
    );
    assert_eq!(ported, golden);
}

#[test]
fn a_new_item_of_each_type_has_the_label_the_original_gives_it() {
    let golden: Vec<(&str, &str)> = include_str!("golden/new_item_labels.golden")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split_once('\t').expect("type<TAB>label"))
        .collect();
    assert_eq!(golden.len(), 44);
    assert_eq!(NEW_ITEM_LABELS, golden.as_slice());

    let em = EventManager::new();
    let mut spy = em.subscribe();
    for (kind, label) in &golden {
        em.fire_add_rundown_item_of_type(kind);
        let Some(Event::AddRundownItem(event)) = spy.try_recv() else {
            panic!("nothing added for {kind}");
        };
        assert_eq!(
            event.model,
            LibraryModel {
                id: 0,
                label: label.to_string(),
                name: String::new(),
                device_name: String::new(),
                r#type: kind.to_string(),
                thumbnail_id: 0,
                timecode: String::new(),
                timecode_null: false,
                size: -1,
                timestamp: None,
            }
        );
    }
    assert!(spy.is_empty());
}

// difference: core/rundown-item-type-focusgateway-cannot-added
#[test]
fn every_item_type_but_the_focus_gateway_can_be_added_by_type() {
    let all: BTreeSet<&str> = include_str!("golden/rundown_types.golden")
        .lines()
        .map(|line| {
            let (name, value) = line.split_once('\t').unwrap();
            assert_eq!(name, value);
            value
        })
        .collect();
    assert_eq!(all.len(), 45);

    let addable: BTreeSet<&str> = NEW_ITEM_LABELS.iter().map(|(kind, _)| *kind).collect();
    let missing: Vec<&str> = all.difference(&addable).copied().collect();
    assert_eq!(missing, vec![rundown::FOCUSGATEWAY]);
    assert!(addable.is_subset(&all));
}

#[test]
fn an_unknown_type_adds_nothing() {
    let em = EventManager::new();
    let spy = em.subscribe();
    em.fire_add_rundown_item_of_type(rundown::FOCUSGATEWAY);
    em.fire_add_rundown_item_of_type("NOSUCHTYPE");
    em.fire_add_rundown_item_of_type("");
    em.fire_add_rundown_item_of_type("movie");
    assert!(spy.is_empty());
}

#[test]
fn a_library_item_is_added_as_it_is() {
    let em = EventManager::new();
    let mut spy = em.subscribe();
    let model = LibraryModel::new(12, "AMB", "AMB", "Server", "MOVIE", 3, "00:00:10:00")
        .with_details(1024, Some("20260101120000".to_string()));
    em.fire_add_rundown_item(&model);
    assert_eq!(
        spy.try_recv(),
        Some(Event::AddRundownItem(AddRundownItemEvent::new(model)))
    );
}

#[test]
fn event_constructors_default_what_the_originals_default() {
    let status = StatusbarEvent::new("message");
    assert_eq!((status.timeout, status.is_error), (3000, false));
    let status = StatusbarEvent::new("failed").with_timeout(0).error(true);
    assert_eq!((status.timeout, status.is_error), (0, true));

    assert_eq!(MediaChangedEvent::default().device_id, 0);
    assert_eq!(DataChangedEvent::default().device_id, 0);
    assert_eq!(TemplateChangedEvent::default().device_id, 0);
    assert_eq!(PresetChangedEvent::default().preset_id, 0);
    assert_eq!(RefreshLibraryEvent::default().delay, 0);
    assert_eq!(OpenRundownEvent::default().path, "");
    assert_eq!(OpenRundownFromUrlEvent::default().path, "");
    assert_eq!(ReloadRundownEvent::default().path, "");
    assert!(!PasteItemPropertiesEvent::default().no_data);

    let execute = ExecuteRundownItemEvent::new(PlayoutType::Play, Some(ItemId(4)));
    assert_eq!(execute.address, "");
    assert_eq!(
        execute.with_address("/control/play").address,
        "/control/play"
    );

    let selected = RundownItemSelectedEvent::new(None, None);
    assert_eq!((selected.source, selected.parent), (None, None));
    assert!(selected.all_commands.is_empty());
}

#[test]
fn a_playout_command_from_a_key_carries_no_playout_type() {
    // Qt::Key_F2 is 0x01000031; Qt::ShiftModifier is 0x02000000.
    let event = ExecutePlayoutCommandEvent::from_key(QEVENT_KEY_PRESS, 0x0100_0031, 0x0200_0000);
    assert_eq!(event.event_type, 6);
    assert_eq!(event.key, 0x0100_0031);
    assert_eq!(event.modifiers, 0x0200_0000);
    assert_eq!(event.playout_type, PlayoutType::Stop);
    assert!(!event.has_playout_type);
}

#[test]
fn a_playout_command_by_name_is_a_key_press_of_no_key() {
    let event = ExecutePlayoutCommandEvent::from_playout_type(PlayoutType::PlayNow);
    assert_eq!(event.event_type, QEVENT_KEY_PRESS);
    assert_eq!(event.key, 0);
    assert_eq!(event.modifiers, QT_NO_MODIFIER);
    assert_eq!(event.playout_type, PlayoutType::PlayNow);
    assert!(event.has_playout_type);
}

#[test]
fn playout_types_keep_the_original_numbers() {
    // QEvent::User is 1000.
    let expected = [
        (PlayoutType::Stop, 1110),
        (PlayoutType::Play, 1120),
        (PlayoutType::PlayNow, 1130),
        (PlayoutType::PauseResume, 1140),
        (PlayoutType::Load, 1150),
        (PlayoutType::Next, 1160),
        (PlayoutType::Update, 1170),
        (PlayoutType::Invoke, 1180),
        (PlayoutType::Preview, 1190),
        (PlayoutType::Clear, 1200),
        (PlayoutType::ClearVideoLayer, 1210),
        (PlayoutType::ClearChannel, 1220),
    ];
    for (playout_type, number) in expected {
        assert_eq!(playout_type as i32, number);
    }
}

#[test]
fn a_selection_carries_the_same_command_and_model_not_copies() {
    fn movie(name: &str) -> Command {
        let mut command = Command::for_item_type("MOVIE").expect("a movie item");
        command.set_media_name(name);
        command
    }

    let em = EventManager::new();
    let mut spy = em.subscribe();

    let command = CommandRef::new(movie("AMB"));
    let model = LibraryModelRef::new(LibraryModel::new(1, "AMB", "AMB", "Server", "MOVIE", 0, ""));
    em.fire(
        RundownItemSelectedEvent::new(Some(command.clone()), Some(model.clone()))
            .with_source(Some(WidgetId(10)), Some(WidgetId(11)))
            .with_all_commands(vec![command.clone()]),
    );

    let Some(Event::RundownItemSelected(heard)) = spy.try_recv() else {
        panic!("no selection heard");
    };
    assert_eq!(heard.command, Some(command.clone()));
    assert_eq!(heard.source, Some(WidgetId(10)));
    assert_eq!(heard.parent, Some(WidgetId(11)));
    assert_eq!(heard.all_commands, vec![command.clone()]);
    let Command::Movie(heard_movie) = heard.command.as_ref().unwrap().get() else {
        panic!("not the movie command");
    };
    assert_eq!(heard_movie.video_name(), "AMB");

    // What a listener writes through the event's command, the sender sees.
    heard
        .command
        .as_ref()
        .unwrap()
        .update(|command| command.set_media_name("OPENER"));
    let Command::Movie(sent_movie) = command.get() else {
        panic!("not the movie command");
    };
    assert_eq!(sent_movie.video_name(), "OPENER");

    // What the Inspector writes through the event's model, the sender sees.
    heard
        .model
        .as_ref()
        .unwrap()
        .update(|model| model.label = "Opener".to_string());
    assert_eq!(model.get().label, "Opener");

    // Another command of the same content is another command.
    assert_ne!(heard.command, Some(CommandRef::new(movie("AMB"))));
}

#[test]
fn initialize_and_uninitialize_do_nothing() {
    let em = EventManager::new();
    let mut spy = em.subscribe();
    em.initialize();
    em.uninitialize();
    assert!(spy.try_recv().is_none());
    assert_eq!(em.bus().subscriber_count(), 1);
}
