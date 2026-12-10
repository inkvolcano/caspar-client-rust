//! The GPI box as the shell drives it: the worker that owns `GpiManager`'s
//! device, the bindings that turn a GPI pulse into a rundown action, and GPI
//! Output items pulsing GPO ports. Behaviours are read from
//! `Core/GpiManager.cpp`, `SettingsDialog::updateGpi/updateGpo/
//! updateGpiDevice`, `RundownTreeWidget::gpiPortTriggered/gpiBindingChanged`
//! and `RundownGpiOutputWidget`.

mod common;

use std::sync::{Arc, Mutex};

use caspar_core::gpi_runtime::{run_worker, GpiEvent};
use caspar_core::interfaces::{GpiDevice, GpiPortModel, GpoPortModel, PlayoutType, Store};
use caspar_core::{
    GpiBindings, GpiCommand, GpiManager, GpiOutputFields, GpiOutputs, GpiRuntime, GpiUpdate,
};
use common::FakeDatabase;
use tokio::sync::mpsc;

type Log = Arc<Mutex<Vec<String>>>;

struct FakeGpi {
    log: Log,
    gpo_set_up: Vec<i32>,
}

impl FakeGpi {
    fn push(&self, line: String) {
        self.log.lock().unwrap().push(line);
    }
}

impl GpiDevice for FakeGpi {
    async fn reset(&mut self, serial_port: &str, baud_rate: u32) {
        self.gpo_set_up.clear();
        self.push(format!("reset {serial_port} {baud_rate}"));
    }

    fn setup_gpi_port(&mut self, gpi: i32, rising_edge: bool) {
        self.push(format!("gpi {gpi} rising={rising_edge}"));
    }

    fn setup_gpo_port(&mut self, gpo: i32, pulse_length_millis: u64, rising_edge: bool) {
        self.gpo_set_up.push(gpo);
        self.push(format!(
            "gpo {gpo} pulse={pulse_length_millis} rising={rising_edge}"
        ));
    }

    fn is_connected(&self) -> bool {
        true
    }

    fn trigger(&self, gpo: i32) -> Result<(), caspar_gpi::TriggerError> {
        if self.gpo_set_up.contains(&gpo) {
            self.push(format!("trigger {gpo}"));
            Ok(())
        } else {
            self.push(format!("trigger {gpo} failed"));
            Err(caspar_gpi::TriggerError::NotSetUp)
        }
    }
}

struct Setup {
    runtime: GpiRuntime,
    events: mpsc::UnboundedSender<GpiEvent>,
    log: Log,
    database: Arc<FakeDatabase>,
    worker: tokio::task::JoinHandle<()>,
}

fn setup() -> Setup {
    let database = Arc::new(FakeDatabase::default());
    database.set("GpiSerialPort", "COM7");
    database.set("GpiBaudRate", "9600");
    *database.gpi_ports.lock().unwrap() = vec![
        GpiPortModel::new(0, true, PlayoutType::Play),
        GpiPortModel::new(1, false, PlayoutType::Stop),
    ];
    *database.gpo_ports.lock().unwrap() = vec![GpoPortModel::new(0, true, 50)];

    let log = Log::default();
    let factory_log = Arc::clone(&log);
    let manager = Arc::new(GpiManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        move |port: &str, baud: u32| {
            factory_log
                .lock()
                .unwrap()
                .push(format!("open {port} {baud}"));
            FakeGpi {
                log: Arc::clone(&factory_log),
                gpo_set_up: Vec::new(),
            }
        },
    ));
    let (command_tx, command_rx) = mpsc::unbounded_channel();
    let worker = tokio::spawn(run_worker(manager, command_rx));
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    let bindings = GpiBindings::from_ports(&database.get_gpi_ports());
    Setup {
        runtime: GpiRuntime::new(command_tx, event_rx, bindings),
        events: event_tx,
        log,
        database,
        worker,
    }
}

async fn settle() {
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut log.lock().unwrap())
}

// difference: core/gpi-box-driven-one-worker-task
// difference: core/gpidevice-trigger-gpo-port-never-set
#[tokio::test]
async fn commands_reach_the_device_in_order() {
    let s = setup();
    let gpi = s.runtime.handle();
    gpi.send(GpiCommand::Initialize);
    gpi.setup_gpi_port(1, true);
    gpi.setup_gpo_port(3, 120, false);
    gpi.trigger(3);
    gpi.trigger(5);
    settle().await;
    assert_eq!(
        take(&s.log),
        [
            "open COM7 9600",
            "gpi 0 rising=true",
            "gpi 1 rising=false",
            "gpo 0 pulse=50 rising=true",
            "gpi 1 rising=true",
            "gpo 3 pulse=120 rising=false",
            "trigger 3",
            "trigger 5 failed",
        ]
    );
}

#[tokio::test]
async fn commands_before_initialize_do_nothing() {
    let s = setup();
    let gpi = s.runtime.handle();
    gpi.setup_gpi_port(0, true);
    gpi.trigger(0);
    settle().await;
    assert!(take(&s.log).is_empty());
}

