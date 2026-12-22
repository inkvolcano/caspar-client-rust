//! The stage the picture tests play on: the client's engine, the server's
//! answers, and pictures and recordings of channel 1.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_amcp::notify::DeviceEvent;
use caspar_commands::transform::BLEND_NAMES;
use caspar_commands::TransformData;
use caspar_core::interfaces::SharedDevice;
use caspar_core::Subscription;
use caspar_onair::{CoreEnv, CoreHost, Event, OnAir, ReportLink, SharedTakes};
use caspar_osc::ReportSubscription;
use caspar_playout::Take;
use caspar_rundown::{ActionSource, CommandRundown, PlayoutType};

use super::*;

pub fn only(set: impl FnOnce(&mut TransformData)) -> TransformData {
    let mut t = TransformData::default();
    set(&mut t);
    t
}

/// The client, the server and what is on it.
pub struct Stage {
    pub probe: Probe,
    pub client: Client,
    pub device: SharedDevice,
    snaps: PathBuf,
    taken: usize,
}

impl Stage {
    pub async fn set() -> Stage {
        let mut probe = Probe::connect().await;
        probe.reset().await;
        let client = Client::start(&[]).await;
        let device = client.devices.device_by_name(SERVER).expect("the server");
        let work = std::env::var_os("CASPAR_WORK")
            .expect("CASPAR_WORK names the folder start.sh ran the server in");
        let snaps = PathBuf::from(work).join("media/snaps");
        std::fs::create_dir_all(&snaps).unwrap();
        Stage {
            probe,
            client,
            device,
            snaps,
            taken: 0,
        }
    }

    pub async fn strike(mut self) {
        self.probe.reset().await;
        let _ = std::fs::remove_dir_all(&self.snaps);
        self.client.stop();
    }

    /// An empty stage where every layer has odd mixer values, as after other
    /// items.
    pub async fn dirty(&mut self) {
        self.probe.reset().await;
        for layer in ["1-9", "1-10", "1-11", "2-10"] {
            for value in [
                "FILL 0.3 0.1 0.6 0.7",
                "CLIP 0.05 0.05 0.8 0.85",
                "CROP 0.1 0.15 0.9 0.95",
                "ANCHOR 0.3 0.4",
                "ROTATION 12",
                "PERSPECTIVE 0.1 0 0.9 0 1 0.9 0 1",
                "OPACITY 0.9",
                "BRIGHTNESS 0.8",
                "CONTRAST 0.7",
                "SATURATION 0.6",
                "VOLUME 0.45",
                "LEVELS 0.1 0.9 1.2 0.1 0.8",
                "BLEND Screen",
            ] {
                self.probe.ok(&format!("MIXER {layer} {value}")).await;
            }
        }
    }

