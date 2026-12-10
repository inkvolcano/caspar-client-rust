//! Renders one scene of `tests/visual/media/fixture.txt` with the Rust
//! panels, for comparison with `oracle/visual_media`, which does the same
//! with the C++ client's widgets:
//!
//! ```text
//! cargo run -p caspar-visual-media -- <fixture.txt> <scene> <out.png> [theme]
//! ```
//!
//! Needs a display (Xvfb is fine): see `tests/visual/media/run.sh`.
//!
//! What is the same as the shell: the panels (`LivePanel`, `PreviewPanel`,
//! `AudioLevelsPanel`, `NdiPanelView`, `PresenterOutputDialog`), the theme
//! and fonts (`caspar_ui::theme`), the dock tab around a panel (egui_dock
//! with the theme's dock style; the picture is the tab's body, as the C++
//! picture is the widget without the main window's dock title), and the
//! settings, which are a fresh database's configuration rows as in the C++
//! harness. Servers, thumbnails and OSC are the crate's in-memory stand-ins
//! holding the scene's rows; no server is connected.
#![deny(missing_docs)]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use caspar_db::Database;
use caspar_ndi::{NdiSourceInfo, VideoFrame};
use caspar_panel_ndi::{ConfigStore, NdiBackend, NdiPanelView, ReceiverSettings, RunningReceiver};
use caspar_preview::audio_levels::AudioLevelsPanel;
use caspar_preview::live::LivePanel;
use caspar_preview::loudness_monitor::LoudnessMonitors;
use caspar_preview::media::ffmpeg::FfmpegBackend;
use caspar_preview::media::mock::MockMedia;
use caspar_preview::media::MediaBackend;
use caspar_preview::presenter_output::PresenterOutputDialog;
use caspar_preview::preview::PreviewPanel;
use caspar_preview::services::mock::{MockOsc, Mocks};
use caspar_preview::services::{LibraryItem, OscValue, Services};
use caspar_ui::host::preview::{DbSettings, RunSheet};
use caspar_ui::theme::{self, Theme};
use eframe::egui;

/// One block of the fixture.
#[derive(Default)]
struct Scene {
    panel: String,
    width: f32,
    height: f32,
    config: Vec<(String, String)>,
    /// Name, channels and media folder (relative to the fixture).
    devices: Vec<(String, i32, String)>,
    media: Vec<[String; 3]>,
    select: Option<[String; 3]>,
    /// OSC readings, each with the milliseconds to wait before it.
    levels: Vec<(u64, Vec<i32>)>,
    safe_start: bool,
    ndi_available: bool,
    /// NDI tiles given a source: index, source name, state (connecting,
    /// frame, lost).
    ndi_tiles: Vec<[String; 3]>,
    collapse: bool,
    /// Milliseconds to keep drawing before the picture (a movie's first
    /// frame).
    wait_ms: u64,
}

fn three(rest: &str) -> [String; 3] {
    let mut parts = rest.split('|').map(str::to_string);
    [
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    ]
}

fn read_scene(text: &str, name: &str) -> Option<Scene> {
    let mut scene = None::<Scene>;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        if key == "scene" {
            if scene.is_some() {
                break;
            }
            if rest == name {
                scene = Some(Scene {
                    width: 300.0,
                    height: 188.0,
                    ..Scene::default()
                });
            }
            continue;
        }
        let Some(scene) = scene.as_mut() else {
            continue;
        };
        match key {
            "panel" => scene.panel = rest.to_string(),
            "size" => {
                let mut size = rest.split(' ').filter_map(|v| v.parse().ok());
                scene.width = size.next().unwrap_or(300.0);
                scene.height = size.next().unwrap_or(188.0);
            }
            "config" => {
                let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
                scene.config.push((name.to_string(), value.to_string()));
            }
            "device" => {
                let [name, channels, _] = three(rest);
                scene
                    .devices
                    .push((name, channels.parse().unwrap_or(1), String::new()));
            }
            "media-path" => {
                if let Some(device) = scene.devices.last_mut() {
                    device.2 = rest.to_string();
                }
            }
            "ndi-tile" => scene.ndi_tiles.push(three(rest)),
            "wait" => scene.wait_ms = rest.parse().unwrap_or(0),
            "media" => scene.media.push(three(rest)),
            "select" => scene.select = Some(three(rest)),
            "levels" | "levels-after" => {
                let mut values = rest
                    .split_whitespace()
                    .filter_map(|v| v.parse::<i64>().ok());
                let after = if key == "levels-after" {
                    values.next().unwrap_or(0).max(0) as u64
                } else {
                    0
                };
                scene
                    .levels
                    .push((after, values.map(|v| v as i32).collect()));
            }
            "safe-start" => scene.safe_start = true,
            "ndi-available" => scene.ndi_available = true,
            "collapse" => scene.collapse = true,
            _ => {}
        }
    }
    scene
}

