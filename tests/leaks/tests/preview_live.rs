//! The Live panel on the real FFmpeg backend: a thousand times, connect to
//! a server channel's stream, draw the panel while the transport stream
//! arrives over UDP (the server's x264 settings, sent from this process so
//! no sender process is counted), then disconnect. Every tenth time the
//! panel waits for pictures to be on screen, so the decoder, its threads
//! and the picture's texture are all made and given back; the other times
//! it disconnects while the decoder is starting, which is when a stop
//! has the most to tidy up.
//!
//! Needs `ffmpeg` on the machine (the decoder is a child process); where it
//! is missing the test says so and passes.

use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_leaks::window::Screen;
use caspar_leaks::{cycle, cycles, Limits, Scenario};
use caspar_preview::live::LivePanel;
use caspar_preview::media::ffmpeg::FfmpegBackend;
use caspar_preview::services::mock::{MockSettings, Mocks};

/// A short clip as the server streams it: x264 ultrafast, zero latency,
/// headers every 25 frames.
fn make_clip(ffmpeg: &Path, folder: &Path) -> Option<PathBuf> {
    let path = folder.join("live.ts");
    let x264 = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("libx264"))
        .unwrap_or(false);
    let codec: &[&str] = if x264 {
        &[
            "-c:v",
            "libx264",
            "-tune",
            "zerolatency",
            "-preset",
            "ultrafast",
            "-x264-params",
            "repeat-headers=1",
            "-g",
            "25",
            "-pix_fmt",
            "yuv420p",
        ]
    } else {
        &["-c:v", "mpeg2video", "-g", "25"]
    };
    let status = Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg("testsrc2=size=288x162:rate=25")
        .args(["-t", "4"])
        .args(codec)
        .args(["-f", "mpegts"])
        .arg(&path)
        .stdin(Stdio::null())
        .status()
        .ok()?;
    status.success().then_some(path)
}

/// Sends the clip over and over, in 1316-byte datagrams at about real
/// time, to whatever port `port` holds (0: nowhere).
fn send_forever(clip: Vec<u8>, port: Arc<AtomicU16>, stop: Arc<AtomicBool>) {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("a sending socket");
    // Four seconds of stream: spread its datagrams over four seconds.
    let datagrams = clip.len().div_ceil(1316).max(1);
    let gap = Duration::from_secs(4) / datagrams as u32;
    while !stop.load(Ordering::Relaxed) {
        for chunk in clip.chunks(1316) {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let to = port.load(Ordering::Relaxed);
            if to != 0 {
                // Nobody listening between cycles: the error is expected.
                let _ = socket.send_to(chunk, ("127.0.0.1", to));
            }
            std::thread::sleep(gap);
        }
    }
}

struct Live {
    screen: Screen,
    panel: LivePanel,
    mocks: Mocks,
}

impl Live {
    fn draw(&mut self) {
        let panel = &mut self.panel;
        self.screen.run(Vec::new(), |ui| {
            eframe::egui::CentralPanel::default().show(ui, |ui| panel.ui(ui));
        });
    }
}

impl Scenario for Live {
    fn cycle(&mut self, n: usize) {
        let entry = self.panel.stream_entries().remove(0);
        self.panel.connect(&entry);
        if n.is_multiple_of(10) {
            let started = Instant::now();
            loop {
                self.draw();
                if self.panel.is_playing() && self.screen.textures() > 1 {
                    break;
                }
                assert!(
                    started.elapsed() < Duration::from_secs(15),
                    "cycle {n}: no picture ({:?})",
                    self.panel.error()
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        } else {
            for _ in 0..3 {
                self.draw();
                std::thread::sleep(Duration::from_millis(15));
            }
        }
        self.panel.disconnect_stream();
        self.draw();
        // ADD STREAM / REMOVE STREAM, which a real server connection sends
        // and forgets; the mock keeps them for tests to read.
        assert_eq!(self.mocks.devices.take_sent().len(), 2, "cycle {n}");
    }

    fn settle(&mut self) -> Option<usize> {
        self.draw();
        self.draw();
        Some(self.screen.textures())
    }
}

#[test]
fn connecting_and_disconnecting_the_live_stream_gives_everything_back() {
    let backend = FfmpegBackend::locate();
    if !backend.is_available() {
        eprintln!("skipped: no ffmpeg on this machine");
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let clip = make_clip(&backend.ffmpeg, folder.path()).expect("ffmpeg made the clip");
    let clip = std::fs::read(clip).unwrap();

    let port = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mocks = Mocks {
        settings: Arc::new(MockSettings::with(&[
            ("StreamPort", &port.to_string()),
            ("NetworkCache", "300"),
            ("DisableAudioInStream", "true"),
        ])),
        ..Mocks::default()
    };
    mocks.devices.add("main", 1, true);
    let target = Arc::new(AtomicU16::new(port));
    let stop = Arc::new(AtomicBool::new(false));
    let sender = {
        let (target, stop) = (target.clone(), stop.clone());
        std::thread::spawn(move || send_forever(clip, target, stop))
    };

    let mut scenario = Live {
        screen: Screen::default(),
        panel: LivePanel::new(mocks.services(), Arc::new(backend)),
        mocks,
    };
    // The sender thread is part of the test, not of the client: it is up
    // before the warm-up and stays until the end.
    let report = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        cycle(
            "preview-live-stream",
            cycles(),
            Limits::default(),
            &mut scenario,
        )
    }));
    stop.store(true, Ordering::Relaxed);
    sender.join().unwrap();
    if let Err(panic) = report {
        std::panic::resume_unwind(panic);
    }
}
