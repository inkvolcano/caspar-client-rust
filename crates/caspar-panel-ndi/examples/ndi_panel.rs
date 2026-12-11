//! The NDI panel on its own, fed by a fake NDI that finds three sources and
//! sends moving colour bars, to look at the grid without a runtime or a
//! network:
//!
//! ```text
//! cargo run -p caspar-panel-ndi --example ndi_panel -- NdiOutputCount=4
//! cargo run -p caspar-panel-ndi --example ndi_panel -- --real     # the real runtime
//! ```

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use caspar_ndi::{NdiSourceInfo, ReceiverControls, ReceiverEvent, VideoFrame};
use caspar_panel_ndi::{
    ManagerBackend, NdiBackend, NdiPanelView, ReceiverSettings, RunningReceiver,
};

struct BarsReceiver {
    controls: Arc<ReceiverControls>,
    events: mpsc::Receiver<ReceiverEvent>,
    stop: Arc<AtomicBool>,
}

impl RunningReceiver for BarsReceiver {
    fn controls(&self) -> &ReceiverControls {
        &self.controls
    }

    fn poll(&mut self) -> Vec<ReceiverEvent> {
        self.events.try_iter().collect()
    }
}

impl Drop for BarsReceiver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

struct Bars {
    sources: Vec<NdiSourceInfo>,
    announced: bool,
}

impl NdiBackend for Bars {
    fn initialize(&mut self) -> bool {
        true
    }

    fn sources(&self) -> Vec<NdiSourceInfo> {
        self.sources.clone()
    }

    fn sources_changed(&mut self) -> bool {
        !std::mem::replace(&mut self.announced, true)
    }

    fn start_receiver(&mut self, settings: &ReceiverSettings) -> Option<Box<dyn RunningReceiver>> {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let seed = settings.source.name.len();
        std::thread::spawn(move || {
            let (w, h) = (320usize, 180usize);
            let mut t = 0usize;
            while !worker_stop.load(Ordering::SeqCst) {
                let mut data = vec![0u8; w * h * 4];
                for y in 0..h {
                    for x in 0..w {
                        let bar = ((x + t * 2 + seed * 17) / 40) % 8;
                        let px = &mut data[(y * w + x) * 4..][..4];
                        px[0] = if bar & 1 != 0 { 200 } else { 30 };
                        px[1] = if bar & 2 != 0 { 200 } else { 30 };
                        px[2] = if bar & 4 != 0 { 200 } else { 30 };
                        px[3] = 255;
                    }
                }
                if tx
                    .send(ReceiverEvent::VideoFrame(VideoFrame {
                        width: w,
                        height: h,
                        data,
                    }))
                    .is_err()
                {
                    break;
                }
                t += 1;
                std::thread::sleep(Duration::from_millis(40));
            }
        });
        Some(Box::new(BarsReceiver {
            controls: Arc::new(ReceiverControls::default()),
            events: rx,
            stop,
        }))
    }
}

fn main() -> eframe::Result {
    let mut config: BTreeMap<String, String> = BTreeMap::new();
    let mut real = false;
    for arg in std::env::args().skip(1) {
        if arg == "--real" {
            real = true;
        } else if let Some((name, value)) = arg.split_once('=') {
            config.insert(name.into(), value.into());
        }
    }
    if !real && !config.contains_key("NdiOutputConfig") {
        config.insert(
            "NdiOutputConfig".into(),
            r#"[{"muted":false,"source":"STUDIO (Camera 1)"},{"muted":true,"source":"STUDIO (Camera 2)"},{"muted":false,"source":"GFX (Program)"}]"#.into(),
        );
    }
    let backend: Box<dyn NdiBackend> = if real {
        Box::new(ManagerBackend::new())
    } else {
        Box::new(Bars {
            sources: ["STUDIO (Camera 1)", "STUDIO (Camera 2)", "GFX (Program)"]
                .into_iter()
                .map(NdiSourceInfo::new)
                .collect(),
            announced: false,
        })
    };
    let mut view = NdiPanelView::new(backend, false, &config);
    eframe::run_ui_native(
        "NDI panel",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default().with_inner_size([640.0, 400.0]),
            // glow, as the visual parity pictures expect: with wgpu also
            // enabled, eframe would default to wgpu (docs/software-rendering.md).
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        move |ui, _frame| {
            eframe::egui::CentralPanel::default().show(ui, |ui| {
                view.ui(ui, &mut config);
            });
        },
    )
}
