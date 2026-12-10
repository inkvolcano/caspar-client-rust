//! Appearance changed while the window is open (work item 302).
//!
//! Each case starts the real window (`CasparApp`, headless, on a database
//! and a rundown with rows on four channels), changes one group of settings
//! through Settings as an operator would (the dialog's own write, then OK),
//! and compares everything the window then paints with what a window
//! started with the new settings paints: the same rectangles, lines and
//! text, in the same colours, sizes and places. Anything a panel had cached
//! from the old settings (laid-out text, tab widths, row heights, badge
//! colours) shows up as a difference.
//!
//! What the C++ client does with each (SettingsDialog.cpp, 073ece65):
//!
//! | Setting | C++ | Checked here |
//! |---|---|---|
//! | Font size | at once (`qApp->setStyleSheet(... font-size ...)`, 150 ms after the last spin) | switched == fresh |
//! | Header colours | at once (`WidgetHeaderCSS::generate()`) | switched == fresh |
//! | Button and indicator colours | at once (`ColorCache`) | switched == fresh |
//! | Channel colours | at once for new rows; existing rows keep their badge until it is restyled (`setupChannelBadge` sets a style sheet once) | switched == fresh (DIFFERENCES: ui/channel-colours-recolour-every-row) |
//! | Theme | on restart (`restartKeys`), OK offers to restart | switched == before |
//!
//! Set `APPEARANCE_LIVE_REPORT=1` to print every difference found.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use caspar_core::client::DatabaseSource;
use caspar_ui::menu::Command;
use caspar_ui::{CasparApp, Options};
use eframe::egui::{self, Context, Event, Pos2, RawInput, Rect, Shape, Vec2, ViewportId};

const SIZE: Vec2 = Vec2::new(1460.0, 950.0);
/// How long the status line posted for the opened rundown stays, and a little.
const STATUS_LINE: Duration = Duration::from_millis(3300);

fn still(channel: i32, label: &str) -> String {
    format!(
        "<item><type>STILL</type><devicename>A</devicename><label>{label}</label>\
         <name>{label}</name><channel>{channel}</channel><videolayer>10</videolayer>\
         <delay>0</delay><duration>0</duration><allowgpi>false</allowgpi>\
         <allowremotetriggering>false</allowremotetriggering>\
         <remotetriggerid></remotetriggerid><storyid></storyid>\
         <triggerbank>0</triggerbank><transition>CUT</transition>\
         <transitionDuration>1</transitionDuration><tween>Linear</tween>\
         <direction>RIGHT</direction><useauto>false</useauto>\
         <triggeronnext>false</triggeronnext><autoplay>false</autoplay>\
         <autoloop>false</autoloop><autoloopdelay>5</autoloopdelay>\
         <color>Transparent</color></item>"
    )
}

/// A headless window on its own database.
struct Window {
    ctx: Context,
    app: CasparApp,
    frame: eframe::Frame,
    frames: u64,
    shapes: Vec<egui::epaint::ClippedShape>,
    _folder: tempfile::TempDir,
}

