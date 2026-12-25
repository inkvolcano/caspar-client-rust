//! A panel that panics while an autoplay chain is running does not stop
//! playout (work item 105).
//!
//! The on-air engine (`caspar-onair`) runs on a tokio runtime and writes
//! through `caspar-core`'s device manager to a fake AMCP server; this test's
//! own thread is the window, drawing egui frames with two docked panels under
//! the shell's [`PanelGuard`]. Part way through the chain the Rundown panel
//! panics while it holds the on-air engine's lock (the worst place: the lock
//! is poisoned). The chain must still hand over on time, the other panel
//! keeps drawing, the Rundown panel shows the error, the client log has the
//! report, and after *Try again* the panel reads the rundown again.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

#[path = "../../caspar-onair/tests/common/mod.rs"]
mod common;

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_core::interfaces::Store;
use caspar_core::{AmcpDevice, DeviceManager, EventManager};
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_onair::{CoreEnv, CoreHost, OnAir};
use caspar_rundown::{ActionSource, Item, ItemId, PlayoutType, Rundown, TriggerBanks};
use caspar_ui::panel_guard::PanelGuard;
use common::{group, still, TestCommand};
use eframe::egui;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

/// How late a command may arrive on a loaded test machine.
const LATE: u64 = 250;

/// How early a command may look. The engine's clock counts whole milliseconds,
/// as the C++ client's does, so a delay runs from the start of the millisecond
/// the key press or report fell in: up to 1 ms before the moment noted here.
const EARLY: u64 = 1;

/// When the Rundown panel panics, in milliseconds after Play.
const PANIC_AT: u64 = 300;

struct FakeServer {
    port: i32,
    lines: mpsc::UnboundedReceiver<(Instant, String)>,
}

impl FakeServer {
    async fn start() -> FakeServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = i32::from(listener.local_addr().unwrap().port());
        let (sender, lines) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(socket).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if sender.send((Instant::now(), line)).is_err() {
                    break;
                }
            }
        });
        FakeServer { port, lines }
    }

    async fn greeted(&mut self, devices: &DeviceManager, name: &str) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while !devices
                .device_by_name(name)
                .is_some_and(|device| device.is_connected())
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the server to be connected");
        tokio::time::sleep(Duration::from_millis(200)).await;
        while self.lines.try_recv().is_ok() {}
    }

    fn drain(&mut self, zero: Instant) -> Vec<(u64, String)> {
        let mut out = Vec::new();
        while let Ok((at, line)) = self.lines.try_recv() {
            out.push((at.saturating_duration_since(zero).as_millis() as u64, line));
        }
        out
    }
}

fn add(
    rundown: &mut Rundown<TestCommand>,
    parent: Option<ItemId>,
    item: Item<TestCommand>,
) -> ItemId {
    let is_group = item.is_group();
    let id = rundown.tree_mut().append(parent, item);
    if is_group {
        rundown.tree_mut().node_mut(id).expanded = true;
    }
    id
}

/// The window's two panels: the Rundown, which reads the on-air engine and
/// panics once when told to, and a Clock.
struct Viewer<'a> {
    guard: &'a mut PanelGuard,
    onair: &'a OnAir<TestCommand>,
    inject: bool,
    rundown_drawn: &'a Cell<usize>,
    clock_drawn: &'a Cell<usize>,
}

impl Viewer<'_> {
    fn ui(&mut self, ui: &mut egui::Ui, tab: &'static str) {
        let Viewer {
            guard,
            onair,
            inject,
            rundown_drawn,
            clock_drawn,
        } = self;
        guard.show(ui, tab, tab, |ui| match tab {
            "Rundown" => {
                let rows = onair.read(|rundown| {
                    // The injected fault, inside the engine's lock.
                    if *inject {
                        let rows: Vec<u8> = Vec::new();
                        let _ = rows[rows.len() + 1];
                    }
                    rundown.tree().len()
                });
                ui.label(format!("{rows} rows"));
                rundown_drawn.set(rundown_drawn.get() + 1);
            }
            _ => {
                ui.label("12:00:00");
                clock_drawn.set(clock_drawn.get() + 1);
            }
        });
    }
}