    /// Plays every row of the rundown's group from the top and waits until
    /// the server has answered all of it. Gives back what was sent, and what
    /// the server refused.
    pub async fn play(&mut self, rundown: CommandRundown) -> (Vec<String>, Vec<String>) {
        let rows = {
            let tree = rundown.tree();
            tree.children(Some(tree.top_level()[0])).to_vec()
        };
        let mut replies = self.device.subscribe();
        let env = CoreEnv::new(
            Arc::clone(&self.client.database),
            self.client.devices.clone(),
        );
        let host = CoreHost::new(env.clone(), Arc::clone(&self.client.events));
        let (on_air, mut events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));
        for row in rows {
            on_air.execute(PlayoutType::Play, ActionSource::KeyPress, Some(row), false);
        }
        let mut sent = Vec::new();
        let mut refused = Vec::new();
        let mut answered = 0;
        within("the server's replies", 10, async {
            while sent.is_empty() || answered < sent.len() {
                tokio::time::sleep(Duration::from_millis(5)).await;
                while let Ok(event) = events.try_recv() {
                    if let Event::Send { command, .. } = event {
                        sent.push(command);
                    }
                }
                take(&mut replies, |event| match event {
                    DeviceEvent::Received(_) => answered += 1,
                    DeviceEvent::CommandFailed { line, .. } => refused.push(line),
                    _ => {}
                });
            }
        })
        .await;
        (sent, refused)
    }

    pub async fn number(&mut self, layer: &str, property: &str) -> f32 {
        self.values(layer, property).await[0]
    }

    pub async fn values(&mut self, layer: &str, property: &str) -> Vec<f32> {
        let reply = self.probe.ok(&format!("MIXER {layer} {property}")).await;
        reply
            .data
            .split_whitespace()
            .map(|n| n.parse().unwrap_or_else(|_| panic!("{property}: {n}")))
            .collect()
    }

    /// Everything the mixer says about a layer.
    pub async fn mixer(&mut self, layer: &str) -> Vec<(&'static str, Vec<f32>)> {
        let mut all = Vec::new();
        for property in [
            "FILL",
            "CLIP",
            "CROP",
            "ANCHOR",
            "ROTATION",
            "PERSPECTIVE",
            "OPACITY",
            "BRIGHTNESS",
            "CONTRAST",
            "SATURATION",
            "VOLUME",
            "LEVELS",
            "KEYER",
        ] {
            all.push((property, self.values(layer, property).await));
        }
        let blend = self.blend(layer).await;
        let index = BLEND_NAMES
            .iter()
            .position(|name| name.eq_ignore_ascii_case(&blend));
        all.push(("BLEND", vec![index.map_or(-1.0, |i| i as f32)]));
        all
    }

    pub async fn blend(&mut self, layer: &str) -> String {
        let reply = self.probe.ok(&format!("MIXER {layer} BLEND")).await;
        reply.data.trim().replace('_', "")
    }

    /// A picture of channel 1 as it is now.
    pub async fn picture(&mut self) -> image::RgbaImage {
        self.taken += 1;
        let name = format!("{}-{}", std::process::id(), self.taken);
        self.probe.ok(&format!("ADD 1 IMAGE snaps/{name}")).await;
        let file = self.snaps.join(format!("{name}.png"));
        // The server writes it in the background: read it until it is whole.
        let picture = until("the server's picture", 10, || {
            let bytes = std::fs::read(&file).ok()?;
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()
        })
        .await;
        let _ = std::fs::remove_file(&file);
        picture.to_rgba8()
    }

    /// Takes pictures until `look` finds nothing wrong, for as long as
    /// content may take to come up; else what was wrong with the last one.
    pub async fn looks(&mut self, look: impl Fn(&image::RgbaImage) -> Vec<String>) -> Vec<String> {
        let start = Instant::now();
        loop {
            let picture = self.picture().await;
            let wrong = look(&picture);
            if wrong.is_empty() || start.elapsed() > Duration::from_secs(4) {
                if !wrong.is_empty() {
                    if let Some(folder) = std::env::var_os("TRANSFORM_PICTURES") {
                        let file = format!("{}.png", self.taken);
                        let _ = picture.save(PathBuf::from(folder).join(file));
                    }
                }
                return wrong;
            }
        }
    }
}

pub fn take(replies: &mut Subscription<DeviceEvent>, mut with: impl FnMut(DeviceEvent)) {
    while let Some(event) = replies.try_recv() {
        with(event);
    }
}

pub fn report(all: Vec<(String, Vec<String>)>) {
    let failed: Vec<String> = all
        .iter()
        .filter(|(_, faults)| !faults.is_empty())
        .map(|(name, faults)| format!("{name}\n    {}", faults.join("\n    ")))
        .collect();
    assert!(
        failed.is_empty(),
        "{} of {} are not as they should be:\n\n{}",
        failed.len(),
        all.len(),
        failed.join("\n\n")
    );
    eprintln!("{} cases are as they should be", all.len());
}

// ---------------------------------------------------------------------------
// What should be there
// ---------------------------------------------------------------------------

