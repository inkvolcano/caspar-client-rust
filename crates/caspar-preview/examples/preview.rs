//! The panels of this crate in one window, on mock data: no server, no
//! database.
//!
//! ```text
//! cargo run -p caspar-preview --example preview
//! cargo run -p caspar-preview --example preview -- /path/to/media-folder
//! cargo run -p caspar-preview --example preview -- --connect
//! cargo run -p caspar-preview --example preview -- /path/to/media-folder --select=CLIP --autoplay
//! ```
//!
//! With a folder, the Preview panel leaves legacy mode and opens the stills,
//! clips and `.html` templates in it through FFmpeg (and, built with
//! `--features webview`, the system web view). Without one it shows generated
//! thumbnails. With `--connect` (or "Connect to" in its menu) the Live panel
//! listens on UDP 9250 when FFmpeg is installed:
//! `ffmpeg -re -f lavfi -i testsrc2 -f mpegts udp://127.0.0.1:9250` feeds it.

use caspar_preview::audio_levels::AudioLevelsPanel;
use caspar_preview::live::LivePanel;
use caspar_preview::loudness_monitor::LoudnessMonitors;
use caspar_preview::media::ffmpeg::FfmpegBackend;
use caspar_preview::media::mock::MockMedia;
use caspar_preview::media::MediaBackend;
use caspar_preview::presenter_output::PresenterOutputDialog;
use caspar_preview::preview::PreviewPanel;
use caspar_preview::services::mock::Mocks;
use caspar_preview::services::{LibraryItem, OscValue, RunSheetServer, Settings};
use std::sync::Arc;

struct Example {
    mocks: Mocks,
    preview: PreviewPanel,
    live: LivePanel,
    levels: AudioLevelsPanel,
    presenter: Option<PresenterOutputDialog>,
    items: Vec<LibraryItem>,
    selected: usize,
    started: std::time::Instant,
    #[cfg(feature = "webview")]
    view_tried: bool,
}

