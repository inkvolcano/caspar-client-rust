//! The Open Rundown from URL dialog in a window.
//!
//!     cargo run -p caspar-panel-rundown --example open_from_url [REPOSITORY_URL]
//!
//! With no URL, a local server serves a small listing (the `RundownRepository`
//! setting would name the real one). The chosen path is printed on close.

use std::io::{Read, Write};

use caspar_panel_rundown::open_from_url::{DialogResult, OpenRundownFromUrlDialog, DEFAULT_SIZE};

fn local_listing() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let body = format!(
        "{base}/news/Morning%20Show.xml\n{base}/news/Evening.xml\n{base}/sport/Matchday.xml\n"
    );
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    format!("{base}/listing")
}

struct App {
    dialog: OpenRundownFromUrlDialog,
    _runtime: tokio::runtime::Runtime,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if let Some(result) = self.dialog.ui(ui.ctx()) {
            match result {
                DialogResult::Accepted => println!("accepted: {:?}", self.dialog.path()),
                DialogResult::Rejected => println!("rejected"),
            }
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn main() -> eframe::Result {
    let url = std::env::args().nth(1).unwrap_or_else(local_listing);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(1)
        .build()
        .unwrap();
    let dialog = OpenRundownFromUrlDialog::open(url, runtime.handle());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([DEFAULT_SIZE[0] + 40.0, DEFAULT_SIZE[1] + 40.0]),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Open Rundown from URL",
        options,
        Box::new(|_| {
            Ok(Box::new(App {
                dialog,
                _runtime: runtime,
            }))
        }),
    )
}
