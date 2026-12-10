//! A GPI pulse reaches every open rundown (`RundownTreeWidget` connects each
//! tab to `gpiTriggered` itself), runs the action bound to that input, and
//! only items with "Allow GPI" act on it.

use caspar_core::gpi_runtime::GpiEvent;
use caspar_core::interfaces::{GpiPortModel, PlayoutType};
use caspar_core::{GpiBindings, GpiCommand, GpiOutputFields, GpiRuntime, GpiUpdate};
use caspar_rundown::basic::make;
use caspar_rundown::playout_engine::Host;
use caspar_rundown::{BasicCommand, Effect, ItemData, Rundown, TriggerBanks};
use caspar_ui::gpi::ShellGpi;
use tokio::sync::mpsc;

struct NoHost;

impl Host for NoHost {
    fn preview_channel(&self, _: &str) -> i32 {
        0
    }
    fn is_channel_locked(&self, _: &str, _: i32) -> bool {
        false
    }
    fn in_library(&self, _: &str, _: &str) -> bool {
        true
    }
    fn is_caspar_device(&self, _: &str) -> bool {
        true
    }
    fn show_last_action(&self) -> bool {
        false
    }
    fn active_indicator_per_channel(&self) -> bool {
        false
    }
    fn autostep_mode(&self) -> bool {
        false
    }
    fn time_of_day_ms(&self) -> u32 {
        0
    }
}

fn rundown(allow_gpi: bool) -> Rundown<BasicCommand> {
    let mut rundown = Rundown::new(TriggerBanks::new());
    let mut movie = make::movie("clip");
    movie.command.allow_gpi = allow_gpi;
    rundown
        .tree_mut()
        .insert_data(None, 0, &ItemData::leaf(movie), 2);
    let first = rundown.tree().top_level()[0];
    rundown.set_current(Some(first));
    rundown.take_effects();
    rundown
}

fn executed(rundown: &mut Rundown<BasicCommand>) -> Vec<caspar_rundown::PlayoutType> {
    rundown
        .take_effects()
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Execute { playout, .. } => Some(playout),
            _ => None,
        })
        .collect()
}

struct Fake {
    gpi: ShellGpi,
    events: mpsc::UnboundedSender<GpiEvent>,
    commands: mpsc::UnboundedReceiver<GpiCommand>,
}

fn fake() -> Fake {
    let (command_tx, command_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    let bindings = GpiBindings::from_ports(&[
        GpiPortModel::new(0, true, PlayoutType::Play),
        GpiPortModel::new(1, true, PlayoutType::Stop),
    ]);
    Fake {
        gpi: ShellGpi::new(GpiRuntime::new(command_tx, event_rx, bindings)),
        events: event_tx,
        commands: command_rx,
    }
}

#[test]
fn a_pulse_runs_its_binding_in_every_open_rundown() {
    let mut f = fake();
    let mut primary = rundown(true);
    let mut secondary = rundown(true);
    let mut not_allowed = rundown(false);

    f.events.send(GpiEvent::GpiTriggered(0)).unwrap();
    let updates = f.gpi.frame(
        [&mut primary, &mut secondary, &mut not_allowed],
        &NoHost,
        false,
    );
    assert_eq!(
        updates,
        [GpiUpdate::Pulse {
            port: 0,
            playout: PlayoutType::Play
        }]
    );
    assert_eq!(executed(&mut primary), [caspar_rundown::PlayoutType::Play]);
    assert_eq!(
        executed(&mut secondary),
        [caspar_rundown::PlayoutType::Play]
    );
    assert!(executed(&mut not_allowed).is_empty());
}

#[test]
fn settings_rebind_an_input() {
    let mut f = fake();
    let mut r = rundown(true);
    f.gpi.binding_changed(0, PlayoutType::Stop);
    f.events.send(GpiEvent::GpiTriggered(0)).unwrap();
    f.gpi.frame([&mut r], &NoHost, false);
    assert_eq!(executed(&mut r), [caspar_rundown::PlayoutType::Stop]);
}

#[test]
fn connection_changes_are_reported_and_run_nothing() {
    let mut f = fake();
    let mut r = rundown(true);
    f.events
        .send(GpiEvent::ConnectionStateChanged(true))
        .unwrap();
    assert_eq!(
        f.gpi.frame([&mut r], &NoHost, false),
        [GpiUpdate::ConnectionStateChanged(true)]
    );
    assert!(f.gpi.is_connected());
    assert!(executed(&mut r).is_empty());
}

#[test]
fn a_gpi_output_item_sends_a_trigger_to_the_box() {
    let mut f = fake();
    let r = rundown(true);
    let key = (r.id(), r.tree().top_level()[0]);
    let fields = GpiOutputFields {
        gpo_port: 4,
        trigger_on_next: false,
        delay: 0,
        disabled: false,
    };
    assert!(f.gpi.execute_output(
        key,
        &fields,
        caspar_rundown::PlayoutType::PlayNow,
        "Milliseconds",
        0
    ));
    assert_eq!(f.commands.try_recv(), Ok(GpiCommand::Trigger { gpo: 4 }));

    // Settings calls go the same way.
    f.gpi.handle().setup_gpo_port(4, 60, false);
    assert_eq!(
        f.commands.try_recv(),
        Ok(GpiCommand::SetupGpoPort {
            gpo: 4,
            pulse_length_millis: 60,
            rising_edge: false
        })
    );
}

#[test]
fn the_settings_gpi_tab_reaches_the_box_and_the_bindings() {
    use caspar_panel_settings::host::{PlayoutType as SettingsPlayout, SettingsServices};
    use caspar_ui::settings_host::CoreServices;
    use std::sync::Arc;

    let mut f = fake();
    let mut services = CoreServices::new(Arc::new(caspar_core::EventManager::new()), None);
    services.gpi = Some(f.gpi.handle());

    services.setup_gpi_port(2, false);
    services.setup_gpo_port(5, 80, true);
    services.reinitialize_gpi();
    assert_eq!(
        f.commands.try_recv(),
        Ok(GpiCommand::SetupGpiPort {
            gpi: 2,
            rising_edge: false
        })
    );
    assert_eq!(
        f.commands.try_recv(),
        Ok(GpiCommand::SetupGpoPort {
            gpo: 5,
            pulse_length_millis: 80,
            rising_edge: true
        })
    );
    assert_eq!(f.commands.try_recv(), Ok(GpiCommand::Reinitialize));

    services.gpi_binding_changed(1, SettingsPlayout::Next);
    assert_eq!(services.gpi_bindings, [(1, PlayoutType::Next)]);
}

// difference: ui/gpi-box-closes-when-worker-s
#[test]
fn the_gpi_worker_ends_when_its_last_handle_is_let_go() {
    use tokio::sync::mpsc::error::TryRecvError;
    let mut f = fake();
    // The Settings dialog still holds a handle: the box stays open.
    let settings = f.gpi.handle();
    drop(f.gpi);
    assert_eq!(f.commands.try_recv().err(), Some(TryRecvError::Empty));
    // The last one goes (Stage::Gpi drops both): the worker's command channel
    // closes, so it ends and the port with it, with no close call.
    drop(settings);
    assert_eq!(
        f.commands.try_recv().err(),
        Some(TryRecvError::Disconnected)
    );
}