/// NDI as the C++ harness has it: loaded or not, with no sources found yet.
struct SceneNdi {
    available: bool,
}

impl NdiBackend for SceneNdi {
    fn initialize(&mut self) -> bool {
        self.available
    }

    fn sources(&self) -> Vec<NdiSourceInfo> {
        Vec::new()
    }

    fn sources_changed(&mut self) -> bool {
        false
    }

    fn start_receiver(&mut self, _settings: &ReceiverSettings) -> Option<Box<dyn RunningReceiver>> {
        None
    }
}

/// The panel being drawn. One per process, so the sizes do not matter.
#[allow(clippy::large_enum_variant)]
enum Panel {
    Live(LivePanel),
    Preview(PreviewPanel),
    Levels(AudioLevelsPanel),
    Ndi(NdiPanelView),
    Presenter(PresenterOutputDialog),
}

/// What the screenshot callback hands back.
type Shot = Arc<Mutex<Option<Arc<egui::ColorImage>>>>;

struct App {
    panel: Panel,
    db: Arc<Database>,
    dock: egui_dock::DockState<&'static str>,
    theme: Theme,
    out: PathBuf,
    /// Where the panel was drawn, in points, last frame.
    body: egui::Rect,
    /// The panel's size, as the scene and the panel's own height give it.
    width: f32,
    height: f32,
    frames: u32,
    shot: Shot,
    asked: bool,
    /// The OSC stand-in, the meters' filter and the readings still to send.
    osc: Arc<MockOsc>,
    filter: String,
    readings: VecDeque<(u64, Vec<i32>)>,
    last_reading: Instant,
    /// NDI tiles to give a source once the panel has started.
    ndi_tiles: Vec<[String; 3]>,
    /// Space above the dock, so the panel starts on an even point.
    nudge: f32,
    /// The fixture's thumbnail, the NDI tiles' frame.
    frame: Option<image::RgbaImage>,
    /// No picture before this long after the last reading (or the start),
    /// as the C++ harness waits after everything else.
    wait: Duration,
}

struct Viewer<'a> {
    panel: &'a mut Panel,
    db: &'a mut Arc<Database>,
    body: &'a mut egui::Rect,
    height: f32,
}

/// Draws the panel in the top `height` points of `ui`, as the shell's layout
/// gives a panel the height it asks for.
fn draw_in(
    panel: &mut Panel,
    ui: &mut egui::Ui,
    db: &mut Arc<Database>,
    height: f32,
) -> egui::Rect {
    let mut rect = ui.max_rect();
    rect.max.y = rect.min.y + height;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        draw(panel, ui, db)
    });
    rect
}

fn draw(panel: &mut Panel, ui: &mut egui::Ui, db: &mut Arc<Database>) {
    match panel {
        Panel::Live(p) => p.ui(ui),
        Panel::Preview(p) => p.ui(ui),
        Panel::Levels(p) => p.ui(ui),
        Panel::Ndi(p) => {
            p.ui(ui, db as &mut dyn ConfigStore);
        }
        Panel::Presenter(p) => p.ui(ui),
    }
}