/// What the mixer should say of an item with this transform once its
/// entrance has ended: the item starts on a clean layer, whatever was there.
pub fn expected_mixer(t: &TransformData) -> Vec<(&'static str, Vec<f32>)> {
    let mut all = if t.has_any_transform() {
        let (fill, anchor) = t.placement();
        let clip = t.clip.unwrap_or_default();
        let crop = t.crop.unwrap_or_default();
        let p = t.perspective.unwrap_or_default();
        let l = t.levels.unwrap_or_default();
        vec![
            ("FILL", vec![fill.x, fill.y, fill.scale_x, fill.scale_y]),
            ("CLIP", vec![clip.x, clip.y, clip.width, clip.height]),
            ("CROP", vec![crop.left, crop.top, crop.right, crop.bottom]),
            ("ANCHOR", vec![anchor.x, anchor.y]),
            ("ROTATION", vec![t.rotation.unwrap_or(0.0)]),
            (
                "PERSPECTIVE",
                vec![
                    p.ul_x, p.ul_y, p.ur_x, p.ur_y, p.lr_x, p.lr_y, p.ll_x, p.ll_y,
                ],
            ),
            ("OPACITY", vec![t.opacity.unwrap_or(1.0)]),
            ("BRIGHTNESS", vec![t.brightness.unwrap_or(1.0)]),
            ("CONTRAST", vec![t.contrast.unwrap_or(1.0)]),
            ("SATURATION", vec![t.saturation.unwrap_or(1.0)]),
            ("VOLUME", vec![t.volume.unwrap_or(1.0)]),
            (
                "LEVELS",
                vec![l.min_in, l.max_in, l.gamma, l.min_out, l.max_out],
            ),
            ("KEYER", vec![f32::from(u8::from(t.keyer == Some(true)))]),
            ("BLEND", vec![t.blend_mode.unwrap_or(0) as f32]),
        ]
    } else {
        CLEAN.map(|(name, values)| (name, values.to_vec())).to_vec()
    };
    if let Some(e) = &t.entrance {
        let entry = all
            .iter_mut()
            .find(|(property, _)| property.eq_ignore_ascii_case(&e.property));
        entry.expect("a property the mixer has").1 = vec![e.to];
    }
    all
}

/// What the mixer says of a layer that nothing was done to.
pub const CLEAN: [(&str, &[f32]); 14] = [
    ("FILL", &[0.0, 0.0, 1.0, 1.0]),
    ("CLIP", &[0.0, 0.0, 1.0, 1.0]),
    ("CROP", &[0.0, 0.0, 1.0, 1.0]),
    ("ANCHOR", &[0.0, 0.0]),
    ("ROTATION", &[0.0]),
    ("PERSPECTIVE", &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]),
    ("OPACITY", &[1.0]),
    ("BRIGHTNESS", &[1.0]),
    ("CONTRAST", &[1.0]),
    ("SATURATION", &[1.0]),
    ("VOLUME", &[1.0]),
    ("LEVELS", &[0.0, 1.0, 1.0, 0.0, 1.0]),
    ("KEYER", &[0.0]),
    ("BLEND", &[0.0]),
];

pub fn differences(
    wanted: &[(&'static str, Vec<f32>)],
    got: &[(&'static str, Vec<f32>)],
) -> Vec<String> {
    wanted
        .iter()
        .zip(got)
        .filter(|((_, w), (_, g))| {
            w.len() != g.len() || w.iter().zip(g).any(|(w, g)| (w - g).abs() > 0.0005)
        })
        .map(|((name, w), (_, g))| format!("{name} is {g:?}, not {w:?}"))
        .collect()
}

/// Every curve the Inspector offers, with where each half of its run lies:
/// -1 below a straight one, 1 above.
pub fn curves() -> Vec<(String, f32, f32)> {
    let mut kinds = Vec::new();
    // The Inspector's list (`ENTRANCE_TWEENS`).
    for shape in [
        "Quad",
        "Cubic",
        "Quart",
        "Quint",
        "Sine",
        "Exponential",
        "Circ",
        "Elastic",
        "Back",
        "Bounce",
    ] {
        // Where each half of the run lies: -1 below straight, 1 above.
        for (way, first, second) in [
            ("EaseIn", -1.0, -1.0),
            ("EaseOut", 1.0, 1.0),
            ("EaseInOut", -1.0, 1.0),
            ("EaseOutIn", 1.0, -1.0),
        ] {
            kinds.push((format!("{way}{shape}"), first, second));
        }
    }
    kinds.push(("Linear".into(), 0.0, 0.0));
    kinds.push(("EaseNone".into(), 0.0, 0.0));
    kinds
}

/// Where the HTML item's page is served.
pub const PAGE_PORT: u16 = 5298;

/// The page of `CORNERS.html`, for HTML items.
pub async fn serve_the_page() {
    let listener = tokio::net::TcpListener::bind((HOST, PAGE_PORT))
        .await
        .unwrap_or_else(|e| panic!("port {PAGE_PORT} for the HTML item's page: {e}"));
    let page = include_str!("../../server/template/CORNERS.html");
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut request = [0; 4096];
                let _ = socket.read(&mut request).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n",
                    page.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(page.as_bytes()).await;
            });
        }
    });
}

