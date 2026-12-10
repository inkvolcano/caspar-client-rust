//! Renders the Rust Inspector for every top-level item of a rundown file, one
//! PNG per item, for comparison with `oracle/visual_inspector`, which does the
//! same with the C++ client's InspectorWidget:
//!
//! ```text
//! cargo run -p caspar-visual-inspector -- <rundown.xml> <out-dir> [width] [theme] [scenes.txt]
//! ```
//!
//! With a scenes file (`scenes.txt`, read the same way by the C++ harness), its
//! `@sql` lines run on the fresh database first and each scene is one picture:
//! a row selected, several rows selected, a Library row selected, or nothing.
//!
//! Needs a display (Xvfb is fine): see `tests/visual/inspector/run.sh`.
//!
//! What is the same as the shell: the panel (`InspectorPanel`), the theme
//! and fonts (`caspar_ui::theme`), the dock tab around it (egui_dock with the
//! theme's dock style), and the property bridge (`command_props`, which
//! the shell's `Inspected for Command` calls). Lists and formats come from a
//! fresh database, as in the C++ harness, and there are no servers (a fresh
//! C++ database on Linux has none).
//!
//! Every section is expanded (Embedded Transform, Simple Mode and Template
//! Settings start collapsed in both clients), and each picture is cut to the
//! bottom of the last section.
#![deny(missing_docs)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use caspar_commands::rundown_xml::{read_items, ItemData};
use caspar_db::Database;
use caspar_panel_inspector::command_props;
use caspar_panel_inspector::host::{
    DeviceInfo, FormatInfo, InspectorEvent, InspectorHost, ItemId, ItemKind, LibraryItem, ListKind,
    MediaInfo, Pending, Value,
};
use caspar_panel_inspector::panel::{InspectorPanel, SectionId};
use caspar_panel_inspector::section::Selection;
use caspar_ui::theme::{self, Theme};
use eframe::egui;

/// The rundown's top-level rows, as the Inspector's host.
struct Host {
    items: HashMap<ItemId, ItemData>,
    db: Database,
    config: HashMap<String, String>,
}

impl InspectorHost for Host {
    fn kind(&self, item: ItemId) -> Option<ItemKind> {
        self.items.get(&item).map(|d| ItemKind::of(&d.command))
    }

    fn get(&self, item: ItemId, property: &str) -> Value {
        match self.items.get(&item) {
            Some(d) => command_props::get(&d.command, property),
            None => Value::None,
        }
    }

    fn set(&mut self, item: ItemId, property: &str, value: Value) {
        if let Some(d) = self.items.get_mut(&item) {
            command_props::set(&mut d.command, property, &value);
        }
    }

    fn list(&self, list: ListKind) -> Vec<String> {
        let db = &self.db;
        match list {
            ListKind::Tween => db.get_tweens().into_iter().map(|m| m.value).collect(),
            ListKind::Transition => db.get_transitions().into_iter().map(|m| m.value).collect(),
            ListKind::Direction => db.get_directions().into_iter().map(|m| m.value).collect(),
            ListKind::BlendMode => db.get_blend_modes().into_iter().map(|m| m.value).collect(),
            ListKind::Chroma => db.get_chromas().into_iter().map(|m| m.value).collect(),
            ListKind::Format => db.get_formats().into_iter().map(|m| m.name).collect(),
            ListKind::OscOutput => db.get_osc_outputs().into_iter().map(|m| m.name).collect(),
            // Every server, as deviceAdded fills the combo box (no shadows).
            ListKind::Device => db
                .get_devices()
                .into_iter()
                .filter(|d| d.shadow != "Yes")
                .map(|d| d.name)
                .collect(),
        }
    }

    fn config(&self, name: &str) -> String {
        match self.config.get(name) {
            Some(value) => value.clone(),
            None => self.db.get_configuration_by_name(name).value,
        }
    }

    fn set_config(&mut self, name: &str, value: &str) {
        self.config.insert(name.into(), value.into());
    }

    fn device(&self, name: &str) -> Option<DeviceInfo> {
        self.db.get_devices().into_iter().find(|d| d.name == name)
    }

    /// What the C++ harness shows: the scanner (port 8000, a fresh
    /// database's casparcg.config default) does not answer, as no server runs.
    fn media_info(
        &mut self,
        device: &str,
        _name: &str,
        _still: bool,
    ) -> Pending<Option<MediaInfo>> {
        Pending::Ready(self.device(device).map(|d| MediaInfo {
            text: format!("The scanner on {}:8000 did not answer", d.address),
            known: false,
        }))
    }