impl egui_dock::TabViewer for Viewer<'_> {
    type Tab = &'static str;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::unique(*tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        (*tab).into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _tab: &mut Self::Tab) {
        *self.body = draw_in(self.panel, ui, self.db, self.height);
    }

    fn is_closeable(&self, _tab: &Self::Tab) -> bool {
        false
    }
}

impl App {
    /// One OSC reading for the first server's channel 1, as its subscription
    /// would hear it.
    fn send_reading(&mut self, values: &[i32]) {
        let arguments = values.iter().map(|v| OscValue::Int(*v)).collect();
        self.osc.send(&self.filter, arguments);
        self.last_reading = Instant::now();
    }

    /// The scene's NDI tiles: a source (no receiver starts without the
    /// runtime), then the first frame (the fixture's thumbnail) or a lost
    /// signal, as the receiver would report them.
    fn give_ndi_tiles(&mut self) {
        let Panel::Ndi(view) = &mut self.panel else {
            return;
        };
        let now = Instant::now();
        for [index, name, state] in &self.ndi_tiles {
            let index: usize = index.parse().unwrap_or(0);
            let source = NdiSourceInfo {
                name: name.clone(),
                ..NdiSourceInfo::default()
            };
            view.panel_mut()
                .connect_viewer(index, source, &mut self.db, now);
            let Some(viewer) = view.panel_mut().viewer_mut(index) else {
                continue;
            };
            if state == "frame" || state == "lost" {
                if let Some(image) = &self.frame {
                    // B, G, R, A as the receiver hands frames over.
                    let data = image
                        .pixels()
                        .flat_map(|p| [p[2], p[1], p[0], 255])
                        .collect();
                    let frame = VideoFrame {
                        width: image.width() as usize,
                        height: image.height() as usize,
                        data,
                    };
                    viewer.on_video_frame(frame, now, (0, 0));
                }
            }
            if state == "lost" {
                viewer.on_connection_state_changed(false, now);
            }
        }
    }