impl Window {
    fn open(settings: &[(&str, &str)], rundown: &Path) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let database = folder.path().join("Database.s3db");
        {
            let db = caspar_db::Database::open(&database).unwrap();
            db.initialize().unwrap();
            for (key, value) in settings.iter().chain([("HideWhatsNew", "true")].iter()) {
                db.update_configuration(&caspar_db::ConfigurationModel::new(0, *key, *value));
            }
        }
        let started = std::time::Instant::now();
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = CasparApp::new(
            &cc,
            Options {
                database: Some(DatabaseSource::File(database)),
                rundown: Some(rundown.to_string_lossy().into_owned()),
                ..Default::default()
            },
        );
        let mut window = Window {
            ctx,
            app,
            frame: eframe::Frame::_new_kittest(),
            frames: 0,
            shapes: Vec::new(),
            _folder: folder,
        };
        window.settle();
        // The startup rundown posts a 3 s status line; a window pictured
        // while it shows would differ from one pictured after a Settings
        // round trip by that line alone.
        if let Some(left) = STATUS_LINE.checked_sub(started.elapsed()) {
            std::thread::sleep(left);
        }
        window.settle();
        window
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
        info.monitor_size = Some(Vec2::new(1920.0, 1080.0));
        info.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
        info.focused = Some(true);
        let app = &mut self.app;
        let frame = &mut self.frame;
        let mut output = self.ctx.run_ui(input, |ui| {
            eframe::App::logic(app, ui.ctx(), frame);
            eframe::App::ui(app, ui, frame);
        });
        output.textures_delta.clear();
        self.shapes = output.shapes;
    }

    /// Frames until layout has settled (queued commands run after half a
    /// second; panels size themselves over a few frames).
    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame_with(Vec::new());
        }
        std::thread::sleep(Duration::from_millis(550));
        for _ in 0..40 {
            self.frame_with(Vec::new());
        }
    }

    fn click_text(&mut self, label: &str) {
        let mut found = None;
        for clipped in &self.shapes {
            find_text(&clipped.shape, label, &mut found);
        }
        let pos = found.unwrap_or_else(|| panic!("no {label:?} on screen"));
        self.frame_with(vec![Event::PointerMoved(pos)]);
        let button = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame_with(vec![button(true)]);
        self.frame_with(vec![button(false)]);
        self.frame_with(vec![Event::PointerGone]);
    }

    /// Settings > ..., `change` made through the dialog, then OK.
    fn change_in_settings(
        &mut self,
        change: impl FnOnce(
            &mut caspar_panel_settings::settings_dialog::Env,
            &mut caspar_panel_settings::settings_dialog::SettingsDialog,
        ),
    ) {
        self.app.queue_command(Command::Settings);
        std::thread::sleep(Duration::from_millis(10));
        for _ in 0..4 {
            self.frame_with(Vec::new());
        }
        let services = self.app.services_mut().expect("the window runs the client");
        assert!(services.settings_open(), "Settings opened");
        services.with_settings(|env, dialog| change(env, dialog.expect("Settings is open")));
        for _ in 0..3 {
            self.frame_with(Vec::new());
        }
        self.click_text("OK");
        // "Restart the Client?" when a restart setting changed: No.
        for _ in 0..3 {
            self.frame_with(Vec::new());
        }
        if self.shows("Restart the Client?") {
            self.click_text("No");
        }
        self.settle();
    }

    fn shows(&self, text: &str) -> bool {
        let mut found = None;
        for clipped in &self.shapes {
            find_text(&clipped.shape, text, &mut found);
        }
        found.is_some()
    }

    /// Settings > ..., then Cancel: the window reads its settings again.
    fn cancel_settings(&mut self) {
        self.app.queue_command(Command::Settings);
        std::thread::sleep(Duration::from_millis(10));
        for _ in 0..4 {
            self.frame_with(Vec::new());
        }
        assert!(self
            .app
            .services_mut()
            .expect("the window runs the client")
            .settings_open());
        for _ in 0..3 {
            self.frame_with(Vec::new());
        }
        self.click_text("Cancel");
        self.settle();
    }

    /// Everything the last frame painted, one line per shape.
    fn picture(&self) -> Vec<String> {
        let mut out = Vec::new();
        for clipped in &self.shapes {
            describe(&clipped.shape, clipped.clip_rect, &mut out);
        }
        out
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.app.shut_down();
    }
}

fn find_text(shape: &Shape, label: &str, found: &mut Option<Pos2>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| find_text(s, label, found)),
        Shape::Text(t) if t.galley.text().trim() == label => {
            *found = Some(t.galley.rect.translate(t.pos.to_vec2()).center());
        }
        _ => {}
    }
}

fn r(v: f32) -> i32 {
    (v * 2.0).round() as i32
}

fn rect(rect: Rect) -> String {
    format!(
        "{},{} {},{}",
        r(rect.min.x),
        r(rect.min.y),
        r(rect.max.x),
        r(rect.max.y)
    )
}