// ---------------------------------------------------------------------------
// One item after another
// ---------------------------------------------------------------------------

/// A rundown that stays open while its items are played one after another,
/// with the server's reports going to its movies.
pub struct Show {
    on_air: Arc<OnAir<caspar_commands::Command>>,
    events: caspar_onair::OnAirEvents,
    replies: Subscription<DeviceEvent>,
    rows: Vec<ItemId>,
    group: ItemId,
    _subscriptions: Vec<OscSubscription>,
    _reports: ReportSubscription,
    /// What the server's reports set free, already written to the server.
    released: Arc<Mutex<Vec<String>>>,
    feeders: Vec<tokio::task::JoinHandle<()>>,
    pub sent: Vec<String>,
    pub refused: Vec<String>,
    answered: usize,
}

impl Show {
    /// `items` are the insides of `<item>`, in one group. They play on
    /// `1-layer`.
    pub fn open(stage: &Stage, items: &[String], layer: i32) -> Show {
        let items: String = items.iter().map(|i| format!("<item>{i}</item>")).collect();
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><items>\
             <allowremotetriggering>false</allowremotetriggering>\
             <item><type>GROUP</type><label>Group</label><autoplay>true</autoplay>\
             <expanded>true</expanded><items>{items}</items></item></items>"
        );
        let mut rundown = CommandRundown::new(TriggerBanks::default());
        rundown.open_xml(&xml).expect("the rundown opens");
        rundown.take_effects();
        let (group, rows) = {
            let tree = rundown.tree();
            let group = tree.top_level()[0];
            (group, tree.children(Some(group)).to_vec())
        };
        let movies: Vec<ItemId> = rows
            .iter()
            .copied()
            .filter(|&row| rundown.tree().item(row).type_name == "MOVIE")
            .collect();
        let env = CoreEnv::new(
            Arc::clone(&stage.client.database),
            stage.client.devices.clone(),
        );
        let host = CoreHost::new(env.clone(), Arc::clone(&stage.client.events));
        let (on_air, events) = OnAir::spawn(rundown, Arc::new(env.clone()), Arc::new(host));
        let on_air = Arc::new(on_air);
        // The server's reports, as the window's `OnAirHost` hears them.
        let takes = SharedTakes::default();
        let released = Arc::new(Mutex::new(Vec::new()));
        let into = Arc::clone(&released);
        let started = Instant::now() - Duration::from_millis(on_air.now_ms());
        // The address is known once something plays there.
        takes.play(SERVER, &Take::plain(9, 9, String::new()), 0);
        takes.connect(
            ReportLink {
                send: Arc::new(move |device, command| {
                    into.lock().unwrap().push(command.to_string());
                    env.send(device, command);
                }),
                started: Some(started),
                offset_ms: 0,
            },
            |_| Some(stage.client.osc_address()),
        );
        let reports = takes.hear_reports(&stage.client.registry);
        on_air.act(|player, _, _, _| {
            player.share_takes(&takes);
            Vec::new()
        });
        let mut subscriptions = Vec::new();
        let mut feeders = Vec::new();
        for row in movies {
            let (subscribed, mut heard) = subscribe_movie(&stage.client, row, 1, layer);
            subscriptions.extend(subscribed);
            let on_air = Arc::clone(&on_air);
            feeders.push(tokio::spawn(async move {
                while let Some((item, message)) = heard.recv().await {
                    on_air.movie_osc(item, message);
                }
            }));
        }
        Show {
            on_air,
            events,
            replies: stage.device.subscribe(),
            rows,
            group,
            _subscriptions: subscriptions,
            _reports: reports,
            released,
            feeders,
            sent: Vec::new(),
            refused: Vec::new(),
            answered: 0,
        }
    }

    /// Presses a key on the row at `index`.
    pub fn press(&self, index: usize, action: PlayoutType) {
        let row = Some(self.rows[index]);
        self.on_air
            .execute(action, ActionSource::KeyPress, row, false);
    }

    /// F2 on the group, which starts its AutoPlay chain.
    pub fn press_group(&self) {
        let group = Some(self.group);
        self.on_air
            .execute(PlayoutType::Play, ActionSource::KeyPress, group, false);
    }

    fn drain(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            if let Event::Send { command, .. } = event {
                self.sent.push(command.trim_end().to_string());
            }
        }
        self.sent.append(&mut self.released.lock().unwrap());
        take(&mut self.replies, |event| match event {
            DeviceEvent::Received(_) => self.answered += 1,
            DeviceEvent::CommandFailed { line, .. } => self.refused.push(line),
            _ => {}
        });
    }

    /// Waits until the server has answered everything and nothing more has
    /// been sent for longer than an item is held back.
    pub async fn settle(&mut self) {
        within("the server's replies", 20, async {
            let mut quiet = Instant::now();
            let mut sent = 0;
            loop {
                self.drain();
                if self.sent.len() != sent {
                    sent = self.sent.len();
                    quiet = Instant::now();
                }
                if self.answered >= sent && quiet.elapsed() > Duration::from_millis(250) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
    }
}

impl Drop for Show {
    fn drop(&mut self) {
        for feeder in &self.feeders {
            feeder.abort();
        }
    }
}

// ---------------------------------------------------------------------------
// Recordings
// ---------------------------------------------------------------------------

/// One frame of channel 1, made small; what is empty is black.
#[derive(Clone, PartialEq)]
pub struct Frame(Vec<u8>);

impl Frame {
    pub const WIDTH: usize = 64;
    pub const HEIGHT: usize = 36;

    /// The colour at a place on the screen, 0 to 1 each way.
    pub fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let column = ((x * Self::WIDTH as f32) as usize).min(Self::WIDTH - 1);
        let row = ((y * Self::HEIGHT as f32) as usize).min(Self::HEIGHT - 1);
        let at = (row * Self::WIDTH + column) * 3;
        [0, 1, 2].map(|i| f32::from(self.0[at + i]))
    }

    /// Whether nothing is to be seen.
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|value| *value <= 8)
    }

    /// Whether two frames look the same everywhere, up to `tolerance`.
    pub fn is_like(&self, other: &Frame, tolerance: u8) -> bool {
        self.0
            .iter()
            .zip(&other.0)
            .all(|(a, b)| a.abs_diff(*b) <= tolerance)
    }
}