    fn library_names(&self, device_id: i32, kind: &str) -> Vec<String> {
        self.db
            .get_library_by_device_id(device_id)
            .into_iter()
            .filter(|m| m.r#type == kind)
            .map(|m| m.name)
            .collect()
    }

    fn format(&self, name: &str) -> FormatInfo {
        self.db.get_format(name)
    }

    fn emit(&mut self, _event: InspectorEvent) {}
}

/// What the screenshot callback hands back.
type Shot = Arc<Mutex<Option<Arc<egui::ColorImage>>>>;

/// What one picture shows.
enum Scene {
    /// These rows selected (indexes into `order`); the first is shown.
    Select(Vec<usize>),
    /// A Library row with this row's type, name and server selected.
    Library(usize),
    /// Nothing selected.
    Empty,
}

struct App {
    host: Host,
    /// The pictures to take, with their file names (without the number).
    scenes: Vec<(String, Scene)>,
    panel: InspectorPanel,
    dock: egui_dock::DockState<&'static str>,
    order: Vec<ItemId>,
    out: PathBuf,
    theme: Theme,
    /// The row being shown (index into `order`), and frames since selecting it.
    index: usize,
    frames: u32,
    shot: Shot,
    asked: bool,
}

struct Viewer<'a> {
    panel: &'a mut InspectorPanel,
    host: &'a mut Host,
    dock_style: &'a egui_dock::Style,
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
        // As the shell does: the panel's ≡ goes in the tab bar's corner.
        let bar = caspar_ui::panels::tab_bar_above(ui, self.dock_style);
        caspar_ui::widgets::in_tab(ui, bar, |ui| self.panel.ui(ui, self.host));
    }

    fn is_closeable(&self, _tab: &Self::Tab) -> bool {
        false
    }
}

impl App {
    fn library(&self, row: usize) -> LibraryItem {
        let data = &self.host.items[&self.order[row]];
        LibraryItem {
            label: data.label.clone(),
            name: data.name.clone(),
            device_name: data.device_name.clone(),
            r#type: data.item_type.clone(),
            ..LibraryItem::default()
        }
    }

    fn select(&mut self) {
        match &self.scenes[self.index].1 {
            Scene::Select(rows) => {
                let id = self.order[rows[0]];
                let data = &self.host.items[&id];
                let selection = Selection {
                    item: id,
                    kind: ItemKind::of(&data.command),
                    library: self.library(rows[0]),
                    all: rows.iter().map(|r| self.order[*r]).collect(),
                };
                self.panel
                    .rundown_item_selected(&mut self.host, Some(selection));
            }
            Scene::Library(row) => {
                let library = LibraryItem {
                    label: self.library(*row).name,
                    ..self.library(*row)
                };
                self.panel.library_item_selected(&mut self.host, &library);
            }
            Scene::Empty => self.panel.empty_rundown(&mut self.host),
        }
        self.frames = 0;
        self.asked = false;
    }