/// A digit-free form of `text`: the clock and the timers move on between
/// two windows.
fn steady(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

fn describe(shape: &Shape, clip: Rect, out: &mut Vec<String>) {
    let clip_s = rect(clip);
    match shape {
        Shape::Noop => {}
        Shape::Vec(shapes) => shapes.iter().for_each(|s| describe(s, clip, out)),
        Shape::Rect(s) => out.push(format!(
            "rect {} fill {:?} stroke {:?} {} in {clip_s}",
            rect(s.rect),
            s.fill,
            s.stroke.color,
            r(s.stroke.width)
        )),
        Shape::Text(t) => {
            let text = t.galley.text();
            let timed = text.chars().any(|c| c.is_ascii_digit());
            let colour = t
                .galley
                .job
                .sections
                .first()
                .map(|s| (s.format.color, s.format.font_id.size));
            // A text with digits may be the clock: its width follows them.
            let at = if timed {
                format!("{},{}", r(t.pos.x), r(t.pos.y))
            } else {
                rect(t.galley.rect.translate(t.pos.to_vec2()))
            };
            out.push(format!(
                "text {:?} at {at} {colour:?} override {:?} in {clip_s}",
                steady(text),
                t.override_text_color
            ));
        }
        Shape::LineSegment { points, stroke } => out.push(format!(
            "line {},{} {},{} {:?} {}",
            r(points[0].x),
            r(points[0].y),
            r(points[1].x),
            r(points[1].y),
            stroke.color,
            r(stroke.width)
        )),
        Shape::Circle(c) => out.push(format!(
            "circle {},{} {} fill {:?} stroke {:?}",
            r(c.center.x),
            r(c.center.y),
            r(c.radius),
            c.fill,
            c.stroke.color
        )),
        // The clock's LCD digits are paths, lit by the time: a path counts
        // once per colour and clip, wherever it is.
        Shape::Path(p) => {
            let line = format!(
                "path fill {:?} stroke {:?} in {clip_s}",
                p.fill, p.stroke.color
            );
            if !out.contains(&line) {
                out.push(line);
            }
        }
        Shape::Mesh(m) => out.push(format!(
            "mesh {} vertices in {}",
            m.vertices.len(),
            rect(m.calc_bounds())
        )),
        other => out.push(format!("{:?}", std::mem::discriminant(other))),
    }
}

/// The lines of `a` not in `b` and of `b` not in `a`, as a report.
fn differences(a: &[String], b: &[String]) -> Vec<String> {
    use std::collections::BTreeMap;
    let mut count: BTreeMap<&str, i32> = BTreeMap::new();
    for line in a {
        *count.entry(line).or_default() += 1;
    }
    for line in b {
        *count.entry(line).or_default() -= 1;
    }
    count
        .into_iter()
        .filter(|(_, n)| *n != 0)
        .map(|(line, n)| format!("{n:+} {line}"))
        .collect()
}

fn assert_same(case: &str, switched: &[String], fresh: &[String]) {
    let diff = differences(switched, fresh);
    if std::env::var_os("APPEARANCE_LIVE_REPORT").is_some() {
        println!("== {case}: {} differences", diff.len());
        for line in &diff {
            println!("{line}");
        }
    }
    assert!(
        diff.is_empty(),
        "{case}: the switched window paints otherwise than a fresh one \
         (+ switched only, - fresh only):\n{}",
        diff.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}

fn rundown(folder: &Path) -> PathBuf {
    let path = folder.join("channels.xml");
    let rows: String = (1..=4)
        .map(|channel| still(channel, &format!("Row on channel {channel}")))
        .collect();
    std::fs::write(
        &path,
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>{rows}</items>"),
    )
    .unwrap();
    path
}

/// One process-wide HOME for every window, set before the first.
fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("HOME", home.path());
    std::env::set_var("USERPROFILE", home.path());
    // Windows takes the home folder from the profile, not %USERPROFILE%.
    std::env::set_var("CASPAR_TEST_HOME", home.path());
    for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
        std::env::remove_var(var);
    }
    home
}