    fn write_picture(&self, image: &egui::ColorImage, ppp: f32) {
        let [w, h] = [image.width(), image.height()];
        let rect = self.body;
        let x0 = ((rect.min.x * ppp).round().max(0.0) as usize).min(w);
        let y0 = ((rect.min.y * ppp).round().max(0.0) as usize).min(h);
        let x1 = ((rect.max.x * ppp).round() as usize).clamp(x0, w);
        let y1 = ((rect.max.y * ppp).round() as usize).clamp(y0, h);
        let pixels = image.pixels();
        let mut buffer = image::RgbaImage::new((x1 - x0) as u32, (y1 - y0) as u32);
        for y in y0..y1 {
            for x in x0..x1 {
                let p = pixels[y * w + x];
                buffer.put_pixel(
                    (x - x0) as u32,
                    (y - y0) as u32,
                    image::Rgba([p.r(), p.g(), p.b(), 255]),
                );
            }
        }
        buffer.save(&self.out).expect("write the picture");
        println!("{} {}x{}", self.out.display(), x1 - x0, y1 - y0);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let palette = self.theme.effective_palette();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::color(palette.window)))
            .show(ui, |ui| {
                if let Panel::Presenter(dialog) = &mut self.panel {
                    // A dialog: its own window, no dock around it; the
                    // picture is the window's inside, in the dialog's frame.
                    let mut rect = ui.max_rect();
                    rect.max.y = rect.min.y + self.height;
                    self.body = rect;
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        PresenterOutputDialog::frame(ui.style())
                            .corner_radius(0.0)
                            .stroke(egui::Stroke::NONE)
                            .shadow(egui::Shadow::NONE)
                            .show(ui, |ui| {
                                ui.set_min_size(ui.available_size());
                                dialog.ui(ui);
                            });
                    });
                    return;
                }
                // Qt puts the C++ widget at the picture's origin, a whole
                // (even) logical pixel; Qt rounds what it paints on that grid,
                // so at 250 % a fractional origin here shifts every other
                // meter block by a device pixel. Nudge the dock down so the
                // panel's body starts on an even point.
                ui.add_space(self.nudge);
                let dock_style = palette.dock_style(ui.style());
                let mut viewer = Viewer {
                    panel: &mut self.panel,
                    db: &mut self.db,
                    body: &mut self.body,
                    height: self.height,
                };
                egui_dock::DockArea::new(&mut self.dock)
                    .style(dock_style)
                    .show_close_buttons(false)
                    .show_add_buttons(false)
                    .show_leaf_close_all_buttons(false)
                    .show_leaf_collapse_buttons(false)
                    .show_inside(ui, &mut viewer);
            });

        let taken = self.shot.lock().unwrap().take();
        if let Some(image) = taken {
            self.write_picture(&image, ctx.pixels_per_point());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.frames += 1;
        if self.frames == 2 {
            self.give_ndi_tiles();
        }
        if self.frames == 3 && self.body.is_finite() {
            let top = self.body.min.y - self.nudge;
            self.nudge = (top / 2.0).ceil() * 2.0 - top;
        }
        if let Some((after, _)) = self.readings.front() {
            if self.frames >= 2 && self.last_reading.elapsed() >= Duration::from_millis(*after) {
                let (_, values) = self.readings.pop_front().expect("a reading");
                self.send_reading(&values);
                // A few more frames for the meters to draw it.
                self.frames = self.frames.min(3);
            }
        }
        if self.frames == 2 {
            // The dock's margins take from the window: widen it so the panel
            // gets the scene's width.
            let short = self.width - self.body.width();
            if short.abs() > 0.1 {
                let size = ctx.content_rect().size() + egui::vec2(short, 0.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            }
        }
        // A few frames for layouts that settle over two passes.
        if self.frames >= 8
            && !self.asked
            && self.readings.is_empty()
            && self.last_reading.elapsed() >= self.wait
        {
            self.asked = true;
            let shot = self.shot.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    *shot.lock().unwrap() = Some(image);
                }),
            ));
        }
        ctx.request_repaint();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: caspar-visual-media <fixture.txt> <scene> <out.png> [theme]");
        std::process::exit(2);
    }
    let fixture = PathBuf::from(&args[1]);
    let text = std::fs::read_to_string(&fixture).expect("read the fixture");
    let Some(scene) = read_scene(&text, &args[2]) else {
        eprintln!("no scene {}", args[2]);
        std::process::exit(2);
    };
    let out = PathBuf::from(&args[3]);
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).expect("make the output folder");
    }
    let theme_name = args.get(4).map(String::as_str).unwrap_or("Flat");
    let theme = Theme::from_config(theme_name);

    // A fresh database's configuration, as the C++ harness has.
    let mut db = Arc::new(Database::open(":memory:").expect("open a database"));
    db.initialize().expect("set the database up");
    ConfigStore::set(&mut db, "Theme", theme_name);
    for (name, value) in &scene.config {
        ConfigStore::set(&mut db, name, value);
    }
    let font_px = theme::font_size(&db.get_configuration_by_name("FontSize").value);

    let mocks = Mocks::default();
    // DeviceManager keeps its servers in a QMap: by name.
    let mut devices = scene.devices.clone();
    devices.sort();
    for (name, channels, media_path) in &devices {
        mocks.devices.add(name, *channels, false);
        if !media_path.is_empty() {
            let folder = fixture
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .join(media_path);
            let folder = std::fs::canonicalize(&folder).unwrap_or(folder);
            mocks.devices.update(name, |d| {
                d.model.media_path = folder.to_string_lossy().into_owned();
            });
        }
    }
    let thumbnail =
        std::fs::read(fixture.with_file_name("thumbnail.png")).expect("read the thumbnail");
    let thumbnail = base64::engine::general_purpose::STANDARD.encode(thumbnail);
    for [name, device, _] in &scene.media {
        mocks
            .library
            .thumbnails
            .lock()
            .unwrap()
            .insert((name.clone(), device.clone()), thumbnail.clone());
    }
    let settings: Arc<dyn caspar_preview::services::Settings> = Arc::new(DbSettings(db.clone()));
    let services = Services {
        settings: settings.clone(),
        run_sheet: Arc::new(RunSheet::new(settings)),
        safe_start: scene.safe_start,
        ..mocks.services()
    };

    // A scene with a media folder plays its movie with the real FFmpeg
    // backend, as the window does; the others need no media.
    let media: Arc<dyn MediaBackend> = if devices.iter().any(|d| !d.2.is_empty()) {
        Arc::new(FfmpegBackend::locate())
    } else {
        Arc::new(MockMedia::new())
    };
    let mut panel = match scene.panel.as_str() {
        "live" => Panel::Live(LivePanel::new(services.clone(), media)),
        "preview" => Panel::Preview(PreviewPanel::new(services.clone(), media)),
        "levels" => Panel::Levels(AudioLevelsPanel::new(
            services.clone(),
            Arc::new(LoudnessMonitors::new(services.clone())),
        )),
        "ndi" => Panel::Ndi(NdiPanelView::new(
            Box::new(SceneNdi {
                available: scene.ndi_available,
            }),
            scene.safe_start,
            &db,
        )),
        "presenter" => Panel::Presenter(PresenterOutputDialog::new(services.clone())),
        other => {
            eprintln!("unknown panel {other}");
            std::process::exit(2);
        }
    };

    if let (Some([name, device, kind]), Panel::Preview(p)) = (&scene.select, &mut panel) {
        p.library_item_selected(Some(LibraryItem {
            name: name.clone(),
            kind: kind.clone(),
            device_name: device.clone(),
        }));
    }
    // The first server's channel 1, as its OSC subscription would hear it.
    let filter = mocks
        .osc
        .filters()
        .into_iter()
        .find(|f| f.contains("/channel/1/"))
        .unwrap_or_default();
    // Sent once the panel has been drawn (shown), as the C++ harness sends
    // them after show(): the loudness readout starts listening when shown.
    let readings: VecDeque<_> = scene.levels.iter().cloned().collect();
    assert!(
        readings.is_empty() || !filter.is_empty(),
        "a meter listening on channel 1"
    );
    if scene.collapse {
        match &mut panel {
            Panel::Live(p) => p.toggle_expand_collapse(),
            Panel::Preview(p) => p.toggle_expand_collapse(),
            Panel::Levels(p) => p.toggle_expand_collapse(),
            Panel::Ndi(p) => {
                p.panel_mut().toggle_collapsed(&mut db);
            }
            Panel::Presenter(_) => {}
        }
    }

    // The panel's own fixed height, as the C++ widget's: the shell's layout
    // gives a panel the height it asks for.
    let height = match &panel {
        Panel::Live(p) => p.height(),
        Panel::Preview(p) => p.height(),
        Panel::Levels(p) => p.height(),
        // The layout gives a collapsed panel 25 (`COMPACT_*_HEIGHT`).
        Panel::Ndi(p) if p.panel().is_collapsed() => 25.0,
        _ => scene.height,
    };

    let app = App {
        panel,
        db,
        dock: egui_dock::DockState::new(vec!["Panel"]),
        theme,
        out,
        body: egui::Rect::NOTHING,
        width: scene.width,
        height,
        frames: 0,
        shot: Arc::new(Mutex::new(None)),
        asked: false,
        osc: mocks.osc.clone(),
        filter,
        readings,
        last_reading: Instant::now(),
        ndi_tiles: scene.ndi_tiles.clone(),
        frame: image::open(fixture.with_file_name("thumbnail.png"))
            .ok()
            .map(|i| i.to_rgba8()),
        wait: Duration::from_millis(scene.wait_ms),
        nudge: 0.0,
    };

    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Media visual")
            .with_inner_size([scene.width, height + 60.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Media visual",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            theme::apply(&cc.egui_ctx, theme, font_px);
            Ok(Box::new(app))
        }),
    )
    .expect("run the window");
}
