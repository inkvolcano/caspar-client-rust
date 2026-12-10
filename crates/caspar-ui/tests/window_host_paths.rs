//! Window paths that change what goes to a server or to disk and that no
//! other test reached (work item 367, from the coverage report): an OSC
//! `/control` message and a GPI pulse playing a row through the window,
//! File events from the bus saving the rundown, Clear Menu emptying the
//! database's recent list, and Save as Preset storing a preset.
//!
//! The real [`CasparApp`] on its own database and rundown file, drawn frame
//! by frame as eframe would (the same set-up as `tests/keys.rs`), with a
//! fake CasparCG server that records every line it hears.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use caspar_core::events::{SaveAsPresetEvent, SaveRundownEvent};
use caspar_core::gpi_runtime::GpiEvent;
use caspar_core::interfaces::{GpiPortModel, PlayoutType};
use caspar_core::{ClientCore, GpiBindings, GpiRuntime};
use caspar_osc::OscValue;
use caspar_ui::gpi::ShellGpi;
use caspar_ui::menu::Command;
use harness::Window;
use tokio::sync::mpsc;

/// Two movies on the fake server: the first answers OSC `/control/cue1`,
/// both run on a GPI pulse.
const RUNDOWN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <allowremotetriggering>true</allowremotetriggering>
    <item><type>MOVIE</type><devicename>fake</devicename><label>One</label><name>AMB</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration><allowgpi>true</allowgpi><allowremotetriggering>true</allowremotetriggering><remotetriggerid>cue1</remotetriggerid></item>
    <item><type>MOVIE</type><devicename>fake</devicename><label>Two</label><name>CG1080I50</name><channel>1</channel><videolayer>20</videolayer><delay>0</delay><duration>0</duration><allowgpi>true</allowgpi></item>
</items>
"#;

/// `/control/<id>/play` on the client's OSC registry (what the OSC listener
/// hands it) plays that row on its server, through the window's
/// `remote_triggers` and the hosted playout.
#[test]
fn an_osc_control_message_plays_its_row_on_the_server() {
    let (port, heard) = fake_server();
    let mut w = Window::open(RUNDOWN, port);
    w.wait_connected(&heard);
    // The window subscribes the rundown's ids on its next frame.
    w.frames(2);
    assert!(
        ClientCore::osc_registry().subscriber_count("/control/cue1/play") >= 1,
        "the open rundown listens for its row's id"
    );
    heard.lock().unwrap().clear();
    ClientCore::osc_registry().dispatch("/control/cue1/play", &[OscValue::Int(1)]);
    let line = w.wait_for(&heard, |l| l.starts_with("PLAY"));
    assert_eq!(line, "PLAY 1-10 \"AMB\" CUT 0 Linear RIGHT");
    // Only the row with that id played.
    w.frames(5);
    assert!(
        !heard.lock().unwrap().iter().any(|l| l.contains("1-20")),
        "{:?}",
        heard.lock().unwrap()
    );
}

/// A GPI pulse bound to Play (Settings > GPI) plays the current row of the
/// open rundown, as `RundownWidget::gpiPortTriggered` does: through the
/// window's `playout`, with a fake GPI box the test drives.
#[test]
fn a_gpi_pulse_plays_the_current_row_on_the_server() {
    let (port, heard) = fake_server();
    let mut w = Window::open(RUNDOWN, port);
    w.wait_connected(&heard);
    let (command_tx, _commands) = mpsc::unbounded_channel();
    let (events, event_rx) = mpsc::unbounded_channel();
    let bindings = GpiBindings::from_ports(&[GpiPortModel::new(0, true, PlayoutType::Play)]);
    w.app
        .services_mut()
        .expect("the window runs a client")
        .replace_gpi(ShellGpi::new(GpiRuntime::new(
            command_tx, event_rx, bindings,
        )));
    w.click_text("Two", |r| r.min.x < 1100.0);
    heard.lock().unwrap().clear();
    events.send(GpiEvent::GpiTriggered(0)).unwrap();
    let line = w.wait_for(&heard, |l| l.starts_with("PLAY"));
    assert_eq!(line, "PLAY 1-20 \"CG1080I50\" CUT 0 Linear RIGHT");
}

/// `SaveRundownEvent` fired on the bus by someone other than the rundown
/// (a panel, a remote) saves the front rundown to its file, as
/// `RundownWidget::saveRundown` heard it.
#[test]
fn a_save_event_on_the_bus_writes_the_rundown_file() {
    let (port, heard) = fake_server();
    let mut w = Window::open(RUNDOWN, port);
    let path = w.rundown_path.clone();
    std::fs::remove_file(&path).expect("the rundown file was there");
    w.fire(SaveRundownEvent::new(false));
    w.frames(10);
    let saved = std::fs::read_to_string(&path).expect("Save wrote the file again");
    assert!(saved.contains("<label>One</label>"), "{saved}");
    assert!(
        saved.contains("<remotetriggerid>cue1</remotetriggerid>"),
        "{saved}"
    );
    drop(heard);
}