fn thumbnail(hue: u8) -> String {
    use base64::Engine;
    let picture = image::RgbaImage::from_fn(256, 144, |x, y| {
        let bar = (x / 32) as u8;
        image::Rgba([
            bar.wrapping_mul(36).wrapping_add(hue),
            (y as u8).wrapping_mul(2),
            255 - bar * 30,
            255,
        ])
    });
    let mut bytes = Vec::new();
    picture
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .expect("a PNG in memory");
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn items_in(folder: &std::path::Path) -> Vec<LibraryItem> {
    let mut items = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let (Some(stem), Some(ext)) = (path.file_stem(), path.extension()) else {
            continue;
        };
        let ext = format!(".{}", ext.to_string_lossy().to_lowercase());
        let kind = if caspar_preview::preview::files::VIDEO_EXTENSIONS.contains(&ext.as_str()) {
            "MOVIE"
        } else if caspar_preview::preview::files::IMAGE_EXTENSIONS.contains(&ext.as_str()) {
            "STILL"
        } else if caspar_preview::preview::files::TEMPLATE_EXTENSIONS.contains(&ext.as_str()) {
            "TEMPLATE"
        } else {
            continue;
        };
        items.push(LibraryItem {
            name: stem.to_string_lossy().into_owned(),
            kind: kind.to_string(),
            device_name: "Main".to_string(),
        });
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

impl Example {
    fn new(folder: Option<String>) -> Self {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks.run_sheet.set_enabled(false);

        let ffmpeg = FfmpegBackend::locate();
        let media: Arc<dyn MediaBackend> = if ffmpeg.is_available() {
            Arc::new(ffmpeg)
        } else {
            Arc::new(MockMedia::new())
        };

        let items = match &folder {
            Some(folder) => {
                mocks.devices.update("Main", |d| {
                    d.model.media_path = folder.clone();
                    d.model.template_path = folder.clone();
                });
                for (key, value) in [
                    ("PreviewLegacyMode", "false"),
                    ("PreviewShowStills", "true"),
                    ("PreviewShowMovies", "true"),
                    ("PreviewAudioMeters", "true"),
                    ("PreviewTemplates", "true"),
                ] {
                    mocks.settings.set(key, value);
                }
                items_in(std::path::Path::new(folder))
            }
            None => {
                let names = ["AMB", "GO1080P25", "LOWER-THIRD"];
                for (i, name) in names.iter().enumerate() {
                    mocks.library.thumbnails.lock().unwrap().insert(
                        (name.to_string(), "Main".to_string()),
                        thumbnail(i as u8 * 80),
                    );
                }
                names
                    .iter()
                    .map(|name| LibraryItem {
                        name: name.to_string(),
                        kind: "MOVIE".to_string(),
                        device_name: "Main".to_string(),
                    })
                    .collect()
            }
        };

        let services = mocks.services();
        let monitors = Arc::new(LoudnessMonitors::new(services.clone()));
        let mut preview = PreviewPanel::new(services.clone(), media.clone());
        preview.library_item_selected(items.first().cloned());
        Self {
            preview,
            live: LivePanel::new(services.clone(), media),
            levels: AudioLevelsPanel::new(services, monitors),
            presenter: None,
            items,
            selected: 0,
            started: std::time::Instant::now(),
            mocks,
            #[cfg(feature = "webview")]
            view_tried: false,
        }
    }

    /// What a server playing programme would send: eight peaks that move.
    fn feed_meters(&self) {
        let t = self.started.elapsed().as_secs_f64();
        let peaks: Vec<OscValue> = (0..8)
            .map(|i| {
                let db =
                    -30.0 + 24.0 * (t * (0.7 + i as f64 * 0.13) + i as f64).sin() - i as f64 * 2.0;
                OscValue::Int((10f64.powf(db / 20.0) * f64::from(i32::MAX)) as i32)
            })
            .collect();
        self.mocks
            .osc
            .send("127.0.0.1/channel/1/mixer/audio/volume", peaks);
    }
}

impl eframe::App for Example {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(feature = "webview")]
        if !self.view_tried {
            self.view_tried = true;
            match caspar_preview::preview::template_view::WryTemplateView::new(_frame, None) {
                Ok(view) => self.preview.set_template_view(Box::new(view)),
                Err(error) => eprintln!("no web view: {error}"),
            }
        }
        self.feed_meters();

        egui::Panel::left("library")
            .default_size(170.0)
            .show(ui, |ui| {
                ui.heading("Library");
                for (index, item) in self.items.clone().into_iter().enumerate() {
                    let label = format!("{}  ({})", item.name, item.kind.to_lowercase());
                    if ui.selectable_label(index == self.selected, label).clicked() {
                        self.selected = index;
                        self.preview.library_item_selected(Some(item));
                    }
                }
                ui.separator();
                if ui.button("Presenter View On A Channel").clicked() {
                    self.presenter = Some(PresenterOutputDialog::new(self.mocks.services()));
                }
            });

        egui::CentralPanel::default().show(ui, |ui| {
            let width = ui.available_width();
            ui.allocate_ui(egui::vec2(width, self.levels.height()), |ui| {
                self.levels.ui(ui)
            });
            ui.separator();
            ui.columns(2, |columns| {
                let height = columns[0].available_height().min(320.0);
                let size = egui::vec2(
                    columns[0].available_width(),
                    if self.preview.is_collapsed() {
                        25.0
                    } else {
                        height
                    },
                );
                columns[0].allocate_ui(size, |ui| self.preview.ui(ui));
                let size = egui::vec2(
                    columns[1].available_width(),
                    if self.live.is_collapsed() {
                        25.0
                    } else {
                        height
                    },
                );
                columns[1].allocate_ui(size, |ui| self.live.ui(ui));
            });
        });

        if let Some(dialog) = &mut self.presenter {
            if !dialog.show(ui.ctx()) {
                self.presenter = None;
            }
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(40));
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let connect = args.iter().any(|a| a == "--connect");
    let autoplay = args.iter().any(|a| a == "--autoplay");
    let select = args
        .iter()
        .find_map(|a| a.strip_prefix("--select=").map(str::to_string));
    let folder = args.iter().find(|a| !a.starts_with("--")).cloned();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 560.0])
            .with_title("caspar-preview"),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "caspar-preview",
        options,
        Box::new(move |_| {
            let mut example = Example::new(folder);
            if autoplay {
                example.mocks.settings.set("PreviewAutoPlayVideo", "true");
            }
            if let Some(index) =
                select.and_then(|name| example.items.iter().position(|i| i.name == name))
            {
                example.selected = index;
                example
                    .preview
                    .library_item_selected(Some(example.items[index].clone()));
            }
            if connect {
                // As picking "Device: Main, Channel: 1 (Fill)" from the Live menu.
                let entry = example.live.stream_entries()[0].clone();
                example.live.connect(&entry);
            }
            Ok(Box::new(example))
        }),
    )
}