    fn write_picture(&self, image: &egui::ColorImage) {
        let [w, h] = [image.width(), image.height()];
        let pixels = image.pixels();
        // Cut below the last section: the rows at the bottom that look like
        // the empty row near the window's bottom edge are not part of it.
        let row = |y: usize| &pixels[y * w..(y + 1) * w];
        // A row well below every page (the window is far taller than the
        // tallest), clear of whatever the window's bottom edge draws.
        let probe = h - h / 20;
        let empty = row(probe);
        let mut bottom = probe;
        while bottom > 1 && row(bottom - 1) == empty {
            bottom -= 1;
        }
        let bottom = (bottom + 2).min(h);
        let mut buffer = image::RgbaImage::new(w as u32, bottom as u32);
        for y in 0..bottom {
            for x in 0..w {
                let p = pixels[y * w + x];
                buffer.put_pixel(x as u32, y as u32, image::Rgba([p.r(), p.g(), p.b(), 255]));
            }
        }
        let file = self.out.join(format!(
            "{:02}-{}.png",
            self.index + 1,
            self.scenes[self.index].0
        ));
        buffer.save(&file).expect("write the picture");
        println!("{} {}", file.display(), bottom);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let palette = self.theme.effective_palette();
        let dock_style = palette.dock_style(ui.style());
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::color(palette.window)))
            .show(ui, |ui| {
                let mut viewer = Viewer {
                    panel: &mut self.panel,
                    host: &mut self.host,
                    dock_style: &dock_style,
                };
                egui_dock::DockArea::new(&mut self.dock)
                    .style(dock_style.clone())
                    .show_close_buttons(false)
                    .show_add_buttons(false)
                    .show_leaf_close_all_buttons(false)
                    .show_leaf_collapse_buttons(false)
                    .show_inside(ui, &mut viewer);
            });

        let taken = self.shot.lock().unwrap().take();
        if let Some(image) = taken {
            self.write_picture(&image);
            self.index += 1;
            if self.index == self.scenes.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.select();
        } else {
            self.frames += 1;
            // A few frames for layouts that settle over two passes.
            if self.frames >= 4 && !self.asked {
                self.asked = true;
                let shot = self.shot.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                    egui::ScreenshotCallback::new(move |image| {
                        *shot.lock().unwrap() = Some(image);
                    }),
                ));
            }
        }
        ctx.request_repaint();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: caspar-visual-inspector <rundown.xml> <out-dir> [width] [theme]");
        std::process::exit(2);
    }
    let xml = caspar_commands::rundown_file::read_text(
        &std::fs::read(&args[1]).expect("read the rundown"),
    );
    let out = PathBuf::from(&args[2]);
    std::fs::create_dir_all(&out).expect("make the output folder");
    let width: f32 = args.get(3).and_then(|w| w.parse().ok()).unwrap_or(360.0);
    // Tall enough for the tallest page; at 250 % less, to stay in a GL texture.
    let height: f32 = std::env::var("HEIGHT")
        .ok()
        .and_then(|h| h.parse().ok())
        .unwrap_or(4000.0);
    let theme = Theme::from_config(args.get(4).map(String::as_str).unwrap_or("Flat"));

    let scenes_text = args
        .get(5)
        .map(|p| std::fs::read_to_string(p).expect("read the scenes"));
    let read = read_items(&xml);
    let mut items = HashMap::new();
    let mut order = Vec::new();
    for (i, data) in read.items.into_iter().enumerate() {
        let id = i as ItemId + 1;
        order.push(id);
        items.insert(id, data);
    }

    let db = Database::open(":memory:").expect("open a database");
    db.initialize().expect("set the database up");
    let mut scenes = Vec::new();
    match &scenes_text {
        None => {
            for (i, id) in order.iter().enumerate() {
                let name = items[id].item_type.to_lowercase();
                scenes.push((name, Scene::Select(vec![i])));
            }
        }
        Some(text) => {
            for line in text.lines() {
                if let Some(sql) = line.strip_prefix("@sql ") {
                    db.with_connection(|c| c.execute_batch(sql))
                        .expect("run the scene SQL");
                } else if !line.trim().is_empty() && !line.starts_with('#') {
                    let (name, action) = line.split_once('|').expect("<name> | <action>");
                    let mut words = action.split_whitespace();
                    let rows = |w: Option<&str>| -> Vec<usize> {
                        w.unwrap_or_default()
                            .split(',')
                            .map(|n| n.parse::<usize>().expect("a row number") - 1)
                            .collect()
                    };
                    let scene = match words.next() {
                        Some("empty") => Scene::Empty,
                        Some("library") => Scene::Library(rows(words.next())[0]),
                        Some("select") => Scene::Select(rows(words.next())),
                        other => panic!("unknown scene action {other:?}"),
                    };
                    scenes.push((name.trim().to_string(), scene));
                }
            }
        }
    }
    let font_px = theme::font_size(&db.get_configuration_by_name("FontSize").value);

    let mut panel = InspectorPanel::new();
    panel.set_colors(caspar_ui::host::inspector::inspector_colors(theme));
    // Expanded like the C++ harness's expandAll().
    for id in [
        SectionId::SimpleMode,
        SectionId::EmbeddedTransform,
        SectionId::TemplateSettings,
    ] {
        panel.toggle_section(id);
    }

    let mut app = App {
        scenes,
        host: Host {
            items,
            db,
            config: HashMap::new(),
        },
        panel,
        dock: egui_dock::DockState::new(vec!["Inspector"]),
        order,
        out,
        theme,
        index: 0,
        frames: 0,
        shot: Arc::new(Mutex::new(None)),
        asked: false,
    };
    app.select();

    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Inspector visual")
            .with_inner_size([width, height]),
        ..Default::default()
    };
    eframe::run_native(
        "Inspector visual",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            theme::apply(&cc.egui_ctx, theme, font_px);
            Ok(Box::new(app))
        }),
    )
    .expect("run the window");
}