/// File > Open Recent Rundown > Clear Menu (`clearOpenRecent`) empties the
/// list in the database, which the rundown just opened had joined.
#[test]
fn clear_menu_empties_the_recent_list_in_the_database() {
    let (port, _heard) = fake_server();
    let mut w = Window::open(RUNDOWN, port);
    let recent = w_database(&w).get_open_recent();
    assert!(
        recent.iter().any(|p| p.ends_with(".xml")),
        "opening the rundown put it in the list: {recent:?}"
    );
    w.app.queue_command(Command::ClearOpenRecent);
    w.frames(3);
    std::thread::sleep(Duration::from_millis(550));
    w.frames(3);
    assert_eq!(w_database(&w).get_open_recent(), Vec::<String>::new());
}

/// Save as Preset (`SaveAsPresetEvent` on the bus): the window asks for a
/// name, and OK stores the selected rows under it in the database.
#[test]
fn save_as_preset_stores_the_rows_in_the_database() {
    let (port, _heard) = fake_server();
    let mut w = Window::open(RUNDOWN, port);
    w.click_text("Two", |r| r.min.x < 1100.0);
    w.fire(SaveAsPresetEvent);
    w.frames(3);
    assert!(w.shows("Save Preset"), "the name dialog is up");
    w.type_text("Lower thirds");
    w.frames(2);
    w.click_text("OK", |_| true);
    w.frames(3);
    let preset = w_database(&w).get_preset("Lower thirds");
    assert_eq!(preset.name, "Lower thirds");
    assert!(
        preset.value.contains("<label>Two</label>"),
        "{}",
        preset.value
    );
    assert!(
        !preset.value.contains("<label>One</label>"),
        "{}",
        preset.value
    );
}

fn w_database(w: &Window) -> Arc<caspar_db::Database> {
    w.app
        .services()
        .expect("the window runs a client")
        .core
        .database
        .clone()
}

// ---------------------------------------------------------------------------

/// A CasparCG server that answers every command with an OK.
fn fake_server() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let record = heard.clone();
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { return };
            let record = record.clone();
            std::thread::spawn(move || {
                let mut writer = socket.try_clone().unwrap();
                let mut reader = BufReader::new(socket);
                loop {
                    let mut line = String::new();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let line = line.trim_end().to_string();
                    let answer = match line.as_str() {
                        "VERSION SERVER" => "201 VERSION OK\r\n2.4.0 Stable\r\n".to_string(),
                        "INFO" => "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n".to_string(),
                        _ => format!("202 {} OK\r\n", line.split(' ').next().unwrap_or("")),
                    };
                    record.lock().unwrap().push(line);
                    let _ = writer.write_all(answer.as_bytes());
                }
            });
        }
    });
    (port, heard)
}

mod harness {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
    use std::task::Poll;
    use std::time::{Duration, Instant};

    use caspar_core::client::DatabaseSource;
    use caspar_rundown_io::FileDialog;
    use caspar_ui::host::rundown_file::FileDialogs;
    use caspar_ui::{CasparApp, Options};
    use eframe::egui::{self, Context, Event, Modifiers, Pos2, RawInput, Rect, Vec2, ViewportId};

    const SIZE: Vec2 = Vec2::new(1460.0, 1300.0);

    /// File > Open and Save As: Cancel.
    struct Cancel;

    impl FileDialogs for Cancel {
        fn open(&mut self, _: &FileDialog) -> Poll<String> {
            Poll::Ready(String::new())
        }
        fn save(&mut self, _: &FileDialog) -> Poll<String> {
            Poll::Ready(String::new())
        }
    }