// difference: ui/channel-colours-recolour-every-row
// difference: ui/window-follows-database-after-ok
/// One test: the colour caches are process-wide, as the original's statics
/// are, so the cases run one after another.
#[test]
fn appearance_changed_while_running_paints_as_a_fresh_start() {
    let home = home();
    let file = rundown(home.path());

    // Settings opened and closed with nothing changed: the layout rebuilt
    // by OK lands where the first one did.
    {
        let mut window = Window::open(&[], &file);
        window.change_in_settings(|_, _| {});
        let switched = window.picture();
        drop(window);
        let fresh = Window::open(&[], &file).picture();
        assert_same("nothing changed", &switched, &fresh);
    }

    // Font size: the style sheet's font-size, at once.
    {
        let mut window = Window::open(&[("FontSize", "12")], &file);
        window.change_in_settings(|env, _| {
            env.backend.set_config("FontSize", "16");
            env.services.apply_font_size(16);
        });
        let switched = window.picture();
        drop(window);
        let fresh = Window::open(&[("FontSize", "16")], &file).picture();
        assert_same("font size 12 -> 16", &switched, &fresh);
    }

    // Header colours, master and one panel's own.
    {
        let changed = [
            ("CustomizeWidgetHeaders", "true"),
            ("HeaderLineMaster", "#ffcc3300"),
            ("HeaderBlockMaster", "#ff224466"),
            ("HeaderTextMaster", "#ffffee00"),
            ("HeaderLine_Library", "#ff00cc66"),
        ];
        let mut window = Window::open(&[], &file);
        window.change_in_settings(|env, dialog| {
            for (key, value) in changed {
                dialog.write(env, key, value);
            }
        });
        let switched = window.picture();
        drop(window);
        let fresh = Window::open(&changed, &file).picture();
        assert_same("header colours", &switched, &fresh);
    }

    // Channel colours (the sliders) and the button and indicator colours.
    {
        let changed = [
            ("ChannelColorAngle", "90"),
            ("ChannelColorOffset", "30"),
            ("ChannelColorSaturation", "0.9"),
            ("ChannelColorLightness", "0.45"),
            ("PVWButtonColor", "#ff0066ff"),
            ("STEPButtonColor", "#ffff6600"),
            ("ActiveIndicatorColor", "#ff33ff33"),
        ];
        let mut window = Window::open(&[], &file);
        window.change_in_settings(|env, dialog| {
            for (key, value) in &changed[..4] {
                env.backend.set_config(key, value);
            }
            env.services.appearance_changed();
            for (key, value) in &changed[4..] {
                dialog.write(env, key, value);
            }
        });
        let switched = window.picture();
        drop(window);
        let fresh = Window::open(&changed, &file).picture();
        assert_same("channel and button colours", &switched, &fresh);
    }

    // Theme: read when the client starts, as in the C++ client; OK offers a
    // restart, and until then the window keeps the theme it started with.
    {
        let mut window = Window::open(&[("Theme", "Flat")], &file);
        let before = window.picture();
        window.change_in_settings(|env, dialog| dialog.write(env, "Theme", "Light"));
        let switched = window.picture();
        drop(window);
        assert_same("theme Flat -> Light before a restart", &switched, &before);
        // A later reload (Settings > Cancel reads the rundown settings again)
        // keeps the rows in the running theme too.
        let mut window = Window::open(&[("Theme", "Flat")], &file);
        window.change_in_settings(|env, dialog| dialog.write(env, "Theme", "Light"));
        window.cancel_settings();
        let reloaded = window.picture();
        drop(window);
        assert_same(
            "theme Flat -> Light, then Settings > Cancel",
            &reloaded,
            &before,
        );
        let restarted = Window::open(&[("Theme", "Light")], &file).picture();
        assert!(
            !differences(&before, &restarted).is_empty(),
            "Light paints otherwise than Flat once restarted"
        );
    }
    drop(home);
}
