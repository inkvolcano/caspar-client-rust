//! Watch folders polled by the real window (work item 338).
//!
//! The C++ client's `WatchFolders` (`src/Widgets/WatchFolders.cpp`) asks
//! each watched, connected server for its media (`CLS`) every
//! `WatchFolderSeconds`, looks at every listing that server sends (whoever
//! asked for it) a turn of the event loop later, and adds the new files of
//! the watched folder to the end of the group. This drives [`CasparApp`] as
//! eframe does, on a real database with a fake CasparCG server whose media
//! listing changes while the window runs, and checks the group fills up, the
//! status bar says so, and the window sends no more `CLS` than the timer's.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_core::client::DatabaseSource;
use caspar_ui::{CasparApp, Options};
use eframe::egui::{self, Context, Pos2, RawInput, Rect, Vec2, ViewportId};

/// A group watching `incoming` on the server "fake", channel 2 layer 20,
/// and a movie under it already.
const RUNDOWN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <allowremotetriggering>false</allowremotetriggering>
    <item>
        <type>GROUP</type>
        <label>Arrivals</label>
        <expanded>true</expanded>
        <watchenabled>true</watchenabled>
        <watchserver>fake</watchserver>
        <watchfolder>incoming</watchfolder>
        <watchchannel>2</watchchannel>
        <watchlayer>20</watchlayer>
        <watchseen></watchseen>
        <items>
            <item><type>MOVIE</type><devicename>fake</devicename><label>Opener</label><name>OPENER</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
        </items>
    </item>
</items>
"#;

/// What the fake server lists, as `CLS` rows.
type Listing = Arc<Mutex<Vec<&'static str>>>;

/// A CasparCG server that answers `CLS` with the current listing and every
/// other command with an OK; the time of each `CLS` is recorded.
fn fake_server(listing: Listing) -> (u16, Arc<Mutex<Vec<Instant>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let record = asked.clone();
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { return };
            let record = record.clone();
            let listing = listing.clone();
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
                        "CLS" => {
                            record.lock().unwrap().push(Instant::now());
                            let mut reply = String::from("200 CLS OK\r\n");
                            for row in listing.lock().unwrap().iter() {
                                reply.push_str(row);
                                reply.push_str("\r\n");
                            }
                            reply.push_str("\r\n");
                            reply
                        }
                        _ => format!("202 {} OK\r\n", line.split(' ').next().unwrap_or("")),
                    };
                    let _ = writer.write_all(answer.as_bytes());
                }
            });
        }
    });
    (port, asked)
}

const SIZE: Vec2 = Vec2::new(1460.0, 1000.0);

/// The real window, drawn frame by frame as eframe would.
struct Window {
    ctx: Context,
    app: CasparApp,
    frame: eframe::Frame,
    texts: Vec<String>,
    frames: u64,
    _home: tempfile::TempDir,
}

impl Window {
    fn open(port: u16, settings: &[(&str, &str)]) -> Self {
        let home = tempfile::tempdir().expect("a temporary home");
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
        // Windows takes the home folder from the profile, not %USERPROFILE%.
        std::env::set_var("CASPAR_TEST_HOME", home.path());
        for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
            std::env::remove_var(var);
        }
        let database: PathBuf = home.path().join("Database.s3db");
        {
            let db = caspar_db::Database::open(&database).expect("a database");
            db.initialize().expect("the database initializes");
            let mut all = vec![("HideWhatsNew", "true")];
            all.extend_from_slice(settings);
            for (name, value) in all {
                db.update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
            }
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
        let path = home.path().join("rundown.xml");
        std::fs::write(&path, RUNDOWN).expect("the rundown file");
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = CasparApp::new(
            &cc,
            Options {
                database: Some(DatabaseSource::File(database)),
                rundown: Some(path.to_string_lossy().replace('\\', "/")),
                ..Default::default()
            },
        );
        let mut window = Window {
            ctx,
            app,
            frame: eframe::Frame::_new_kittest(),
            texts: Vec::new(),
            frames: 0,
            _home: home,
        };
        window.frames(3);
        window
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frames += 1;
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                focused: true,
                time: Some(self.frames as f64 / 60.0),
                ..Default::default()
            };
            let info = input.viewports.entry(ViewportId::ROOT).or_default();
            info.native_pixels_per_point = Some(1.0);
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
                collect_texts(&clipped.shape, &mut self.texts);
            }
        }
    }

    /// Frames every 20 ms until `done` or `limit` passes.
    fn run_until(&mut self, limit: Duration, mut done: impl FnMut(&mut Self) -> bool) -> bool {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            self.frames(1);
            if done(self) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// The group's rows, (label, name, channel, layer), in order.
    fn arrivals(&mut self) -> Vec<(String, String, i32, i32)> {
        let rundown = self.app.hosted().rundown.model.rundown();
        let tree = rundown.tree();
        let group = tree.top_level()[0];
        tree.children(Some(group))
            .iter()
            .map(|&id| {
                let item = tree.item(id);
                let command = tree.command(id);
                (
                    item.label.clone(),
                    item.name.clone(),
                    command.base().channel(),
                    command.base().videolayer(),
                )
            })
            .collect()
    }

    fn connected(&self) -> bool {
        self.app
            .services()
            .and_then(|s| s.core.devices.device_by_name("fake"))
            .is_some_and(|d| d.is_connected())
    }

    fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t.contains(text))
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.app.shut_down();
    }
}