    /// One home for the process (`HOME` is process-wide); each window has
    /// its own database in it.
    fn home() -> &'static tempfile::TempDir {
        static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
        HOME.get_or_init(|| {
            let home = tempfile::tempdir().expect("a temporary home");
            std::env::set_var("HOME", home.path());
            std::env::set_var("USERPROFILE", home.path());
            for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
                std::env::remove_var(var);
            }
            home
        })
    }

    /// One window at a time: they share the home folder, its settings and
    /// the process's OSC registry.
    fn one_at_a_time() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The real window on a new database with the server "fake" on a local
    /// port and a rundown file open.
    pub struct Window {
        ctx: Context,
        pub app: CasparApp,
        pub rundown_path: PathBuf,
        frame: eframe::Frame,
        texts: Vec<(String, Rect)>,
        frames: u64,
        _turn: MutexGuard<'static, ()>,
    }

    impl Window {
        pub fn open(rundown: &str, port: u16) -> Self {
            let turn = one_at_a_time();
            let home: PathBuf = home().path().to_path_buf();
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let database = home.join(format!("Database-{n}.s3db"));
            {
                let db = caspar_db::Database::open(&database).expect("a database");
                db.initialize().expect("the database initializes");
                // What's New would open by itself ten seconds in.
                db.update_configuration(&caspar_db::ConfigurationModel::new(
                    0,
                    "HideWhatsNew",
                    "true",
                ));
                db.insert_device(&caspar_db::DeviceModel::new(
                    0,
                    "fake",
                    "127.0.0.1",
                    i32::from(port),
                    "",
                    "",
                    "",
                    "",
                    "No",
                    1,
                    "1080i5000",
                    0,
                    0,
                ))
                .expect("the server row");
            }
            let path = home.join(format!("rundown-{n}.xml"));
            std::fs::write(&path, rundown).expect("the rundown file");
            let ctx = Context::default();
            let cc = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = CasparApp::new(
                &cc,
                Options {
                    database: Some(DatabaseSource::File(database)),
                    rundown: Some(path.to_string_lossy().replace('\\', "/")),
                    ..Default::default()
                },
            );
            app.set_file_dialogs(Box::new(Cancel));
            let mut window = Window {
                ctx,
                app,
                rundown_path: path,
                frame: eframe::Frame::_new_kittest(),
                texts: Vec::new(),
                frames: 0,
                _turn: turn,
            };
            window.frames(3);
            // Queued start-up commands run half a second in.
            std::thread::sleep(Duration::from_millis(550));
            window.frames(3);
            window
        }

        pub fn frames(&mut self, n: usize) {
            for _ in 0..n {
                self.frame_with(Vec::new());
            }
        }

        /// Fires `event` on the client's bus, as another part of it would.
        pub fn fire(&self, event: impl Into<caspar_core::events::Event>) {
            self.app
                .services()
                .expect("the window runs a client")
                .core
                .events
                .fire(event);
        }

        fn frame_with(&mut self, events: Vec<Event>) {
            self.frames += 1;
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                events,
                focused: true,
                time: Some(self.frames as f64 / 60.0),
                ..Default::default()
            };
            let info = input.viewports.entry(ViewportId::ROOT).or_default();
            info.native_pixels_per_point = Some(1.0);
            info.monitor_size = Some(Vec2::new(2560.0, 1440.0));
            info.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
            info.focused = Some(true);
            let app = &mut self.app;
            let frame = &mut self.frame;
            let mut output = self.ctx.run_ui(input, |ui| {
                eframe::App::logic(app, ui.ctx(), frame);
                eframe::App::ui(app, ui, frame);
            });
            output.textures_delta.clear();
            self.texts.clear();
            for clipped in &output.shapes {
                collect_texts(&clipped.shape, clipped.clip_rect, &mut self.texts);
            }
        }

        /// Types `text` into whatever has the focus.
        pub fn type_text(&mut self, text: &str) {
            self.frame_with(vec![Event::Text(text.to_string())]);
        }

        /// Whether `text` was painted in the last frame.
        pub fn shows(&self, text: &str) -> bool {
            self.texts.iter().any(|(t, _)| t == text)
        }

        /// Clicks the last-painted text `label` that `pick` accepts.
        pub fn click_text(&mut self, label: &str, pick: impl Fn(&Rect) -> bool) {
            let rect = self
                .texts
                .iter()
                .rev()
                .find(|(t, r)| t == label && pick(r))
                .map(|(_, r)| *r)
                .unwrap_or_else(|| {
                    panic!(
                        "no {label:?} on screen: {:?}",
                        self.texts.iter().map(|(t, _)| t).collect::<Vec<_>>()
                    )
                });
            let pos = rect.center();
            self.frame_with(vec![Event::PointerMoved(pos)]);
            let button = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame_with(vec![button(true)]);
            self.frame_with(vec![button(false)]);
            self.frame_with(vec![Event::PointerGone]);
        }

        /// Waits for the server's first lines and the connection's own
        /// INFO / VERSION round.
        pub fn wait_connected(&mut self, heard: &Arc<Mutex<Vec<String>>>) {
            self.wait_for(heard, |_| true);
            for _ in 0..20 {
                self.frames(1);
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        /// Draws frames until the server heard a line `want` accepts.
        pub fn wait_for(
            &mut self,
            heard: &Arc<Mutex<Vec<String>>>,
            want: impl Fn(&str) -> bool,
        ) -> String {
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(line) = heard.lock().unwrap().iter().find(|l| want(l)) {
                    return line.clone();
                }
                assert!(
                    Instant::now() < end,
                    "the server heard only {:?}",
                    heard.lock().unwrap()
                );
                self.frames(1);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    fn collect_texts(shape: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, clip, out)),
            egui::Shape::Text(t) => {
                let text = t.galley.text().trim().to_string();
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                if !text.is_empty() && clip.intersects(rect) {
                    out.push((text, rect.intersect(clip)));
                }
            }
            _ => {}
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            self.app.shut_down();
        }
    }
}