#[tokio::test(start_paused = true)]
async fn reinitialize_reopens_with_the_new_settings_and_sets_ports_up_again() {
    let s = setup();
    let gpi = s.runtime.handle();
    gpi.send(GpiCommand::Initialize);
    settle().await;
    take(&s.log);

    s.database.set("GpiSerialPort", "/dev/ttyACM0");
    s.database.set("GpiBaudRate", "115200");
    gpi.reinitialize();
    gpi.trigger(0);
    settle().await;
    assert_eq!(
        take(&s.log),
        [
            "reset /dev/ttyACM0 115200",
            "gpi 0 rising=true",
            "gpi 1 rising=false",
            "gpo 0 pulse=50 rising=true",
            "trigger 0",
        ]
    );
}

#[tokio::test]
async fn the_worker_stops_when_every_handle_is_gone() {
    let s = setup();
    drop(s.runtime);
    settle().await;
    assert!(s.worker.is_finished());
}

#[tokio::test]
async fn pulses_become_the_bound_action_and_follow_binding_changes() {
    let mut s = setup();
    s.events.send(GpiEvent::GpiTriggered(0)).unwrap();
    s.events.send(GpiEvent::GpiTriggered(1)).unwrap();
    // No row for port 6: nothing runs.
    s.events.send(GpiEvent::GpiTriggered(6)).unwrap();
    assert_eq!(
        s.runtime.pump(),
        [
            GpiUpdate::Pulse {
                port: 0,
                playout: PlayoutType::Play
            },
            GpiUpdate::Pulse {
                port: 1,
                playout: PlayoutType::Stop
            },
        ]
    );

    s.runtime.binding_changed(0, PlayoutType::Next);
    s.runtime.binding_changed(6, PlayoutType::Clear);
    s.events.send(GpiEvent::GpiTriggered(0)).unwrap();
    s.events.send(GpiEvent::GpiTriggered(6)).unwrap();
    assert_eq!(
        s.runtime.pump(),
        [
            GpiUpdate::Pulse {
                port: 0,
                playout: PlayoutType::Next
            },
            GpiUpdate::Pulse {
                port: 6,
                playout: PlayoutType::Clear
            },
        ]
    );
    assert!(s.runtime.pump().is_empty());
}

// difference: core/isconnected-read-from-last-connectionstatechanged-ui
#[tokio::test]
async fn connection_state_is_tracked_for_every_handle() {
    let mut s = setup();
    let gpi = s.runtime.handle();
    assert!(!gpi.is_connected());
    s.events
        .send(GpiEvent::ConnectionStateChanged(true))
        .unwrap();
    assert_eq!(s.runtime.pump(), [GpiUpdate::ConnectionStateChanged(true)]);
    assert!(gpi.is_connected());
    assert!(s.runtime.is_connected());
    s.events
        .send(GpiEvent::ConnectionStateChanged(false))
        .unwrap();
    s.runtime.pump();
    assert!(!gpi.is_connected());
}

fn output(port: i32, delay: i32) -> GpiOutputFields {
    GpiOutputFields {
        gpo_port: port,
        trigger_on_next: false,
        delay,
        disabled: false,
    }
}

#[tokio::test]
async fn gpi_output_items_pulse_their_port_through_the_worker() {
    let mut s = setup();
    let gpi = s.runtime.handle();
    gpi.send(GpiCommand::Initialize);
    s.events
        .send(GpiEvent::ConnectionStateChanged(true))
        .unwrap();
    s.runtime.pump();
    settle().await;
    take(&s.log);

    let mut outputs: GpiOutputs<u32> = GpiOutputs::new();
    // Item 1 plays with a 100 ms delay; item 2 is played now.
    assert!(!outputs.execute(
        1,
        &output(0, 100),
        PlayoutType::Play,
        &gpi,
        "Milliseconds",
        0
    ));
    assert!(outputs.execute(
        2,
        &output(0, 0),
        PlayoutType::PlayNow,
        &gpi,
        "Milliseconds",
        0
    ));
    assert_eq!(outputs.next_deadline(), Some(100));

    assert!(outputs.poll(99, &gpi, |_| Some(output(0, 100))).is_empty());
    assert_eq!(outputs.poll(100, &gpi, |_| Some(output(0, 100))), [1]);
    assert_eq!(outputs.next_deadline(), None);
    settle().await;
    assert_eq!(take(&s.log), ["trigger 0", "trigger 0"]);
}

#[tokio::test]
async fn a_deleted_or_stopped_item_never_pulses() {
    let mut s = setup();
    let gpi = s.runtime.handle();
    s.events
        .send(GpiEvent::ConnectionStateChanged(true))
        .unwrap();
    s.runtime.pump();

    let mut outputs: GpiOutputs<u32> = GpiOutputs::new();
    outputs.execute(
        1,
        &output(0, 10),
        PlayoutType::Play,
        &gpi,
        "Milliseconds",
        0,
    );
    outputs.execute(
        2,
        &output(0, 10),
        PlayoutType::Play,
        &gpi,
        "Milliseconds",
        0,
    );
    outputs.execute(
        2,
        &output(0, 10),
        PlayoutType::Stop,
        &gpi,
        "Milliseconds",
        1,
    );
    // Item 1 was deleted before its pulse.
    assert!(outputs.poll(50, &gpi, |_| None).is_empty());
    assert_eq!(outputs.next_deadline(), None);
}