fn collect_texts(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, out)),
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        _ => {}
    }
}

#[test]
fn a_watch_folder_fills_its_group_as_the_servers_listing_changes() {
    let listing: Listing = Arc::new(Mutex::new(vec![
        r#""OPENER" MOVIE 100 20260101120000 250 1/25"#,
        r#""ELSEWHERE/CLIP" MOVIE 100 20260101120000 250 1/25"#,
    ]));
    let (port, asked) = fake_server(listing.clone());
    // The shortest interval the setting takes.
    let mut w = Window::open(port, &[("WatchFolderSeconds", "2")]);
    assert!(
        w.run_until(Duration::from_secs(10), |w| w.connected()),
        "the server connects"
    );

    // Nothing in the folder yet: the group keeps its one row, poll after poll.
    let started = Instant::now();
    w.run_until(Duration::from_millis(4500), |_| false);
    assert_eq!(w.arrivals().len(), 1);

    // A file arrives in the watched folder (any case, as the server lists it).
    listing
        .lock()
        .unwrap()
        .push(r#""INCOMING/INTERVIEW" MOVIE 100 20260101120000 250 1/25"#);
    assert!(
        w.run_until(Duration::from_secs(6), |w| w.arrivals().len() == 2),
        "the new file comes into the group within one interval"
    );
    let rows = w.arrivals();
    assert_eq!(rows[0].1, "OPENER");
    // The new row: the Library's label for it, on the watch's channel/layer,
    // at the end of the group.
    assert_eq!(rows[1].1, "INCOMING/INTERVIEW");
    assert_eq!((rows[1].2, rows[1].3), (2, 20));
    assert!(
        w.run_until(Duration::from_secs(1), |w| w
            .shows("Watch folder INCOMING: 1 new item in Arrivals")),
        "the status bar says so"
    );

    // Two more arrive; the first is not added again.
    listing.lock().unwrap().extend([
        r#""incoming/sub/b-roll" MOVIE 100 20260101120000 250 1/25"#,
        r#""INCOMING/STILL" STILL 100 20260101120000 0 0/0"#,
    ]);
    assert!(
        w.run_until(Duration::from_secs(6), |w| w.arrivals().len() == 4),
        "both new files come in"
    );
    w.run_until(Duration::from_millis(4500), |_| false);
    let names: Vec<String> = w.arrivals().into_iter().map(|r| r.1).collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert_eq!(
        names.iter().filter(|n| *n == "INCOMING/INTERVIEW").count(),
        1
    );

    // The window asks no more often than the C++ timer does: one CLS per
    // interval (plus the Library's own at connect).
    let elapsed = started.elapsed().as_secs_f64();
    let count = asked.lock().unwrap().len() as f64;
    assert!(
        count <= elapsed / 2.0 + 2.0,
        "{count} CLS in {elapsed:.1} s"
    );
    let asked = asked.lock().unwrap().clone();
    for pair in asked.windows(2).skip(1) {
        assert!(
            pair[1] - pair[0] > Duration::from_millis(1500),
            "two CLS {:?} apart",
            pair[1] - pair[0]
        );
    }
}