impl Stage {
    /// Starts recording every frame of channel 1.
    pub async fn record(&mut self) -> String {
        self.taken += 1;
        let name = format!("snaps/{}-{}.rgb", std::process::id(), self.taken);
        let size = format!("{}:{}", Frame::WIDTH, Frame::HEIGHT);
        self.probe
            .ok(&format!(
                "ADD 1 FILE {name} -codec:v rawvideo -filter:v scale={size}:flags=neighbor,format=rgb24"
            ))
            .await;
        tokio::time::sleep(Duration::from_millis(400)).await;
        name
    }

    /// Ends a recording and gives its frames.
    pub async fn recorded(&mut self, name: String) -> Vec<Frame> {
        self.probe.ok(&format!("REMOVE 1 FILE {name}")).await;
        // The server writes the rest in the background.
        let file = self
            .snaps
            .join(name.strip_prefix("snaps/").unwrap_or(&name));
        let mut size = None;
        loop {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let now = std::fs::metadata(&file).map(|m| m.len()).ok();
            if now.is_some() && now == size {
                break;
            }
            size = now;
        }
        let bytes = std::fs::read(&file).expect("the recording");
        let _ = std::fs::remove_file(&file);
        bytes
            .as_chunks::<{ Frame::WIDTH * Frame::HEIGHT * 3 }>()
            .0
            .iter()
            // 2.5 begins with the picture that was there before the channel
            // had an output.
            .skip(1)
            .map(|frame| Frame(frame.to_vec()))
            .collect()
    }
}