#[tokio::test]
async fn play_is_ignored_while_the_box_is_disconnected() {
    let s = setup();
    let gpi = s.runtime.handle();
    let mut outputs: GpiOutputs<u32> = GpiOutputs::new();
    outputs.execute(
        1,
        &output(0, 10),
        PlayoutType::Play,
        &gpi,
        "Milliseconds",
        0,
    );
    assert_eq!(outputs.next_deadline(), None);
}

// -- The real device on an in-memory box ---------------------------------------

mod real_box {
    use super::*;
    use std::collections::VecDeque;
    use std::io;
    use std::time::Duration;

    use caspar_gpi::serial::{OpenFuture, SerialIo};
    use caspar_gpi::SerialOpener;
    use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

    #[derive(Clone, Default)]
    struct Ports(Arc<Mutex<VecDeque<DuplexStream>>>);

    impl Ports {
        fn add(&self) -> DuplexStream {
            let (ours, theirs) = tokio::io::duplex(64);
            self.0.lock().unwrap().push_back(ours);
            theirs
        }
    }

    impl SerialOpener for Ports {
        fn open<'a>(&'a self, _port: &'a str, _baud_rate: u32) -> OpenFuture<'a> {
            Box::pin(async move {
                match self.0.lock().unwrap().pop_front() {
                    Some(p) => Ok(Box::new(p) as Box<dyn SerialIo>),
                    None => Err(io::Error::new(io::ErrorKind::NotFound, "no such port")),
                }
            })
        }
    }

    async fn read_frame(b: &mut DuplexStream) -> String {
        let mut buf = [0u8; 4];
        b.read_exact(&mut buf).await.unwrap();
        String::from_utf8_lossy(&buf[..2]).into_owned()
    }

    /// Read frames until `want`, answering keep-alives.
    async fn expect(b: &mut DuplexStream, want: &str) {
        loop {
            let f = read_frame(b).await;
            if f == "a?" {
                b.write_all(b"a!\r\n").await.unwrap();
            }
            if f == want {
                return;
            }
        }
    }

    async fn pump_until(runtime: &mut GpiRuntime, want: GpiUpdate) {
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                if runtime.pump().contains(&want) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the update arrives");
    }

    #[tokio::test(start_paused = true)]
    async fn a_pulse_on_the_box_runs_the_bound_action_and_items_pulse_outputs() {
        let database = Arc::new(FakeDatabase::default());
        database.set("GpiSerialPort", "COM7");
        database.set("GpiBaudRate", "9600");
        *database.gpi_ports.lock().unwrap() = vec![GpiPortModel::new(1, true, PlayoutType::Next)];
        *database.gpo_ports.lock().unwrap() = vec![GpoPortModel::new(2, true, 40)];

        let ports = Ports::default();
        let mut b = ports.add();
        let mut runtime = GpiRuntime::start(
            &tokio::runtime::Handle::current(),
            database as Arc<dyn Store>,
            Arc::new(ports),
        );
        assert_eq!(read_frame(&mut b).await, "a?");
        b.write_all(b"a!\r\n").await.unwrap();
        pump_until(&mut runtime, GpiUpdate::ConnectionStateChanged(true)).await;
        assert!(runtime.handle().is_connected());

        // GPI 1 is rising edge: low then high is one pulse.
        b.write_all(b"10\r\n11\r\n").await.unwrap();
        pump_until(
            &mut runtime,
            GpiUpdate::Pulse {
                port: 1,
                playout: PlayoutType::Next,
            },
        )
        .await;

        // A GPI Output item on port 2, played now, pulses the box.
        let mut outputs: GpiOutputs<u32> = GpiOutputs::new();
        let gpi = runtime.handle();
        assert!(outputs.execute(
            7,
            &output(2, 0),
            PlayoutType::PlayNow,
            &gpi,
            "Milliseconds",
            0
        ));
        expect(&mut b, "21").await;
        expect(&mut b, "20").await;
    }
}

// difference: core/gpibindings-port-port-no-gpiport-row
#[test]
fn a_port_with_no_row_has_no_action() {
    let bindings = GpiBindings::from_ports(&[GpiPortModel::new(0, true, PlayoutType::Play)]);
    assert_eq!(bindings.get(0), Some(PlayoutType::Play));
    assert_eq!(bindings.get(7), None);
    // Asking did not add a row (the original's operator[] would have).
    assert_eq!(
        bindings,
        GpiBindings::from_ports(&[GpiPortModel::new(0, true, PlayoutType::Play)])
    );
}