#[test]
fn a_panel_panic_during_autoplay_does_not_stop_playout() {
    let home = tempfile::tempdir().unwrap();
    let logger = caspar_log::init(home.path());
    caspar_log::crash::install_with(None);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let _entered = runtime.enter();

    let mut main = runtime.block_on(FakeServer::start());
    let folder = tempfile::tempdir().unwrap();
    let database =
        Arc::new(caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap());
    database.initialize().unwrap();
    database
        .insert_device(&DeviceModel::new(
            0,
            "main",
            "127.0.0.1",
            main.port,
            "",
            "",
            "",
            "",
            "No",
            2,
            "PAL,NTSC",
            0,
            0,
        ))
        .unwrap();
    database.update_configuration(&ConfigurationModel::new(0, "DurationUnit", "Milliseconds"));
    let devices = DeviceManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        AmcpDevice::factory(),
    );
    devices.initialize();
    runtime.block_on(main.greeted(&devices, "main"));

    // An autoplay chain: each still hands over when its duration ends.
    let mut rundown: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let chain = add(
        &mut rundown,
        None,
        group("Chain", |b, _| b.auto_play = true),
    );
    for (name, duration) in [("one", 700), ("two", 500), ("three", 300)] {
        add(
            &mut rundown,
            Some(chain),
            still(name, |c| {
                c.videolayer = 20;
                c.duration = duration;
                c.auto_play = true;
            }),
        );
    }
    let env = CoreEnv::new(Arc::clone(&database), devices.clone());
    let host = CoreHost::new(env.clone(), Arc::new(EventManager::new()));
    // A rehearsal with a rundown of its own, now and once more from a timer:
    // a program's code is read from disk when it first runs, and a runner's
    // slow disk held the first play up for 0.3 s.
    let mut rehearsal: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let rehearsed = add(
        &mut rehearsal,
        None,
        still("rehearsal", |c| c.duration = 100),
    );
    let (warm_up, _) = OnAir::spawn(
        rehearsal,
        Arc::new(env.clone()),
        Arc::new(CoreHost::new(env.clone(), Arc::new(EventManager::new()))),
    );
    warm_up.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(rehearsed),
        false,
    );
    runtime
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(10), async {
                while !main.lines.recv().await.unwrap().1.starts_with("STOP") {}
            })
            .await
        })
        .expect("the rehearsal");
    drop(warm_up);

    let (onair, _events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));

    let ctx = egui::Context::default();
    // The two panels side by side, both drawn on every frame.
    let mut guard = PanelGuard::new();
    let rundown_drawn = Cell::new(0);
    let clock_drawn = Cell::new(0);
    let frames = Cell::new(0);
    let frame = |guard: &mut PanelGuard, inject: bool| {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut viewer = Viewer {
                guard,
                onair: &onair,
                inject,
                rundown_drawn: &rundown_drawn,
                clock_drawn: &clock_drawn,
            };
            let style = caspar_ui::dock::FrameStyle::plain(ui.style());
            let all = ui.max_rect();
            let (left, right) = all.split_left_right_at_fraction(0.5);
            for (tab, rect) in [("Rundown", left), ("Clock", right)] {
                caspar_ui::dock::PanelFrame::show(ui, rect, &style, tab, |ui, _| {
                    viewer.ui(ui, tab)
                });
            }
        });
        output.textures_delta.clear();
        frames.set(frames.get() + 1);
    };

    // The operator presses Play on the chain, and the window draws at
    // about 60 frames a second while it runs.
    let zero = Instant::now();
    onair.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(chain),
        false,
    );
    let mut injected = false;
    while zero.elapsed() < Duration::from_millis(1700) {
        let inject = !injected && zero.elapsed() >= Duration::from_millis(PANIC_AT);
        injected |= inject;
        frame(&mut guard, inject);
        std::thread::sleep(Duration::from_millis(16));
    }
    let crash = guard
        .crash("Rundown")
        .expect("the Rundown panel shows the error");
    assert!(crash.caught.message.starts_with("index out of bounds"));
    assert_eq!(crash.times, 1);
    assert!(guard.crash("Clock").is_none());
    // The Clock drew on every frame; the Rundown stopped at the panic.
    assert_eq!(clock_drawn.get(), frames.get());
    assert!(rundown_drawn.get() < frames.get());

    // The chain handed over on time all the same.
    let expected: [(u64, &str); 3] = [
        (0, "PLAY 1-20 \"one\" CUT 0 Linear RIGHT"),
        (700, "PLAY 1-20 \"two\" CUT 0 Linear RIGHT"),
        (1200, "PLAY 1-20 \"three\" CUT 0 Linear RIGHT"),
    ];
    let read = main.drain(zero);
    let texts: Vec<&str> = read.iter().map(|(_, line)| line.as_str()).collect();
    let wanted: Vec<&str> = expected.iter().map(|(_, line)| *line).collect();
    assert_eq!(texts, wanted);
    for ((at, line), (due, _)) in read.iter().zip(&expected) {
        assert!(
            *at + EARLY >= *due && *at <= due + LATE,
            "read {line:?} at {at} ms, due at {due} ms"
        );
    }

    // Try again: the panel draws and reads the engine again, so its lock
    // was not left stuck by the panic.
    guard.clear("Rundown");
    let before = rundown_drawn.get();
    frame(&mut guard, false);
    assert_eq!(rundown_drawn.get(), before + 1);
    assert!(onair.read(|rundown| rundown.tree().len()) >= 4);

    // The client log has the report, as a [C] entry: the client went on.
    let _ = std::panic::take_hook();
    // Finding the backtrace's names in a debug build can take longer than the
    // five seconds `flush` waits on a busy machine.
    let give_up = Instant::now() + Duration::from_secs(60);
    let text = loop {
        caspar_log::crash::flush();
        let text = std::fs::read_to_string(logger.path().unwrap()).unwrap();
        if text.contains("Caught in the Rundown panel") || Instant::now() > give_up {
            break text;
        }
    };
    let entries = caspar_common::log_lines::parse(&text);
    let report = entries
        .iter()
        .find(|e| e.text.contains("Caught in the Rundown panel"))
        .unwrap_or_else(|| panic!("no report in the log:\n{text}"));
    assert_eq!(report.level, 'C');
    assert!(report.text.contains("index out of bounds"));
    assert!(report.text.contains("\nstack backtrace:\n"));
    assert!(!entries.iter().any(|e| e.level == 'F'), "{text}");
}
